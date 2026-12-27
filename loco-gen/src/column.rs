//! A single, compiler-checked source of truth for column type information.
//!
//! This module replaces the four parallel tables the old field-type-mapping
//! JSON file used to carry (`rust`, `schema`, `col_type`, `arity`) with one
//! Rust enum (`ScalarType`) and four small, exhaustively-matched derivation
//! functions on [`Column`]. Every derivation is a `match` over the type
//! model, so adding a new `ScalarType` variant without updating a derivation
//! is a compile error, not a silently-stale JSON row.
//!
//! It is the single source of truth for column type information used by the
//! migration/model/scaffold generators.

use crate::inflect::Inflect;
use heck::ToUpperCamelCase;

use crate::{Error, Result};

/// A scalar (non-array, non-reference) column type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScalarType {
    String,
    Text,
    Uuid,
    SmallInt,
    Int,
    BigInt,
    SmallUnsigned,
    Unsigned,
    BigUnsigned,
    Float,
    Double,
    Decimal,
    DecimalLen { precision: u32, scale: u32 },
    Money,
    Bool,
    Date,
    Time,
    DateTime,
    DateTimeTz,
    Json,
    Jsonb,
    Blob,
    VarBinary { len: u32 },
    BinaryLen { len: u32 },
    Enum { values: Vec<String> },
}

/// The shape of a column: a plain scalar, a Postgres/`SeaORM` array of a
/// scalar, or a belongs-to reference (always a 64-bit foreign key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnKind {
    Scalar(ScalarType),
    Array(ScalarType),
    Reference {
        target: String,
        fk_field: Option<String>,
    },
    /// A polymorphic reference (`<name>_type` + `<name>_id`). `targets` are the model names
    /// (`Post`, `Article`); empty when the DSL did not list them (`references{polymorphic}`).
    Morph {
        targets: Vec<String>,
    },
}

/// A fully-parsed column: its name, shape, and nullability/uniqueness flags.
///
/// The DSL's `^` suffix means "unique AND not null"; Rails' `:uniq` leaves a
/// column nullable. Combinations that have no matching `ColType` variant
/// (unique `bool`, unique `tstz`) are rejected at parse time so the
/// derivation methods below never need to invent one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub kind: ColumnKind,
    pub nullable: bool,
    pub unique: bool,
    /// A plain index (Rails' `:index`).
    pub index: bool,
}

/// The web form control a column should be edited with in a generated
/// (HTML/HTMX) scaffold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormKind {
    Text,
    Textarea,
    Number,
    Checkbox,
    DateTime,
    Select(Vec<String>),
}

/// Three-way flag used to pick the `ColType::{Stem}`/`{Stem}Null`/`{Stem}Uniq`
/// suffix. `unique` implies `!nullable` (enforced by `parse_column`); if that
/// invariant is ever violated, `Null` wins so we still emit a valid,
/// non-panicking `ColType` name rather than a made-up `*Uniq` variant that
/// doesn't exist for every stem.
enum Flag {
    Null,
    Uniq,
    Required,
}

impl Flag {
    const fn of(nullable: bool, unique: bool) -> Self {
        if nullable {
            Self::Null
        } else if unique {
            Self::Uniq
        } else {
            Self::Required
        }
    }

    fn suffixed(&self, stem: &str) -> String {
        match self {
            Self::Null => format!("{stem}Null"),
            Self::Uniq => format!("{stem}Uniq"),
            Self::Required => stem.to_string(),
        }
    }
}

/// Parse one `field:spec` column DSL string (the part after the field name)
/// into a [`Column`].
///
/// Grammar (orthogonal: suffixes are flags, not combinatorial rows):
/// * trailing `!`  => required (`NOT NULL`)
/// * trailing `^`  => unique + required
/// * no suffix     => nullable (bare is nullable, matching current semantics)
/// * `references` / `references?` / `references:custom_fk` /
///   `references?:custom_fk` => a 64-bit foreign key (`references` is
///   `NOT NULL`, `references?` is nullable -- the opposite bare-is-nullable
///   convention on purpose, matching the retired field-type parser this
///   replaced)
///   Append `{to_table=users}` (`author:references{to_table=users}`) when the
///   target table is not named like the relation; the key stays `author_id`.
/// * `enum:a,b,c` (+ `!`/`^`)          => `ScalarType::Enum`
/// * `decimal_len:P:S` (+ `!`/`^`)     => `ScalarType::DecimalLen`
/// * `var_binary:N` (+ `!`/`^`)        => `ScalarType::VarBinary`
/// * `binary_len:N` (+ `!`/`^`)        => `ScalarType::BinaryLen`
/// * `array:inner` (+ `!`/`^`)         => `ColumnKind::Array` (inner is one
///   of `string`/`int`/`big_int`/`float`/`double`/`bool`)
/// * otherwise a bare scalar base name (see `scalar_from_base_name`)
///
/// # Errors
/// Returns `Error::InvalidField` for: unknown base names, wrong arity/unparsable
/// parameters for `decimal_len`/`var_binary`/`binary_len`, an empty `enum`
/// value list, an unsupported `array` inner type, or a unique/nullable
/// combination that has no matching `ColType` (`bool^`, `tstz^`).
/// Peels the trailing `!` (non-null) and `^` (unique) flags off a spec, in any
/// order and any combination, returning the remainder and which flags were
/// seen.
///
/// Stripping only one flag meant `string!^` parsed as the type name `string!`
/// — no such type — and reported it as an unknown base name. `^` already
/// implies non-null, so the combination is redundant; but both flags are
/// documented independently, writing both is the obvious thing to try, and the
/// resulting error named a type the user never wrote.
fn peel_flags(spec: &str) -> (&str, bool, bool) {
    let (mut rest, mut not_null, mut unique) = (spec, false, false);
    loop {
        if let Some(s) = rest.strip_suffix('^') {
            rest = s;
            unique = true;
        } else if let Some(s) = rest.strip_suffix('!') {
            rest = s;
            not_null = true;
        } else {
            return (rest, not_null, unique);
        }
    }
}

/// Splits a trailing `{to_table=users}` (or `{to_table:users}`) option block
/// off a `references` spec.
///
/// # Errors
/// An unterminated block, an unknown option, or an empty table name.
fn split_reference_options(spec: &str) -> Result<(&str, Option<String>)> {
    let Some((head, opts)) = spec.split_once('{') else {
        return Ok((spec, None));
    };
    let Some(opts) = opts.strip_suffix('}') else {
        return Err(Error::InvalidField(format!(
            "unterminated option block in `{spec}` (expected `references{{to_table=users}}`)"
        )));
    };
    let Some(table) = opts
        .strip_prefix("to_table=")
        .or_else(|| opts.strip_prefix("to_table:"))
    else {
        return Err(Error::InvalidField(format!(
            "unknown reference option `{opts}`; the only one is `to_table=<table>`"
        )));
    };
    if table.is_empty() {
        return Err(Error::InvalidField(
            "`to_table` needs a table name, e.g. `author:references{to_table=users}`".to_string(),
        ));
    }
    Ok((head, Some(table.to_string())))
}

/// A polymorphic reference: `commentable:references{polymorphic}` (Rails' spelling; the
/// targets are filled in on the model afterwards) or `commentable:morph{Post,Article}`
/// (ours: the targets go straight into `#[polymorphic(..)]`). `None` for any other spec.
///
/// # Errors
/// A nullable polymorphic reference, an empty target, or a `morph` without targets.
fn parse_morph(name: &str, spec: &str) -> Result<Option<Column>> {
    let Some((head, opts)) = spec.split_once('{') else {
        return Ok(None);
    };
    let Some(opts) = opts.strip_suffix('}') else {
        return Ok(None);
    };
    let targets: Vec<String> = match head {
        "references" | "references?" if opts == "polymorphic" => Vec::new(),
        "morph" | "morph?" => {
            let list: Vec<String> = opts
                .split(',')
                .map(|t| t.trim().to_singular().to_upper_camel_case())
                .collect();
            if list.iter().any(String::is_empty) {
                return Err(Error::InvalidField(format!(
                    "`{name}:morph{{..}}` needs model names, e.g. `{name}:morph{{Post,Article}}`"
                )));
            }
            list
        }
        _ => return Ok(None),
    };
    if head.ends_with('?') {
        return Err(Error::InvalidField(format!(
            "`{name}:{head}{{..}}`: a polymorphic reference is NOT NULL (both `{name}_type` and `{name}_id`)"
        )));
    }
    Ok(Some(Column {
        name: name.to_string(),
        kind: ColumnKind::Morph { targets },
        nullable: false,
        unique: false,
        index: false,
    }))
}

/// Takes Rails' index option (`:index`, `:uniq`) off a spec, and turns Rails'
/// other spellings into ours: no type at all is a `string`, `belongs_to` is
/// `references`, `decimal{10,2}` is `decimal_len:10:2`. Returns the spec, and
/// whether the column is indexed and unique.
fn rails_spelling(spec: &str) -> (String, bool, bool) {
    let (mut spec, mut index, mut unique) = (spec, false, false);
    loop {
        let (head, last) = spec.rsplit_once(':').unwrap_or(("", spec));
        match last {
            "index" => index = true,
            "uniq" | "unique" => unique = true,
            _ => break,
        }
        spec = head;
    }
    let (base, not_null, uniq) = peel_flags(spec);
    let flags = format!(
        "{}{}",
        if not_null { "!" } else { "" },
        if uniq { "^" } else { "" }
    );
    let spec = if base.is_empty() {
        format!("string{flags}")
    } else if let Some(rest) = base.strip_prefix("belongs_to") {
        format!("references{rest}")
    } else if base.starts_with("references") {
        // A reference is NOT NULL as it is.
        base.to_string()
    } else if let Some(size) = base
        .strip_prefix("decimal{")
        .and_then(|size| size.strip_suffix('}'))
    {
        format!("decimal_len:{}{flags}", size.replace([',', '.', '-'], ":"))
    } else {
        spec.to_string()
    };
    // A unique index is an index.
    (spec, index && !unique, unique)
}

/// Parses one `name:spec` pair from a generator invocation into a [`Column`].
///
/// Rails' spellings are accepted beside ours: see `rails_spelling` and the
/// type names in `scalar_from_base_name`.
///
/// # Errors
///
/// Returns [`Error::InvalidField`] when `spec` is not a column the generator can
/// build: an unknown type name, or a parametrized type whose arguments are
/// missing, malformed, or out of range (`decimal_len` without its precision
/// and scale, `enum` without variants, a length that is not a number).
//
// A flat DSL parser: one function walks the whole `name:spec` grammar
// (references, flags, enum/decimal/binary/array/scalar). Splitting it would
// scatter the grammar across helpers without making any single branch clearer.
#[allow(clippy::too_many_lines)]
pub fn parse_column(name: &str, spec: &str) -> Result<Column> {
    let (spec, index, uniq) = rails_spelling(spec);
    let spec = spec.as_str();
    if let Some(col) = parse_morph(name, spec)? {
        return Ok(col);
    }
    // `author:references{to_table=users}` names the table (and so the model)
    // the key points at, when it is not called like the relation -- Rails'
    // `foreign_key: {to_table: :users}`. Peel the options off first so the
    // rest of the grammar sees a plain `references[?][:fk]`.
    let (spec, to_table) = split_reference_options(spec)?;
    if to_table.is_some() && !spec.starts_with("references") {
        return Err(Error::InvalidField(format!(
            "`{{to_table=..}}` only applies to `references` columns, got `{name}:{spec}`"
        )));
    }
    if spec == "references"
        || spec == "references?"
        || spec.starts_with("references:")
        || spec.starts_with("references?:")
    {
        let nullable = spec.starts_with("references?");
        let fk_field = spec.split_once(':').and_then(|(_, field)| {
            if field.is_empty() {
                None
            } else {
                Some(field.to_string())
            }
        });
        return Ok(Column {
            name: name.to_string(),
            kind: ColumnKind::Reference {
                target: to_table.unwrap_or_else(|| name.to_string()),
                fk_field,
            },
            nullable,
            unique: uniq,
            // A reference always has an index.
            index: false,
        });
    }

    // A `!` (non-null) or `^` (unique) flag may sit at the very end of the spec
    // (`string!`, `enum:a,b!`, `decimal_len:8:24!`) OR be attached to the base
    // type name of a parametrized type (`decimal_len!:8:24`, `var_binary^:16`).
    // Strip them from whichever position they occupy so both forms parse.
    let (stripped, explicit_not_null, mut unique) = peel_flags(spec);
    let mut nullable = !(explicit_not_null || unique);

    let mut parts: Vec<&str> = stripped.split(':').collect();
    if nullable && parts.len() > 1 {
        let (base_name, base_not_null, base_unique) = peel_flags(parts[0]);
        if base_not_null || base_unique {
            parts[0] = base_name;
            nullable = false;
            unique = base_unique;
        }
    }
    let base = parts.join(":");
    let kind = match parts.as_slice() {
        ["array", rest @ ..] => {
            let [inner_name] = rest else {
                return Err(Error::InvalidField(format!(
                    "type `array` requires exactly 1 parameter (`array:inner`), got {} (`{base}`)",
                    rest.len()
                )));
            };
            ColumnKind::Array(array_inner_from_name(inner_name)?)
        }
        ["enum", rest @ ..] => {
            let [values] = rest else {
                return Err(Error::InvalidField(format!(
                    "type `enum` requires exactly 1 parameter (`enum:a,b,c`), got {} (`{base}`)",
                    rest.len()
                )));
            };
            let values: Vec<String> = values.split(',').map(str::trim).map(String::from).collect();
            if values.iter().any(String::is_empty) {
                return Err(Error::InvalidField(format!(
                    "type `enum` requires at least one non-empty, comma-separated value \
                     (`enum:a,b,c`), got `{base}`"
                )));
            }
            ColumnKind::Scalar(ScalarType::Enum { values })
        }
        ["decimal_len", rest @ ..] => {
            let [p, s] = rest else {
                return Err(Error::InvalidField(format!(
                    "type `decimal_len` requires exactly 2 parameters (`decimal_len:precision:scale`), \
                     got {} (`{base}`)",
                    rest.len()
                )));
            };
            let precision = p.parse::<u32>().map_err(|_| {
                Error::InvalidField(format!("decimal_len: precision `{p}` is not a valid u32"))
            })?;
            let scale = s.parse::<u32>().map_err(|_| {
                Error::InvalidField(format!("decimal_len: scale `{s}` is not a valid u32"))
            })?;
            ColumnKind::Scalar(ScalarType::DecimalLen { precision, scale })
        }
        ["var_binary", rest @ ..] => {
            let [n] = rest else {
                return Err(Error::InvalidField(format!(
                    "type `var_binary` requires exactly 1 parameter (`var_binary:len`), got {} \
                     (`{base}`)",
                    rest.len()
                )));
            };
            let len = n.parse::<u32>().map_err(|_| {
                Error::InvalidField(format!("var_binary: len `{n}` is not a valid u32"))
            })?;
            ColumnKind::Scalar(ScalarType::VarBinary { len })
        }
        ["binary_len", rest @ ..] => {
            let [n] = rest else {
                return Err(Error::InvalidField(format!(
                    "type `binary_len` requires exactly 1 parameter (`binary_len:len`), got {} \
                     (`{base}`)",
                    rest.len()
                )));
            };
            let len = n.parse::<u32>().map_err(|_| {
                Error::InvalidField(format!("binary_len: len `{n}` is not a valid u32"))
            })?;
            ColumnKind::Scalar(ScalarType::BinaryLen { len })
        }
        [basename] => ColumnKind::Scalar(scalar_from_base_name(basename)?),
        other => {
            return Err(Error::InvalidField(format!(
                "unknown column type: `{}`",
                other.join(":")
            )));
        }
    };

    // Reject unique (`^`) for types that can't back a portable unique index:
    // `bool`/`tstz` have no `ColType::…Uniq` variant in `schema.rs`, and `json`
    // has no btree operator class on Postgres (a unique index on `json` errors
    // at migrate time with SQLSTATE 42704) -- use `jsonb` if you need a unique
    // JSON column. SQLite would accept all three, but the scaffold keeps one
    // portable contract across backends.
    unique |= uniq;
    if unique {
        match &kind {
            ColumnKind::Scalar(ScalarType::Bool) => {
                return Err(Error::InvalidField(
                    "type `bool` cannot be unique (`^`): no unique boolean column type exists"
                        .to_string(),
                ));
            }
            ColumnKind::Scalar(ScalarType::DateTimeTz) => {
                return Err(Error::InvalidField(
                    "type `tstz` cannot be unique (`^`): no unique timestamptz column type exists"
                        .to_string(),
                ));
            }
            ColumnKind::Scalar(ScalarType::Json) => {
                return Err(Error::InvalidField(
                    "type `json` cannot be unique (`^`): Postgres has no btree operator class \
                     for `json`. Use `jsonb` for a unique JSON column."
                        .to_string(),
                ));
            }
            _ => {}
        }
    }

    let mut column = Column {
        name: name.to_string(),
        kind,
        nullable,
        unique,
        index,
    };
    // A counter (`comments_count:int`, `lock_version:int`) starts at zero and is never NULL: the
    // model layer increments it in place, which NULL would break.
    if column.is_counter() {
        column.nullable = false;
    }
    Ok(column)
}

/// Maps a bare scalar DSL base name to its `ScalarType`.
///
/// Preserves the retired field-type-mapping JSON's semantics for every name.
/// `integer`, `bigint`, `boolean`, `binary`, `datetime` and `timestamp` are the
/// names Rails gives these types; a Rails `datetime` is a moment in time, so it
/// is our `tstz`, the type of `created_at`.
///
/// `int` maps to a 64-bit `BigInteger`/i64 (same as `big_int`): `SQLite` has no
/// 32-bit integer affinity -- every `INTEGER` column round-trips as `i64` via
/// `sea-orm-cli` -- so a 32-bit `int` produces a generated model whose `i64`
/// field mismatches the `i32` DTO/params, and scaffolding an `int` column on
/// `SQLite` fails to compile. 64-bit keeps the scaffold portable across
/// SQLite/Postgres. `unsigned` is kept as an alias of `big_unsigned` (both
/// `BigUnsigned`/i64) -- see the module-level note for why the dedicated
/// `ScalarType::Unsigned` variant is not reachable from this name.
///
/// # Errors
/// Returns `Error::InvalidField` when `name` is not a recognized base type.
fn scalar_from_base_name(name: &str) -> Result<ScalarType> {
    match name {
        "string" => Ok(ScalarType::String),
        "text" => Ok(ScalarType::Text),
        "uuid" => Ok(ScalarType::Uuid),
        "bool" | "boolean" => Ok(ScalarType::Bool),
        "date" => Ok(ScalarType::Date),
        "time" => Ok(ScalarType::Time),
        "date_time" => Ok(ScalarType::DateTime),
        "tstz" | "datetime" | "timestamp" => Ok(ScalarType::DateTimeTz),
        "json" => Ok(ScalarType::Json),
        "jsonb" => Ok(ScalarType::Jsonb),
        "blob" | "binary" => Ok(ScalarType::Blob),
        "money" => Ok(ScalarType::Money),
        "decimal" => Ok(ScalarType::Decimal),
        "float" => Ok(ScalarType::Float),
        "double" => Ok(ScalarType::Double),
        "small_int" => Ok(ScalarType::SmallInt),
        "small_unsigned" => Ok(ScalarType::SmallUnsigned),
        "unsigned" | "big_unsigned" => Ok(ScalarType::BigUnsigned),
        "int" | "integer" => Ok(ScalarType::Int),
        "big_int" | "bigint" => Ok(ScalarType::BigInt),
        other => Err(Error::InvalidField(format!(
            "type: `{other}` not found. try any of: string,text,uuid,bool,date,time,date_time,\
             tstz,json,jsonb,blob,money,decimal,float,double,small_int,small_unsigned,unsigned,\
             big_unsigned,int,big_int,enum:..,decimal_len:..,var_binary:..,binary_len:..,array:..,\
             references"
        ))),
    }
}

/// The restricted subset of scalar types an `array:inner` column may hold,
/// matching the inner types the retired field-type-mapping JSON's `array`
/// rust-type map already enumerated
/// (`string`/`int`/`big_int`/`float`/`double`/`bool`).
///
/// # Errors
/// Returns `Error::InvalidField` when `name` is not one of the six supported
/// array element types.
fn array_inner_from_name(name: &str) -> Result<ScalarType> {
    match name {
        "string" => Ok(ScalarType::String),
        "int" | "integer" => Ok(ScalarType::Int),
        "big_int" | "bigint" => Ok(ScalarType::BigInt),
        "float" => Ok(ScalarType::Float),
        "double" => Ok(ScalarType::Double),
        "bool" | "boolean" => Ok(ScalarType::Bool),
        other => Err(Error::InvalidField(format!(
            "type `array:{other}` is not supported. array elements must be one of: string,int,\
             big_int,float,double,bool"
        ))),
    }
}

/// Fields that are skipped when building columns/references from raw
/// scaffold input: these are automatically generated by Loco (`created_at` /
/// `updated_at`, plus the `create_at`/`update_at` typo variants that were
/// historically also special-cased). Kept in sync with, but intentionally
/// duplicated from, `model::IGNORE_FIELDS` -- `column` is the standalone,
/// bottom-of-the-stack module and must not depend upward on `model`.
const IGNORE_FIELDS: &[&str] = &["created_at", "updated_at", "create_at", "update_at"];

/// The values of an enum as the database and the JSON hold them: `in-review` is `in_review`.
fn spelled_as_stored(mut column: Column) -> Column {
    if let ColumnKind::Scalar(ScalarType::Enum { values }) = &mut column.kind {
        for value in values {
            *value = heck::ToSnakeCase::to_snake_case(value.as_str());
        }
    }
    column
}

/// Parse raw `(field_name, spec)` scaffold fields into `Column`s, skipping
/// the auto-managed timestamp fields (`created_at`, `updated_at`).
///
/// # Errors
/// Returns the first `Error` produced by [`parse_column`] for any
/// non-skipped field.
pub fn columns_from_fields(fields: &[(String, String)]) -> Result<Vec<Column>> {
    fields
        .iter()
        .filter_map(|(name, spec)| {
            if IGNORE_FIELDS.contains(&name.as_str()) {
                tracing::warn!(
                    field = name,
                    "note that a redundant field was specified, it is already generated \
                     automatically"
                );
                None
            } else {
                Some(parse_column(name, spec).map(spelled_as_stored))
            }
        })
        .collect()
}

impl Column {
    /// The `ColType::…` expression a migration emits for this column, e.g.
    /// `"StringNull"`, `"DecimalLen(10, 2)"`, `"array(ArrayColType::BigInt)"`.
    #[allow(clippy::too_many_lines)]
    #[must_use]
    pub fn col_type(&self) -> String {
        let flag = Flag::of(self.nullable, self.unique);
        match &self.kind {
            ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => "BigInteger".to_string(),
            ColumnKind::Array(inner) => {
                let inner_name = array_col_type_name(inner);
                match flag {
                    Flag::Null => format!("array_null(ArrayColType::{inner_name})"),
                    Flag::Uniq => format!("array_uniq(ArrayColType::{inner_name})"),
                    Flag::Required => format!("array(ArrayColType::{inner_name})"),
                }
            }
            ColumnKind::Scalar(scalar) => match scalar {
                ScalarType::String | ScalarType::Enum { .. } => flag.suffixed("String"),
                ScalarType::Text => flag.suffixed("Text"),
                ScalarType::Uuid => flag.suffixed("Uuid"),
                // Emit a signed `SmallInteger` (i16) for both, not sea-orm's leaky
                // `SmallUnsigned`: neither SQLite nor Postgres has native
                // unsigned ints, and `SmallUnsigned` round-trips as i16 on
                // SQLite but i32 on Postgres, so the generated model/DTO don't
                // compile on Postgres. i16 matches the DTO and the existing
                // SQLite behavior (SQLite already stored small_unsigned as i16).
                ScalarType::SmallInt | ScalarType::SmallUnsigned => flag.suffixed("SmallInteger"),
                // `int` is 64-bit (see `scalar_from_base_name`): portable across
                // SQLite (no 32-bit integer affinity) and Postgres.
                ScalarType::Int | ScalarType::BigInt => flag.suffixed("BigInteger"),
                ScalarType::Unsigned => flag.suffixed("Unsigned"),
                ScalarType::BigUnsigned => flag.suffixed("BigUnsigned"),
                ScalarType::Float => flag.suffixed("Float"),
                ScalarType::Double => flag.suffixed("Double"),
                ScalarType::Decimal => flag.suffixed("Decimal"),
                ScalarType::DecimalLen { precision, scale } => {
                    let stem = flag.suffixed("DecimalLen");
                    format!("{stem}({precision}, {scale})")
                }
                ScalarType::Money => flag.suffixed("Money"),
                ScalarType::Bool => flag.suffixed("Boolean"),
                ScalarType::Date => flag.suffixed("Date"),
                ScalarType::Time => flag.suffixed("Time"),
                ScalarType::DateTime => flag.suffixed("DateTime"),
                ScalarType::DateTimeTz => flag.suffixed("TimestampWithTimeZone"),
                ScalarType::Json => flag.suffixed("Json"),
                ScalarType::Jsonb => flag.suffixed("JsonBinary"),
                ScalarType::Blob => flag.suffixed("Blob"),
                ScalarType::VarBinary { len } => {
                    let stem = flag.suffixed("VarBinary");
                    format!("{stem}({len})")
                }
                ScalarType::BinaryLen { len } => {
                    let stem = flag.suffixed("BinaryLen");
                    format!("{stem}({len})")
                }
            },
        }
    }

    /// The DTO field Rust type, e.g. `"i32"`, `"Option<String>"`,
    /// `"Vec<i64>"`.
    #[must_use]
    pub fn dto_rust_type(&self) -> String {
        let base = match &self.kind {
            ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => "i64".to_string(),
            ColumnKind::Array(inner) => format!("Vec<{}>", scalar_rust_type(inner, &self.name)),
            ColumnKind::Scalar(scalar) => scalar_rust_type(scalar, &self.name),
        };
        if self.nullable {
            format!("Option<{base}>")
        } else {
            base
        }
    }

    /// The `#[ts(type = "…")]` override for this column, or `None` when
    /// ts-rs's native mapping is already correct.
    #[must_use]
    pub fn ts_type(&self) -> Option<String> {
        let base = match &self.kind {
            ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => Some("number"),
            ColumnKind::Array(_) => None,
            ColumnKind::Scalar(scalar) => scalar_ts_override(scalar),
        };
        match base {
            Some(t) if self.nullable => Some(format!("{t} | null")),
            Some(t) => Some(t.to_string()),
            None => None,
        }
    }

    /// The web form input control for this column.
    #[must_use]
    pub fn form_input(&self) -> FormKind {
        match &self.kind {
            ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => FormKind::Number,
            ColumnKind::Array(_) => FormKind::Textarea,
            ColumnKind::Scalar(scalar) => scalar_form_input(scalar),
        }
    }
}

impl Column {
    /// The loco-orm migration builder call for this column as `(method, args)`:
    /// `("string", "")`, `("decimal", "10, 2")`, `("enum_text", "[\"a\", \"b\"]")`.
    ///
    /// A `create_table` closure writes `t.<method>("<name>", <args>)`; an
    /// `add_column` closure writes `c.<method>(<args>)`.
    #[must_use]
    pub fn orm_call(&self) -> (String, String) {
        let call = |m: &str, a: &str| (m.to_string(), a.to_string());
        match &self.kind {
            ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => call("bigint", ""),
            ColumnKind::Array(inner) => {
                let element = orm_scalar_method(inner);
                call("array", &format!("|e| {{ e.{element}(); }}"))
            }
            ColumnKind::Scalar(scalar) => match scalar {
                ScalarType::DecimalLen { precision, scale } => {
                    call("decimal", &format!("{precision}, {scale}"))
                }
                ScalarType::Money => call("decimal", "19, 4"),
                ScalarType::Enum { values } => {
                    let list = values
                        .iter()
                        .map(|v| format!("\"{}\"", heck::ToSnakeCase::to_snake_case(v.as_str())))
                        .collect::<Vec<_>>()
                        .join(", ");
                    call("enum_text", &format!("[{list}]"))
                }
                ScalarType::VarBinary { .. } | ScalarType::BinaryLen { .. } => call("binary", ""),
                other => call(orm_scalar_method(other), ""),
            },
        }
    }

    /// The modifiers chained after the type call: `.null()`, `.unique()`, `.index()`.
    #[must_use]
    pub fn orm_modifiers(&self) -> String {
        let mut out = String::new();
        if self.nullable {
            out.push_str(".null()");
        }
        if self.is_counter() {
            out.push_str(".default(0)");
        }
        if self.unique {
            out.push_str(".unique()");
        }
        if self.index {
            out.push_str(".index()");
        }
        out
    }

    /// An integer column named `*_count` (a `counter_cache` target) or
    /// `lock_version` (Rails' optimistic-locking column): both default to 0 and
    /// are `NOT NULL`.
    #[must_use]
    pub fn is_counter(&self) -> bool {
        (self.name.ends_with("_count") || self.name == "lock_version")
            && matches!(
                &self.kind,
                ColumnKind::Scalar(
                    ScalarType::SmallInt
                        | ScalarType::Int
                        | ScalarType::BigInt
                        | ScalarType::SmallUnsigned
                        | ScalarType::Unsigned
                        | ScalarType::BigUnsigned
                )
            )
    }

    /// The field type in a `#[model]` struct: `String`, `Option<i64>`, `Vec<String>`.
    #[must_use]
    pub fn orm_rust_type(&self) -> String {
        let base = match &self.kind {
            ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => "i64".to_string(),
            ColumnKind::Array(inner) => format!("Vec<{}>", orm_scalar_rust(inner, &self.name)),
            ColumnKind::Scalar(scalar) => orm_scalar_rust(scalar, &self.name),
        };
        if self.nullable {
            format!("Option<{base}>")
        } else {
            base
        }
    }

    /// `"precision, scale"` of a decimal column that declares them: the field casts what it is
    /// given to that scale, so the record equals its row.
    #[must_use]
    pub fn orm_decimal(&self) -> Option<String> {
        let (method, args) = self.orm_call();
        (method == "decimal" && !args.is_empty()).then_some(args)
    }

    /// The `#[validate(..)]` the DSL implies: `!` on text is `presence`, `^` is `uniqueness`.
    #[must_use]
    pub fn orm_validate(&self) -> Option<String> {
        let mut rules = Vec::new();
        let is_text = matches!(
            &self.kind,
            ColumnKind::Scalar(ScalarType::String | ScalarType::Text)
        );
        if is_text && !self.nullable {
            rules.push("presence");
        }
        if self.unique {
            // Many rows may be NULL in a unique column, as in the database.
            rules.push(if self.nullable {
                "uniqueness(allow_null)"
            } else {
                "uniqueness"
            });
        }
        if rules.is_empty() {
            None
        } else {
            Some(format!("#[validate({})]", rules.join(", ")))
        }
    }

    /// For an `enum:a,b,c` column: the Rust enum name and its variants.
    #[must_use]
    pub fn orm_enum(&self) -> Option<(String, Vec<String>)> {
        match &self.kind {
            ColumnKind::Scalar(ScalarType::Enum { values }) => Some((
                self.name.to_singular().to_upper_camel_case(),
                values
                    .iter()
                    .map(|v| heck::ToUpperCamelCase::to_upper_camel_case(v.as_str()))
                    .collect(),
            )),
            _ => None,
        }
    }
}

/// The `ColumnBuilder` method for a plain scalar (`t.<method>("name")`).
const fn orm_scalar_method(scalar: &ScalarType) -> &'static str {
    match scalar {
        ScalarType::String => "string",
        ScalarType::Uuid => "uuid",
        ScalarType::SmallInt | ScalarType::SmallUnsigned => "small_integer",
        ScalarType::Int | ScalarType::BigInt | ScalarType::Unsigned | ScalarType::BigUnsigned => {
            "bigint"
        }
        ScalarType::Float => "float",
        ScalarType::Double => "double",
        ScalarType::Decimal => "decimal_unbounded",
        ScalarType::Bool => "boolean",
        ScalarType::Date => "date",
        ScalarType::Time => "time",
        ScalarType::DateTime => "datetime",
        ScalarType::DateTimeTz => "timestamp",
        ScalarType::Json => "json",
        ScalarType::Jsonb => "jsonb",
        ScalarType::Blob | ScalarType::VarBinary { .. } | ScalarType::BinaryLen { .. } => "binary",
        // `text` is the safe fallback for the parametrized kinds, which `orm_call`
        // handles before it gets here.
        ScalarType::Text
        | ScalarType::DecimalLen { .. }
        | ScalarType::Money
        | ScalarType::Enum { .. } => "text",
    }
}

/// The Rust field type of a scalar column.
fn orm_scalar_rust(scalar: &ScalarType, column_name: &str) -> String {
    match scalar {
        ScalarType::String | ScalarType::Text => "String".to_string(),
        ScalarType::Uuid => "Uuid".to_string(),
        ScalarType::SmallInt | ScalarType::SmallUnsigned => "i16".to_string(),
        ScalarType::Int | ScalarType::BigInt | ScalarType::Unsigned | ScalarType::BigUnsigned => {
            "i64".to_string()
        }
        ScalarType::Float => "f32".to_string(),
        ScalarType::Double => "f64".to_string(),
        ScalarType::Decimal | ScalarType::DecimalLen { .. } | ScalarType::Money => {
            "Decimal".to_string()
        }
        ScalarType::Bool => "bool".to_string(),
        ScalarType::Date => "Date".to_string(),
        ScalarType::Time => "Time".to_string(),
        ScalarType::DateTime => "chrono::NaiveDateTime".to_string(),
        ScalarType::DateTimeTz => "Timestamp".to_string(),
        ScalarType::Json | ScalarType::Jsonb => "orm::Json<serde_json::Value>".to_string(),
        ScalarType::Blob | ScalarType::VarBinary { .. } | ScalarType::BinaryLen { .. } => {
            "Vec<u8>".to_string()
        }
        ScalarType::Enum { .. } => column_name.to_singular().to_upper_camel_case(),
    }
}

/// `ArrayColType` variant name (matches `schema.rs`'s `ArrayColType`
/// exactly). Only ever called with the six scalar types `array_inner_from_name`
/// accepts; the fallback arm exists solely so this stays a total function
/// (no panic) even if that invariant were ever broken.
const fn array_col_type_name(scalar: &ScalarType) -> &'static str {
    match scalar {
        // `int` is 64-bit, so `array:int` is a BigInt array (matches the scalar
        // `int` -> i64 mapping and stays consistent on Postgres int arrays).
        ScalarType::Int | ScalarType::BigInt => "BigInt",
        ScalarType::Float => "Float",
        ScalarType::Double => "Double",
        ScalarType::Bool => "Bool",
        _ => "String",
    }
}

/// The unwrapped (non-`Option`) DTO Rust type for a scalar. `column_name` is
/// only used for `Enum`, whose Rust type is the `PascalCase` singular of the
/// column name (e.g. column `status` => type `Status`).
fn scalar_rust_type(scalar: &ScalarType, column_name: &str) -> String {
    match scalar {
        ScalarType::String | ScalarType::Text => "String".to_string(),
        ScalarType::Uuid => "Uuid".to_string(),
        ScalarType::SmallInt | ScalarType::SmallUnsigned => "i16".to_string(),
        ScalarType::Int | ScalarType::BigInt | ScalarType::BigUnsigned => "i64".to_string(),
        ScalarType::Unsigned => "u32".to_string(),
        ScalarType::Float => "f32".to_string(),
        ScalarType::Double => "f64".to_string(),
        ScalarType::Decimal | ScalarType::DecimalLen { .. } | ScalarType::Money => {
            "Decimal".to_string()
        }
        ScalarType::Bool => "bool".to_string(),
        ScalarType::Date => "Date".to_string(),
        ScalarType::Time => "Time".to_string(),
        ScalarType::DateTime => "DateTime".to_string(),
        ScalarType::DateTimeTz => "DateTimeWithTimeZone".to_string(),
        ScalarType::Json | ScalarType::Jsonb => "serde_json::Value".to_string(),
        ScalarType::Blob | ScalarType::VarBinary { .. } | ScalarType::BinaryLen { .. } => {
            "Vec<u8>".to_string()
        }
        ScalarType::Enum { .. } => column_name.to_singular().to_upper_camel_case(),
    }
}

/// The `#[ts(type = "…")]` override for a bare scalar, ignoring nullability
/// (the caller appends `" | null"` when the column is nullable).
const fn scalar_ts_override(scalar: &ScalarType) -> Option<&'static str> {
    match scalar {
        ScalarType::SmallInt
        | ScalarType::Int
        | ScalarType::BigInt
        | ScalarType::SmallUnsigned
        | ScalarType::Unsigned
        | ScalarType::BigUnsigned => Some("number"),
        ScalarType::Decimal
        | ScalarType::DecimalLen { .. }
        | ScalarType::Money
        | ScalarType::Uuid
        | ScalarType::Date
        | ScalarType::Time
        | ScalarType::DateTime
        | ScalarType::DateTimeTz => Some("string"),
        ScalarType::Json | ScalarType::Jsonb => Some("unknown"),
        ScalarType::String
        | ScalarType::Text
        | ScalarType::Bool
        | ScalarType::Float
        | ScalarType::Double
        | ScalarType::Enum { .. }
        | ScalarType::Blob
        | ScalarType::VarBinary { .. }
        | ScalarType::BinaryLen { .. } => None,
    }
}

/// The web form input control for a bare scalar.
fn scalar_form_input(scalar: &ScalarType) -> FormKind {
    match scalar {
        ScalarType::String | ScalarType::Uuid => FormKind::Text,
        ScalarType::Text
        | ScalarType::Json
        | ScalarType::Jsonb
        | ScalarType::Blob
        | ScalarType::VarBinary { .. }
        | ScalarType::BinaryLen { .. } => FormKind::Textarea,
        ScalarType::SmallInt
        | ScalarType::Int
        | ScalarType::BigInt
        | ScalarType::SmallUnsigned
        | ScalarType::Unsigned
        | ScalarType::BigUnsigned
        | ScalarType::Float
        | ScalarType::Double
        | ScalarType::Decimal
        | ScalarType::DecimalLen { .. }
        | ScalarType::Money => FormKind::Number,
        ScalarType::Bool => FormKind::Checkbox,
        ScalarType::Date | ScalarType::Time | ScalarType::DateTime | ScalarType::DateTimeTz => {
            FormKind::DateTime
        }
        ScalarType::Enum { values } => FormKind::Select(values.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(name: &str, spec: &str) -> Column {
        parse_column(name, spec).unwrap_or_else(|e| panic!("failed to parse `{name}:{spec}`: {e}"))
    }

    // ---- parser: what a Rails developer types ---------------------------

    #[test]
    fn a_field_without_a_type_is_a_string() {
        assert_eq!(col("name", ""), col("name", "string"));
        assert_eq!(col("name", "!"), col("name", "string!"));
        assert_eq!(col("name", "index"), col("name", "string:index"));
        assert_eq!(col("name", "uniq"), col("name", "string:uniq"));
    }

    #[test]
    fn rails_type_names_are_accepted() {
        for (rails, ours) in [
            ("integer", "int"),
            ("bigint", "big_int"),
            ("boolean!", "bool!"),
            ("datetime", "tstz"),
            ("timestamp", "tstz"),
            ("binary", "blob"),
            ("decimal{10,2}!", "decimal_len:10:2!"),
            ("belongs_to", "references"),
            ("references!", "references"),
            ("belongs_to{polymorphic}", "references{polymorphic}"),
        ] {
            assert_eq!(col("a", rails), col("a", ours), "{rails}");
        }
    }

    #[test]
    fn index_and_uniq_follow_the_type() {
        let c = col("name", "string:index");
        assert!(c.index && !c.unique && c.nullable);
        assert_eq!(c.orm_modifiers(), ".null().index()");

        let c = col("name", "string:uniq");
        assert!(c.unique && !c.index && c.nullable);
        assert_eq!(c.orm_modifiers(), ".null().unique()");
        assert_eq!(
            c.orm_validate().as_deref(),
            Some("#[validate(uniqueness(allow_null))]")
        );

        assert_eq!(col("name", "string!:uniq"), col("name", "string^"));
        assert_eq!(col("s", "enum:a,b!:index").orm_modifiers(), ".index()");
        assert_eq!(
            col("p", "decimal{10,2}:index").kind,
            col("p", "decimal_len:10:2").kind
        );

        // A reference has an index already; `:uniq` makes it unique.
        assert_eq!(col("user", "references:index"), col("user", "references"));
        assert!(col("user", "references:uniq").unique);
        assert_eq!(
            col("user", "references:admin_id:uniq").kind,
            col("user", "references:admin_id").kind
        );
    }

    // ---- parser: suffix flags -------------------------------------------

    #[test]
    fn bare_is_nullable() {
        let c = col("title", "string");
        assert!(c.nullable);
        assert!(!c.unique);
        assert_eq!(c.kind, ColumnKind::Scalar(ScalarType::String));
    }

    #[test]
    fn bang_is_required() {
        let c = col("title", "string!");
        assert!(!c.nullable);
        assert!(!c.unique);
        assert_eq!(c.kind, ColumnKind::Scalar(ScalarType::String));
    }

    #[test]
    fn caret_is_unique_and_required() {
        let c = col("title", "string^");
        assert!(!c.nullable);
        assert!(c.unique);
        assert_eq!(c.kind, ColumnKind::Scalar(ScalarType::String));
    }

    /// `!` and `^` are documented independently, so writing both is the
    /// obvious thing to try. Stripping only one left `string!` as the type
    /// name and reported an unknown base name the user never wrote.
    ///
    /// `^` already implies non-null, so both orders mean exactly what `^`
    /// means alone — the point is that neither is an error.
    #[test]
    fn both_flags_parse_in_either_order() {
        for spec in ["string!^", "string^!"] {
            let c = col("code", spec);
            assert!(!c.nullable, "`{spec}` should be required");
            assert!(c.unique, "`{spec}` should be unique");
            assert_eq!(c.kind, ColumnKind::Scalar(ScalarType::String));
        }
    }

    /// The same, for a parametrized type — where a flag may instead ride on
    /// the base name, ahead of the parameters.
    #[test]
    fn both_flags_parse_on_a_parametrized_type() {
        for spec in [
            "decimal_len:8:24!^",
            "decimal_len:8:24^!",
            "decimal_len!^:8:24",
            "decimal_len^!:8:24",
        ] {
            let c = col("price", spec);
            assert!(!c.nullable, "`{spec}` should be required");
            assert!(c.unique, "`{spec}` should be unique");
            assert_eq!(
                c.kind,
                ColumnKind::Scalar(ScalarType::DecimalLen {
                    precision: 8,
                    scale: 24
                }),
                "`{spec}` should keep its parameters"
            );
        }
    }

    /// Each flag alone must keep meaning what it meant, in both positions.
    #[test]
    fn a_single_flag_still_parses_in_either_position() {
        for (spec, unique) in [
            ("decimal_len:8:24!", false),
            ("decimal_len!:8:24", false),
            ("decimal_len:8:24^", true),
            ("decimal_len^:8:24", true),
        ] {
            let c = col("price", spec);
            assert!(!c.nullable, "`{spec}` should be required");
            assert_eq!(c.unique, unique, "`{spec}` uniqueness");
        }
    }

    /// Rails' optimistic-locking column starts at 0 and is never NULL.
    #[test]
    fn lock_version_defaults_to_zero() {
        let c = col("lock_version", "int");
        assert!(!c.nullable);
        assert_eq!(c.orm_modifiers(), ".default(0)");
        assert!(!col("version", "int").is_counter());
    }

    // ---- parser: references ----------------------------------------------

    #[test]
    fn polymorphic_references_parse_both_spellings() {
        let rails = col("commentable", "references{polymorphic}");
        assert_eq!(rails.kind, ColumnKind::Morph { targets: vec![] });
        assert!(!rails.nullable);
        let ours = col("commentable", "morph{post, articles}");
        assert_eq!(
            ours.kind,
            ColumnKind::Morph {
                targets: vec!["Post".to_string(), "Article".to_string()]
            }
        );
        assert!(parse_column("c", "morph?{Post}").is_err());
        assert!(parse_column("c", "morph{}").is_err());
        assert!(parse_column("c", "references{to_table=users}").is_ok());
    }

    #[test]
    fn references_is_not_null_by_default() {
        let c = col("user", "references");
        assert!(!c.nullable);
        assert!(!c.unique);
        assert_eq!(
            c.kind,
            ColumnKind::Reference {
                target: "user".to_string(),
                fk_field: None
            }
        );
    }

    #[test]
    fn references_question_mark_is_nullable() {
        let c = col("user", "references?");
        assert!(c.nullable);
        assert_eq!(
            c.kind,
            ColumnKind::Reference {
                target: "user".to_string(),
                fk_field: None
            }
        );
    }

    #[test]
    fn references_with_custom_fk_field() {
        let c = col("user", "references:admin_id");
        assert!(!c.nullable);
        assert_eq!(
            c.kind,
            ColumnKind::Reference {
                target: "user".to_string(),
                fk_field: Some("admin_id".to_string())
            }
        );
    }

    #[test]
    fn references_nullable_with_custom_fk_field() {
        let c = col("user", "references?:admin_id");
        assert!(c.nullable);
        assert_eq!(
            c.kind,
            ColumnKind::Reference {
                target: "user".to_string(),
                fk_field: Some("admin_id".to_string())
            }
        );
    }

    #[test]
    fn references_always_reduces_to_bigint_col_type() {
        assert_eq!(col("user", "references").col_type(), "BigInteger");
        assert_eq!(col("user", "references?").col_type(), "BigInteger");
    }

    // ---- parser: enum ------------------------------------------------------

    #[test]
    fn enum_parses_values() {
        let c = col("status", "enum:draft,published");
        assert_eq!(
            c.kind,
            ColumnKind::Scalar(ScalarType::Enum {
                values: vec!["draft".to_string(), "published".to_string()]
            })
        );
        assert!(c.nullable);
    }

    #[test]
    fn enum_required_parses() {
        let c = col("status", "enum:draft,published!");
        assert!(!c.nullable);
        assert_eq!(
            c.kind,
            ColumnKind::Scalar(ScalarType::Enum {
                values: vec!["draft".to_string(), "published".to_string()]
            })
        );
    }

    // ---- parser: decimal_len / var_binary / binary_len / array ------------

    #[test]
    fn decimal_len_parses_precision_and_scale() {
        let c = col("price", "decimal_len:10:2");
        assert_eq!(
            c.kind,
            ColumnKind::Scalar(ScalarType::DecimalLen {
                precision: 10,
                scale: 2
            })
        );
    }

    #[test]
    fn parametrized_type_flag_after_base_name_parses() {
        // `!`/`^` may attach to the base name of a parametrized type, not only
        // to the end of the whole spec (regression: `decimal_len!:8:24` used to
        // fail with "unknown column type").
        let nn = col("age", "decimal_len!:8:24");
        assert_eq!(
            nn.kind,
            ColumnKind::Scalar(ScalarType::DecimalLen {
                precision: 8,
                scale: 24
            })
        );
        assert!(!nn.nullable && !nn.unique);

        let uniq = col("sku", "var_binary^:16");
        assert_eq!(
            uniq.kind,
            ColumnKind::Scalar(ScalarType::VarBinary { len: 16 })
        );
        assert!(!uniq.nullable && uniq.unique);

        // the trailing-flag form still works and is equivalent
        let trailing = col("age", "decimal_len:8:24!");
        assert_eq!(trailing.kind, nn.kind);
        assert!(!trailing.nullable);
    }

    #[test]
    fn var_binary_parses_len() {
        let c = col("data", "var_binary:16");
        assert_eq!(
            c.kind,
            ColumnKind::Scalar(ScalarType::VarBinary { len: 16 })
        );
    }

    #[test]
    fn binary_len_parses_len() {
        let c = col("data", "binary_len:16");
        assert_eq!(
            c.kind,
            ColumnKind::Scalar(ScalarType::BinaryLen { len: 16 })
        );
    }

    #[test]
    fn array_parses_inner_type() {
        let c = col("tags", "array:string");
        assert_eq!(c.kind, ColumnKind::Array(ScalarType::String));
    }

    // ---- parser: error cases -----------------------------------------------

    #[test]
    fn bool_unique_is_rejected() {
        assert!(parse_column("active", "bool^").is_err());
    }

    #[test]
    fn tstz_unique_is_rejected() {
        assert!(parse_column("happened_at", "tstz^").is_err());
    }

    #[test]
    fn json_unique_is_rejected() {
        // Postgres has no btree operator class for `json` (use `jsonb`).
        assert!(parse_column("payload", "json^").is_err());
        // jsonb unique is fine (jsonb has a btree opclass).
        assert!(parse_column("payload", "jsonb^").is_ok());
    }

    #[test]
    fn json_and_jsonb_are_two_column_types() {
        let method = |spec| parse_column("payload", spec).expect("parse").orm_call().0;
        assert_eq!(method("json"), "json");
        assert_eq!(method("jsonb!"), "jsonb");
    }

    #[test]
    fn enum_empty_value_list_is_rejected() {
        assert!(parse_column("status", "enum:").is_err());
    }

    #[test]
    fn decimal_len_non_numeric_is_rejected() {
        assert!(parse_column("price", "decimal_len:abc").is_err());
    }

    #[test]
    fn decimal_len_wrong_arity_is_rejected() {
        assert!(parse_column("price", "decimal_len:1").is_err());
    }

    #[test]
    fn unknown_type_is_rejected() {
        assert!(parse_column("thing", "not_a_real_type").is_err());
    }

    #[test]
    fn array_unsupported_inner_is_rejected() {
        assert!(parse_column("things", "array:uuid").is_err());
    }

    // ---- derivations: representative table test ---------------------------

    /// One row per `ScalarType`, exercising every derivation. This is the
    /// coverage that replaces the old snapshot-only guarantee: it directly
    /// asserts the exact `ColType::…` string, DTO Rust type, ts-rs override
    /// and form control for both a required and a nullable (and, where a
    /// `ColType::*Uniq` exists, a unique) instance of every type.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn derivations_table() {
        struct Case {
            name: &'static str,
            spec: &'static str,
            col_type: &'static str,
            dto_rust_type: &'static str,
            ts_type: Option<&'static str>,
            form: FormKind,
        }

        let cases = vec![
            // string
            Case {
                name: "title",
                spec: "string!",
                col_type: "String",
                dto_rust_type: "String",
                ts_type: None,
                form: FormKind::Text,
            },
            Case {
                name: "title",
                spec: "string",
                col_type: "StringNull",
                dto_rust_type: "Option<String>",
                ts_type: None,
                form: FormKind::Text,
            },
            Case {
                name: "title",
                spec: "string^",
                col_type: "StringUniq",
                dto_rust_type: "String",
                ts_type: None,
                form: FormKind::Text,
            },
            // text
            Case {
                name: "body",
                spec: "text!",
                col_type: "Text",
                dto_rust_type: "String",
                ts_type: None,
                form: FormKind::Textarea,
            },
            Case {
                name: "body",
                spec: "text",
                col_type: "TextNull",
                dto_rust_type: "Option<String>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            // uuid
            Case {
                name: "pid",
                spec: "uuid!",
                col_type: "Uuid",
                dto_rust_type: "Uuid",
                ts_type: Some("string"),
                form: FormKind::Text,
            },
            Case {
                name: "pid",
                spec: "uuid",
                col_type: "UuidNull",
                dto_rust_type: "Option<Uuid>",
                ts_type: Some("string | null"),
                form: FormKind::Text,
            },
            Case {
                name: "pid",
                spec: "uuid^",
                col_type: "UuidUniq",
                dto_rust_type: "Uuid",
                ts_type: Some("string"),
                form: FormKind::Text,
            },
            // small_int
            Case {
                name: "rank",
                spec: "small_int!",
                col_type: "SmallInteger",
                dto_rust_type: "i16",
                ts_type: Some("number"),
                form: FormKind::Number,
            },
            Case {
                name: "rank",
                spec: "small_int",
                col_type: "SmallIntegerNull",
                dto_rust_type: "Option<i16>",
                ts_type: Some("number | null"),
                form: FormKind::Number,
            },
            // int -- 64-bit (BigInteger/i64): SQLite has no 32-bit integer, so a
            // portable scaffold must not emit a 32-bit `int`.
            Case {
                name: "hits",
                spec: "int!",
                col_type: "BigInteger",
                dto_rust_type: "i64",
                ts_type: Some("number"),
                form: FormKind::Number,
            },
            Case {
                name: "hits",
                spec: "int",
                col_type: "BigIntegerNull",
                dto_rust_type: "Option<i64>",
                ts_type: Some("number | null"),
                form: FormKind::Number,
            },
            // big_int -- 64-bit
            Case {
                name: "views",
                spec: "big_int!",
                col_type: "BigInteger",
                dto_rust_type: "i64",
                ts_type: Some("number"),
                form: FormKind::Number,
            },
            Case {
                name: "views",
                spec: "big_int",
                col_type: "BigIntegerNull",
                dto_rust_type: "Option<i64>",
                ts_type: Some("number | null"),
                form: FormKind::Number,
            },
            // small_unsigned -> signed SmallInteger (i16) for cross-backend
            // portability (sea-orm's SmallUnsigned is i16 on SQLite but i32 on
            // Postgres, breaking the generated model/DTO on Postgres).
            Case {
                name: "small_qty",
                spec: "small_unsigned!",
                col_type: "SmallInteger",
                dto_rust_type: "i16",
                ts_type: Some("number"),
                form: FormKind::Number,
            },
            Case {
                name: "small_qty",
                spec: "small_unsigned",
                col_type: "SmallIntegerNull",
                dto_rust_type: "Option<i16>",
                ts_type: Some("number | null"),
                form: FormKind::Number,
            },
            // big_unsigned
            Case {
                name: "big_qty",
                spec: "big_unsigned!",
                col_type: "BigUnsigned",
                dto_rust_type: "i64",
                ts_type: Some("number"),
                form: FormKind::Number,
            },
            Case {
                name: "big_qty",
                spec: "big_unsigned",
                col_type: "BigUnsignedNull",
                dto_rust_type: "Option<i64>",
                ts_type: Some("number | null"),
                form: FormKind::Number,
            },
            // float
            Case {
                name: "weight",
                spec: "float!",
                col_type: "Float",
                dto_rust_type: "f32",
                ts_type: None,
                form: FormKind::Number,
            },
            Case {
                name: "weight",
                spec: "float",
                col_type: "FloatNull",
                dto_rust_type: "Option<f32>",
                ts_type: None,
                form: FormKind::Number,
            },
            // double
            Case {
                name: "precise_weight",
                spec: "double!",
                col_type: "Double",
                dto_rust_type: "f64",
                ts_type: None,
                form: FormKind::Number,
            },
            Case {
                name: "precise_weight",
                spec: "double",
                col_type: "DoubleNull",
                dto_rust_type: "Option<f64>",
                ts_type: None,
                form: FormKind::Number,
            },
            // decimal
            Case {
                name: "price",
                spec: "decimal!",
                col_type: "Decimal",
                dto_rust_type: "Decimal",
                ts_type: Some("string"),
                form: FormKind::Number,
            },
            Case {
                name: "price",
                spec: "decimal",
                col_type: "DecimalNull",
                dto_rust_type: "Option<Decimal>",
                ts_type: Some("string | null"),
                form: FormKind::Number,
            },
            // decimal_len
            Case {
                name: "price",
                spec: "decimal_len:10:2!",
                col_type: "DecimalLen(10, 2)",
                dto_rust_type: "Decimal",
                ts_type: Some("string"),
                form: FormKind::Number,
            },
            Case {
                name: "price",
                spec: "decimal_len:10:2",
                col_type: "DecimalLenNull(10, 2)",
                dto_rust_type: "Option<Decimal>",
                ts_type: Some("string | null"),
                form: FormKind::Number,
            },
            Case {
                name: "price",
                spec: "decimal_len:10:2^",
                col_type: "DecimalLenUniq(10, 2)",
                dto_rust_type: "Decimal",
                ts_type: Some("string"),
                form: FormKind::Number,
            },
            // money
            Case {
                name: "amount",
                spec: "money!",
                col_type: "Money",
                dto_rust_type: "Decimal",
                ts_type: Some("string"),
                form: FormKind::Number,
            },
            Case {
                name: "amount",
                spec: "money",
                col_type: "MoneyNull",
                dto_rust_type: "Option<Decimal>",
                ts_type: Some("string | null"),
                form: FormKind::Number,
            },
            // bool (no unique variant exists)
            Case {
                name: "active",
                spec: "bool!",
                col_type: "Boolean",
                dto_rust_type: "bool",
                ts_type: None,
                form: FormKind::Checkbox,
            },
            Case {
                name: "active",
                spec: "bool",
                col_type: "BooleanNull",
                dto_rust_type: "Option<bool>",
                ts_type: None,
                form: FormKind::Checkbox,
            },
            // date
            Case {
                name: "born_on",
                spec: "date!",
                col_type: "Date",
                dto_rust_type: "Date",
                ts_type: Some("string"),
                form: FormKind::DateTime,
            },
            Case {
                name: "born_on",
                spec: "date",
                col_type: "DateNull",
                dto_rust_type: "Option<Date>",
                ts_type: Some("string | null"),
                form: FormKind::DateTime,
            },
            // time
            Case {
                name: "starts_at",
                spec: "time!",
                col_type: "Time",
                dto_rust_type: "Time",
                ts_type: Some("string"),
                form: FormKind::DateTime,
            },
            Case {
                name: "starts_at",
                spec: "time",
                col_type: "TimeNull",
                dto_rust_type: "Option<Time>",
                ts_type: Some("string | null"),
                form: FormKind::DateTime,
            },
            // date_time
            Case {
                name: "posted_at",
                spec: "date_time!",
                col_type: "DateTime",
                dto_rust_type: "DateTime",
                ts_type: Some("string"),
                form: FormKind::DateTime,
            },
            Case {
                name: "posted_at",
                spec: "date_time",
                col_type: "DateTimeNull",
                dto_rust_type: "Option<DateTime>",
                ts_type: Some("string | null"),
                form: FormKind::DateTime,
            },
            // tstz (no unique variant exists)
            Case {
                name: "happened_at",
                spec: "tstz!",
                col_type: "TimestampWithTimeZone",
                dto_rust_type: "DateTimeWithTimeZone",
                ts_type: Some("string"),
                form: FormKind::DateTime,
            },
            Case {
                name: "happened_at",
                spec: "tstz",
                col_type: "TimestampWithTimeZoneNull",
                dto_rust_type: "Option<DateTimeWithTimeZone>",
                ts_type: Some("string | null"),
                form: FormKind::DateTime,
            },
            // json
            Case {
                name: "payload",
                spec: "json!",
                col_type: "Json",
                dto_rust_type: "serde_json::Value",
                ts_type: Some("unknown"),
                form: FormKind::Textarea,
            },
            Case {
                name: "payload",
                spec: "json",
                col_type: "JsonNull",
                dto_rust_type: "Option<serde_json::Value>",
                ts_type: Some("unknown | null"),
                form: FormKind::Textarea,
            },
            // jsonb
            Case {
                name: "payload",
                spec: "jsonb!",
                col_type: "JsonBinary",
                dto_rust_type: "serde_json::Value",
                ts_type: Some("unknown"),
                form: FormKind::Textarea,
            },
            Case {
                name: "payload",
                spec: "jsonb",
                col_type: "JsonBinaryNull",
                dto_rust_type: "Option<serde_json::Value>",
                ts_type: Some("unknown | null"),
                form: FormKind::Textarea,
            },
            // blob
            Case {
                name: "data",
                spec: "blob!",
                col_type: "Blob",
                dto_rust_type: "Vec<u8>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            Case {
                name: "data",
                spec: "blob",
                col_type: "BlobNull",
                dto_rust_type: "Option<Vec<u8>>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            // var_binary
            Case {
                name: "data",
                spec: "var_binary:16!",
                col_type: "VarBinary(16)",
                dto_rust_type: "Vec<u8>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            Case {
                name: "data",
                spec: "var_binary:16",
                col_type: "VarBinaryNull(16)",
                dto_rust_type: "Option<Vec<u8>>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            // binary_len
            Case {
                name: "data",
                spec: "binary_len:16!",
                col_type: "BinaryLen(16)",
                dto_rust_type: "Vec<u8>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            Case {
                name: "data",
                spec: "binary_len:16",
                col_type: "BinaryLenNull(16)",
                dto_rust_type: "Option<Vec<u8>>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            // enum -- dto type derives from the column name
            Case {
                name: "status",
                spec: "enum:draft,published!",
                col_type: "String",
                dto_rust_type: "Status",
                ts_type: None,
                form: FormKind::Select(vec!["draft".to_string(), "published".to_string()]),
            },
            Case {
                name: "status",
                spec: "enum:draft,published",
                col_type: "StringNull",
                dto_rust_type: "Option<Status>",
                ts_type: None,
                form: FormKind::Select(vec!["draft".to_string(), "published".to_string()]),
            },
            // array
            Case {
                name: "tags",
                spec: "array:string!",
                col_type: "array(ArrayColType::String)",
                dto_rust_type: "Vec<String>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            Case {
                name: "tags",
                spec: "array:string",
                col_type: "array_null(ArrayColType::String)",
                dto_rust_type: "Option<Vec<String>>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            Case {
                name: "tags",
                spec: "array:string^",
                col_type: "array_uniq(ArrayColType::String)",
                dto_rust_type: "Vec<String>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            Case {
                name: "scores",
                spec: "array:big_int!",
                col_type: "array(ArrayColType::BigInt)",
                dto_rust_type: "Vec<i64>",
                ts_type: None,
                form: FormKind::Textarea,
            },
            // references
            Case {
                name: "user",
                spec: "references",
                col_type: "BigInteger",
                dto_rust_type: "i64",
                ts_type: Some("number"),
                form: FormKind::Number,
            },
            Case {
                name: "user",
                spec: "references?",
                col_type: "BigInteger",
                dto_rust_type: "Option<i64>",
                ts_type: Some("number | null"),
                form: FormKind::Number,
            },
        ];

        for case in cases {
            let c = col(case.name, case.spec);
            assert_eq!(
                c.col_type(),
                case.col_type,
                "col_type mismatch for `{}:{}`",
                case.name,
                case.spec
            );
            assert_eq!(
                c.dto_rust_type(),
                case.dto_rust_type,
                "dto_rust_type mismatch for `{}:{}`",
                case.name,
                case.spec
            );
            assert_eq!(
                c.ts_type(),
                case.ts_type.map(std::string::ToString::to_string),
                "ts_type mismatch for `{}:{}`",
                case.name,
                case.spec
            );
            assert_eq!(
                c.form_input(),
                case.form,
                "form_input mismatch for `{}:{}`",
                case.name,
                case.spec
            );
        }
    }

    #[test]
    fn unsigned_scalar_type_derivations_are_reachable_even_though_dsl_does_not_expose_it() {
        // `ScalarType::Unsigned` is part of the type model (mirroring
        // `schema.rs`'s `ColType::Unsigned`) but the `unsigned` DSL keyword
        // is kept as an alias of `big_unsigned` to preserve the retired
        // field-type-mapping JSON's exact semantics (see
        // `scalar_from_base_name`). Directly construct a `Column` to verify
        // the variant's own derivations still hold, so the type stays
        // exercised even though nothing in the parser can reach it today.
        let required = Column {
            name: "small_qty".to_string(),
            kind: ColumnKind::Scalar(ScalarType::Unsigned),
            nullable: false,
            unique: false,
            index: false,
        };
        assert_eq!(required.col_type(), "Unsigned");
        assert_eq!(required.dto_rust_type(), "u32");
        assert_eq!(required.ts_type(), Some("number".to_string()));
        assert_eq!(required.form_input(), FormKind::Number);

        let nullable = Column {
            nullable: true,
            ..required
        };
        assert_eq!(nullable.col_type(), "UnsignedNull");
        assert_eq!(nullable.dto_rust_type(), "Option<u32>");
        assert_eq!(nullable.ts_type(), Some("number | null".to_string()));

        let unique = Column {
            name: "small_qty".to_string(),
            kind: ColumnKind::Scalar(ScalarType::Unsigned),
            nullable: false,
            unique: true,
            index: false,
        };
        assert_eq!(unique.col_type(), "UnsignedUniq");
    }

    // ---- columns_from_fields ------------------------------------------------

    fn field(name: &str, spec: &str) -> (String, String) {
        (name.to_string(), spec.to_string())
    }

    #[test]
    fn columns_from_fields_parses_each_field() {
        let fields = vec![field("title", "string!"), field("user", "references")];
        let cols = columns_from_fields(&fields).expect("failed to parse fields");
        assert_eq!(cols.len(), 2);
        assert_eq!(cols[0].name, "title");
        assert_eq!(cols[0].kind, ColumnKind::Scalar(ScalarType::String));
        assert_eq!(
            cols[1].kind,
            ColumnKind::Reference {
                target: "user".to_string(),
                fk_field: None
            }
        );
    }

    #[test]
    fn columns_from_fields_skips_ignore_fields() {
        let fields = vec![
            field("title", "string!"),
            field("created_at", "date_time"),
            field("updated_at", "date_time"),
            field("create_at", "date_time"),
            field("update_at", "date_time"),
        ];
        let cols = columns_from_fields(&fields).expect("failed to parse fields");
        assert_eq!(cols.len(), 1);
        assert_eq!(cols[0].name, "title");
    }

    #[test]
    fn columns_from_fields_propagates_parse_errors() {
        assert!(columns_from_fields(&[field("thing", "not_a_real_type")]).is_err());
    }

    #[test]
    fn columns_from_fields_empty_input_is_empty_output() {
        assert_eq!(
            columns_from_fields(&[]).expect("failed to parse fields"),
            vec![]
        );
    }
}
