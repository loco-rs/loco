//! What the migrations have built so far, replayed from their recorded operations.
//! SQLite needs it to rebuild a table: the new table is the old definition
//! with the change applied, and the old definition is only known from the migrations.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::ast::ddl::{
    ColType, ColumnDef, DdlOp, ExclusionDef, FkAction, ForeignKeyDef, IndexDef, TableDef, UniqueDef,
};
use crate::error::{DatabaseError, Dialect, Error, Result};

mod conditional;
pub(super) use conditional::{
    acts_on, asked, is_asked, lines, parsed, told, undoes, Decided, QUESTION,
};
use conditional::{Outcome, Recorded};

/// The longest identifier a dialect takes, in bytes (Rails `max_identifier_length`:
/// PostgreSQL 63, SQLite 64).
#[must_use]
pub const fn identifier_limit(dialect: Dialect) -> usize {
    match dialect {
        Dialect::Postgres => 63,
        _ => 64,
    }
}

/// The longest name in any dialect; `Schema` checks against it before a dialect is
/// known, and `Catalog::resolve` against the dialect's own.
pub(super) const MAX_IDENTIFIER: usize = 64;

/// Rails' `max_index_name_size`: a derived index name longer than this is shortened.
const MAX_INDEX_NAME: usize = 62;

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// SHA-256, for the hash Rails puts in a shortened index name. The first two words
/// are all a name needs.
#[allow(clippy::many_single_char_names)]
pub(super) fn sha256(data: &[u8]) -> [u32; 8] {
    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bits = u64::try_from(data.len())
        .unwrap_or(u64::MAX)
        .wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bits.to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (slot, word) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *slot = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (k, word) in SHA256_K.iter().zip(w) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(*k)
                .wrapping_add(word);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(s0.wrapping_add(maj));
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    state
}

/// The name Rails gives an index (`generate_index_name`):
/// `index_<table>_on_<a>_and_<b>`, and for an expression index its words joined by
/// `_`. A name over 62 bytes becomes `idx_on_<a>_<b>` cut to 51 bytes, then `_` and
/// the first ten hex digits of the long name's SHA-256.
#[must_use]
pub fn index_name(table: &str, columns: &[String], expression: Option<&str>) -> String {
    let words = index_words(columns, expression);
    let name = legacy_index_name(table, columns, expression);
    if name.len() <= MAX_INDEX_NAME {
        return name;
    }
    let digest = sha256(name.as_bytes());
    let hash = format!("{:08x}{:08x}", digest[0], digest[1]);
    let short = format!("idx_on_{}", words.join("_"));
    let mut cut = short.len().min(MAX_INDEX_NAME - 11);
    while !short.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}_{}", &short[..cut], &hash[..10])
}

fn index_words(columns: &[String], expression: Option<&str>) -> Vec<String> {
    match expression {
        Some(expression) if columns.is_empty() => vec![expression
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("_")],
        _ => columns.to_vec(),
    }
}

/// `index_<table>_on_<columns>` whatever its length: the name `Migration[7.0]` and older give
/// (Rails `legacy_index_name`), which is then held to the identifier limit instead of shortened.
#[must_use]
pub fn legacy_index_name(table: &str, columns: &[String], expression: Option<&str>) -> String {
    let table = table.replace('"', "");
    format!(
        "index_{table}_on_{}",
        index_words(columns, expression).join("_and_")
    )
}

fn derived_name(index: &IndexDef) -> String {
    index_name(&index.table, &index.columns, index.expression.as_deref())
}

/// The same table: a schema counts when both name one (PostgreSQL leaves out the one it finds
/// the table in).
fn same_table(a: &str, b: &str) -> bool {
    use crate::render::ddl::split_table_name;
    if a == b {
        return true;
    }
    let ((a_schema, a), (b_schema, b)) = (split_table_name(a), split_table_name(b));
    a == b && (a_schema.is_none() || b_schema.is_none() || a_schema == b_schema)
}

/// `held` has everything `wanted` was given but its columns (Rails `defined_for?`).
fn has_given(held: &ForeignKeyDef, wanted: &ForeignKeyDef) -> bool {
    let action = |a: Option<FkAction>| a.filter(|a| *a != FkAction::NoAction);
    let given = wanted.given;
    (wanted.ref_table.is_empty() || same_table(&held.ref_table, &wanted.ref_table))
        && (!given.name || held.name == wanted.name)
        && (!given.primary_key || held.ref_columns == wanted.ref_columns)
        && (!given.validate || held.validate == wanted.validate)
        && wanted
            .on_delete
            .is_none_or(|a| action(Some(a)) == action(held.on_delete))
        && wanted
            .on_update
            .is_none_or(|a| action(Some(a)) == action(held.on_update))
        && (!wanted.deferrable || (held.deferrable && held.immediate == wanted.immediate))
}

/// The serial type of a column `op` makes: PostgreSQL fills one from its sequence, and SQLite fills
/// only a primary key.
fn serial_column(op: &DdlOp) -> Option<&'static str> {
    let columns = match op {
        DdlOp::CreateTable { def, .. } => &def.columns[..],
        DdlOp::AddColumn { column, .. } | DdlOp::ChangeColumn { column, .. } => {
            std::slice::from_ref(column)
        }
        _ => &[],
    };
    let plain = columns.iter().filter(|column| !column.primary_key);
    plain.map(|column| &column.ty).find_map(|ty| match ty {
        ColType::Raw(ty) if ty == "serial" => Some("serial columns"),
        ColType::Raw(ty) if ty == "bigserial" => Some("bigserial columns"),
        ColType::Raw(ty) if ty == "smallserial" => Some("smallserial columns"),
        _ => None,
    })
}

/// Where the key a removal or `validate_foreign_key` means is in `keys` (Rails `foreign_key_for`):
/// one with every option given. With the columns inferred, a table with no key on them gives any
/// of its keys, and so does a name. Of several, the one that has the default name, else the first.
pub(super) fn find_foreign_key(keys: &[ForeignKeyDef], wanted: &ForeignKeyDef) -> Option<usize> {
    if wanted.given.table_alone {
        let mut meant = (0..keys.len()).filter(|at| has_given(&keys[*at], wanted));
        return meant.next().filter(|_| meant.next().is_none());
    }
    let any_column = wanted.columns.is_empty()
        || (wanted.any_column
            && (wanted.given.name || !keys.iter().any(|k| k.columns == wanted.columns)));
    let meant =
        |k: &ForeignKeyDef| (any_column || k.columns == wanted.columns) && has_given(k, wanted);
    keys.iter()
        .position(|k| k.name == wanted.name && meant(k))
        .or_else(|| keys.iter().position(meant))
}

/// Whether `if_exists` finds a key to remove: it asks for the table and the columns alone, so a
/// key there with other options is an error, as in Rails.
pub(super) fn foreign_key_is_there(keys: &[ForeignKeyDef], wanted: &ForeignKeyDef) -> bool {
    keys.iter().any(|k| {
        (wanted.ref_table.is_empty() || same_table(&k.ref_table, &wanted.ref_table))
            && (wanted.any_column || k.columns == wanted.columns)
    })
}

/// Rails' `ArgumentError` for a key the table does not have.
pub(super) fn no_foreign_key(wanted: &ForeignKeyDef) -> String {
    let mut message = format!("Table '{}' has no foreign key for ", wanted.table);
    let by_columns = wanted.ref_table.is_empty() && !wanted.given.name;
    if by_columns {
        let _ = write!(message, "column: {}", wanted.columns.join(", "));
    } else if wanted.ref_table.is_empty() {
        message.push_str(&wanted.name);
    } else {
        message.push_str(&wanted.ref_table);
    }
    if wanted.given.table_alone {
        message.push_str(", or has several: name the column with `.column(..)`");
    }
    let mut given = Vec::new();
    if !wanted.columns.is_empty() && !wanted.any_column && !by_columns {
        given.push(wanted.columns.join(", "));
    }
    if wanted.given.name && !wanted.ref_table.is_empty() {
        given.push(format!("name: {}", wanted.name));
    }
    if wanted.given.primary_key {
        given.push(format!("primary_key: {}", wanted.ref_columns.join(", ")));
    }
    if let Some(action) = wanted.on_delete {
        given.push(format!("on_delete: {action:?}"));
    }
    if let Some(action) = wanted.on_update {
        given.push(format!("on_update: {action:?}"));
    }
    if wanted.deferrable {
        given.push("deferrable".to_owned());
    }
    if wanted.given.validate {
        given.push(format!("validate: {}", wanted.validate));
    }
    if !given.is_empty() {
        let _ = write!(message, " ({})", given.join("; "));
    }
    message
}

/// `add_foreign_key(.., if_not_exists: true)` finds the key it would add: the same
/// columns to the same table, and the same referenced key when one was given.
fn same_added_key(held: &ForeignKeyDef, added: &ForeignKeyDef) -> bool {
    held.columns == added.columns
        && same_table(&held.ref_table, &added.ref_table)
        && (!added.given.primary_key || held.ref_columns == added.ref_columns)
}

/// Where the index a `remove_index` means is in `indexes` (Rails `index_name_for_remove`): the
/// name when one was given, the columns when some were, and the options an index is told apart by
/// (`unique`, `include`, `nulls_not_distinct`). `Err` names the indexes when several fit.
pub(super) fn find_index(
    indexes: &[IndexDef],
    wanted: &IndexDef,
) -> std::result::Result<Option<usize>, Vec<String>> {
    let by_name = wanted.named || wanted.columns.is_empty() || wanted.expression.is_some();
    let name = crate::render::ddl::split_table_name(&wanted.name).1;
    let meant = |i: &IndexDef| {
        (!by_name || i.name == wanted.name || i.name == name)
            && (wanted.columns.is_empty()
                || wanted.expression.is_some()
                // Rails compares the names the columns give, so `"a_and_b"` is `["a", "b"]`.
                || (i.columns.join("_and_") == wanted.columns.join("_and_")
                    && i.expression.is_none()))
            && (!wanted.unique || i.unique)
            && (!wanted.nulls_not_distinct || i.nulls_not_distinct)
            && (wanted.include.is_empty() || i.include == wanted.include)
    };
    let found: Vec<usize> = (0..indexes.len()).filter(|n| meant(&indexes[*n])).collect();
    match found[..] {
        [] => Ok(None),
        [at] => Ok(Some(at)),
        _ if wanted.made && found.iter().any(|n| indexes[*n].name == wanted.name) => {
            Ok(indexes.iter().position(|i| i.name == wanted.name))
        }
        [at, ..] if wanted.with_column => Ok(Some(at)),
        _ => Err(found.iter().map(|n| indexes[*n].name.clone()).collect()),
    }
}

/// `wanted` as it is dropped: under the name `found`, in the schema `wanted` names it in.
pub(super) fn index_found(wanted: &IndexDef, found: &str) -> IndexDef {
    let (schema, name) = crate::render::ddl::split_table_name(&wanted.name);
    let in_schema = schema.is_some() && name == found;
    IndexDef {
        name: if in_schema { &wanted.name } else { found }.to_owned(),
        made: wanted.made || !in_schema,
        ..wanted.clone()
    }
}

/// Where the constraint a `remove_unique_constraint` means is in `uniques` (Rails
/// `unique_constraint_for`): the name and the columns, each when given (an empty one was not), and
/// the options. Of several, the one that has the default name, else the first.
fn find_unique(uniques: &[UniqueDef], wanted: &UniqueDef) -> Option<usize> {
    let meant = |u: &UniqueDef| {
        (wanted.name.is_empty() || u.name == wanted.name)
            && (wanted.columns.is_empty() || u.columns == wanted.columns)
            && (!wanted.nulls_not_distinct || u.nulls_not_distinct)
            && (wanted.deferrable.is_none() || u.deferrable == wanted.deferrable)
    };
    let default = super::schema::unique_constraint_name(&wanted.table, &wanted.columns);
    uniques
        .iter()
        .position(|u| u.name == default && meant(u))
        .or_else(|| uniques.iter().position(meant))
}

/// Where the constraint a `remove_exclusion_constraint` means is in `exclusions`: the one of the
/// name given or of the expression's default name (Rails `exclusion_constraint_for`), else one
/// under another name with the whole definition given.
fn find_exclusion(exclusions: &[ExclusionDef], wanted: &ExclusionDef) -> Option<usize> {
    if !wanted.name.is_empty() {
        return exclusions.iter().position(|e| e.name == wanted.name);
    }
    let default = super::schema::exclusion_constraint_name(&wanted.table, &wanted.expression);
    let meant = |e: &ExclusionDef| {
        e.expression == wanted.expression
            && (wanted.using.is_none() || e.using == wanted.using)
            && (wanted.where_.is_none() || e.where_ == wanted.where_)
            && (wanted.deferrable.is_none() || e.deferrable == wanted.deferrable)
    };
    exclusions
        .iter()
        .position(|e| e.name == default)
        .or_else(|| exclusions.iter().position(meant))
}

/// The table SQLite has to rebuild for `op`, when `ALTER TABLE` cannot do it.
const fn rebuilt_table(op: &DdlOp) -> Option<&String> {
    match op {
        DdlOp::AddColumn { table, column, .. } if !sqlite_can_add(column) => Some(table),
        DdlOp::RemoveColumn { table, .. }
        | DdlOp::ChangeColumn { table, .. }
        | DdlOp::ChangeNull { table, .. }
        | DdlOp::ChangeDefault { table, .. }
        | DdlOp::AddCheck { table, .. }
        | DdlOp::RemoveCheck { table, .. } => Some(table),
        DdlOp::AddForeignKey(fk) | DdlOp::RemoveForeignKey(fk) => Some(&fk.table),
        _ => None,
    }
}

/// The table `op` cannot be planned without: rebuilt by SQLite (`true`), or asked which of its
/// indexes, keys or constraints is meant.
fn read_table(op: &DdlOp, dialect: Dialect) -> Option<(&String, bool)> {
    if dialect == Dialect::Sqlite
        && let Some(table) = rebuilt_table(op)
    {
        return Some((table, true));
    }
    let table = match op {
        DdlOp::RemoveIndex(index) => &index.table,
        // The names of its indexes follow.
        DdlOp::RenameColumn { table, .. } | DdlOp::RenameTable { to: table, .. } => table,
        // SQLite makes the index again under its new name.
        DdlOp::RenameIndexTo { table, .. } if dialect == Dialect::Sqlite => table,
        DdlOp::RemoveConstraint { table, .. } => {
            return Some((table, dialect == Dialect::Sqlite));
        }
        _ if dialect == Dialect::Sqlite => return None,
        DdlOp::RemoveForeignKey(fk) | DdlOp::ValidateForeignKey(fk) => &fk.table,
        // Asked whether it is there; `ADD CONSTRAINT` has no `IF NOT EXISTS`.
        DdlOp::AddForeignKey(fk) if fk.if_exists => &fk.table,
        DdlOp::AddCheck { table, check } if check.if_exists => table,
        DdlOp::RemoveUnique(unique) => &unique.table,
        DdlOp::RemoveExclusion(exclusion) => &exclusion.table,
        DdlOp::RemoveCheck { table, .. } | DdlOp::ValidateCheck { table, .. } => table,
        _ => return None,
    };
    Some((table, false))
}

/// The tables `steps` cannot be planned without; `true` for one that is rebuilt ([`read_table`]).
fn read_tables<'a>(
    steps: impl Iterator<Item = &'a DdlOp>,
    dialect: Dialect,
) -> BTreeMap<String, bool> {
    fn collect(op: &DdlOp, dialect: Dialect, out: &mut BTreeMap<String, bool>) {
        if let DdlOp::Bulk { ops, .. } = op {
            for op in ops {
                collect(op, dialect, out);
            }
        } else if let Some((table, rebuilt)) = read_table(op, dialect) {
            *out.entry(table.clone()).or_default() |= rebuilt;
        }
    }
    let mut out = BTreeMap::new();
    steps.for_each(|step| collect(step, dialect, &mut out));
    out
}

/// Whether SQLite may rebuild a table for `step`.
pub(super) fn may_rebuild(step: &DdlOp) -> bool {
    read_tables(std::iter::once(step), Dialect::Sqlite)
        .values()
        .any(|rebuilt| *rebuilt)
        || matches!(step, DdlOp::AddEnumValue { .. })
}

/// Planning without a database cannot know what `execute()` left. The runner reads it.
pub(super) const EXECUTE_CHANGED: &str = "rebuilding a SQLite table that execute() changed in the same migration (give the execute() a migration of its own)";

/// The names that tables have in the database before the steps that rename them.
#[derive(Default)]
struct Renamed(BTreeMap<String, String>);

impl Renamed {
    fn follow(&mut self, step: &DdlOp) {
        if let DdlOp::RenameTable { from, to, .. } = step {
            let before = self.0.remove(from).unwrap_or_else(|| from.clone());
            self.0.insert(to.clone(), before);
        }
    }

    fn before(&self, table: String) -> String {
        self.0.get(&table).cloned().unwrap_or(table)
    }
}

/// Whether planning failed on a table that the database has to be read for.
pub(super) fn is_unread(error: &Error) -> bool {
    match error {
        Error::Unsupported { feature, .. } => *feature == EXECUTE_CHANGED,
        Error::Database(e) => e.message.starts_with("Could not find table"),
        _ => false,
    }
}

#[derive(Clone, Debug)]
struct Table {
    def: TableDef,
    indexes: Vec<IndexDef>,
    /// `UNIQUE` and exclusion constraints added by migrations (PostgreSQL).
    uniques: Vec<UniqueDef>,
    exclusions: Vec<ExclusionDef>,
    /// Changed by `execute()`: its definition is no longer known.
    tainted: bool,
    /// Read from the database.
    live: bool,
}

#[derive(Clone, Debug, Default)]
#[allow(clippy::struct_excessive_bools, reason = "independent facts")]
pub struct Catalog {
    tables: BTreeMap<String, Table>,
    enums: BTreeMap<String, Vec<String>>,
    views: BTreeMap<String, String>,
    /// The runner reads the views and triggers a SQLite rebuild has to recreate from the
    /// database, so a rebuild is planned without them.
    live_dependents: bool,
    /// What the conditional operations (`if_exists`, `if_not_exists`) did, by object, the last
    /// one last. Their inverse undoes that.
    outcomes: BTreeMap<String, Vec<Outcome>>,
    /// What the migration that is replayed recorded of its own.
    recorded: Recorded,
    /// What the database said of the operations planned next: whether they have something to do.
    facts: BTreeMap<String, bool>,
    /// Planned without a database.
    offline: bool,
    /// The operation being resolved is `Migration[7.0]` or older: a derived index name is not shortened.
    legacy_names: bool,
    /// A migration that ran is no longer in the code: what it changed is not known here.
    pub(super) incomplete: bool,
}

const fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// True when `word` appears in `text` as a whole identifier.
pub fn mentions(text: &str, word: &str) -> bool {
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find(word) {
        let start = from + at;
        let end = start + word.len();
        let before = start == 0 || !is_word_byte(bytes[start - 1]);
        let after = end >= bytes.len() || !is_word_byte(bytes[end]);
        if before && after {
            return true;
        }
        from = start + word.len().max(1);
        if from > text.len() {
            break;
        }
    }
    false
}

/// Where the SQL expression `text` names the column `name`: the byte range of each, quotes included. A string, a
/// function (`name(`), a type (`AS name`, `::name`) and a collation of that name are not the column.
fn column_uses(text: &str, name: &str) -> Vec<std::ops::Range<usize>> {
    let bytes = text.as_bytes();
    let mut uses = Vec::new();
    // Whether what comes next is the name of a type or a collation.
    let mut typed = false;
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        match bytes[at] {
            quote @ (b'\'' | b'"' | b'`') => {
                at += 1;
                while at < bytes.len() {
                    if bytes[at] != quote {
                        at += 1;
                    } else if bytes.get(at + 1) == Some(&quote) {
                        at += 2;
                    } else {
                        break;
                    }
                }
                at = (at + 1).min(bytes.len());
                let mark = char::from(quote).to_string();
                let quoted = format!(
                    "{mark}{}{mark}",
                    name.replace(quote as char, &mark.repeat(2))
                );
                if quote != b'\'' && text[start..at] == quoted && !typed {
                    uses.push(start..at);
                }
                typed = false;
            }
            b if is_word_byte(b) || !b.is_ascii() => {
                while at < bytes.len() && (is_word_byte(bytes[at]) || !bytes[at].is_ascii()) {
                    at += 1;
                }
                let word = &text[start..at];
                let called = text[at..].trim_start().starts_with('(');
                if word.eq_ignore_ascii_case(name) && !called && !typed {
                    uses.push(start..at);
                }
                typed = word.eq_ignore_ascii_case("as") || word.eq_ignore_ascii_case("collate");
            }
            b => {
                at += 1;
                if b == b':' {
                    typed = start > 0 && bytes[start - 1] == b':';
                } else if !b.is_ascii_whitespace() {
                    typed = false;
                }
            }
        }
    }
    uses
}

/// Whether the SQL expression `text` reads the column `name`.
fn reads_column(text: &str, name: &str) -> bool {
    !column_uses(text, name).is_empty()
}

/// Whether the check `text` only lists the values `column` may have: `status IN ('a', 'b')`, or as
/// PostgreSQL writes it, `((status)::text = ANY ((ARRAY['a'::character varying])::text[]))`.
pub(super) fn lists_values(text: &str, column: &str) -> bool {
    // The values may hold anything.
    let parts = text.split('\'').enumerate();
    let text: String = parts
        .map(|(n, part)| if n % 2 == 0 { part } else { "0" })
        .collect();
    let text = text.trim_start_matches(|c: char| c == '(' || c.is_whitespace());
    let quoted = crate::render::quote::ident(column);
    let spellings = [
        quoted,
        format!("[{column}]"),
        format!("`{column}`"),
        column.to_owned(),
    ];
    let Some(rest) = spellings.iter().find_map(|name| {
        let start = text.get(..name.len())?;
        start
            .eq_ignore_ascii_case(name)
            .then(|| text[name.len()..].trim_start_matches(|c: char| c == ')' || c.is_whitespace()))
    }) else {
        return false;
    };
    let list = if let Some(cast) = rest.strip_prefix("::") {
        cast.split_once(" = ").map(|(_, list)| list)
    } else if let Some(list) = rest.strip_prefix('=') {
        Some(list)
    } else {
        rest.get(..2)
            .filter(|word| word.eq_ignore_ascii_case("in"))
            .map(|_| &rest[2..])
            .filter(|list| list.trim_start().starts_with('('))
    };
    let Some(list) = list else {
        return false;
    };
    let list = list.trim_start();
    let list = list.strip_prefix("ANY ").unwrap_or(list);
    let value = list
        .trim_start_matches(|c: char| c == '(' || c == '-' || c.is_whitespace())
        .starts_with(|c: char| c.is_ascii_digit() || c == '\'')
        || list.contains("ARRAY[");
    value
        && !list.contains(['=', '<', '>', '|', '+', '*', '/', '%', '~'])
        && !list
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|word| {
                ["and", "or", "not", "is", "collate", "select"]
                    .iter()
                    .any(|w| word.eq_ignore_ascii_case(w))
            })
}

/// The SQL expression `text` after the column `from` became `to`, which is quoted, as `SQLite`'s own rename does.
fn rename_column_text(text: &str, from: &str, to: &str) -> String {
    let to = crate::render::quote::ident(to);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for used in column_uses(text, from) {
        out.push_str(&text[last..used.start]);
        out.push_str(&to);
        last = used.end;
    }
    out.push_str(&text[last..]);
    out
}

fn rename_in(list: &mut [String], from: &str, to: &str) {
    for name in list.iter_mut().filter(|n| *n == from) {
        to.clone_into(name);
    }
}

fn ddl_like(sql: &str) -> bool {
    let upper = sql.to_ascii_uppercase();
    ["ALTER ", "CREATE ", "DROP "]
        .iter()
        .any(|verb| upper.contains(verb))
}

impl Catalog {
    fn table_mut(&mut self, name: &str) -> Option<&mut Table> {
        self.tables.get_mut(name)
    }

    /// Rails' SQLite `change_column` redefines the column from the given options alone
    /// (`sqlite3/schema_definitions.rb`: `@columns_hash[name] = nil; column(name, type, **options)`): without
    /// `null:` it is nullable, without `default:` it has none. PostgreSQL leaves both alone.
    pub fn redefined_for(op: &DdlOp, dialect: Dialect) -> DdlOp {
        match op {
            DdlOp::ChangeColumn {
                table,
                column,
                using,
                had_list,
            } if dialect == Dialect::Sqlite && (column.keep_null || column.keep_default) => {
                let mut column = column.clone();
                if column.keep_null {
                    column.null = true;
                }
                if column.keep_default {
                    column.default = None;
                }
                column.keep_null = false;
                column.keep_default = false;
                DdlOp::ChangeColumn {
                    table: table.clone(),
                    column,
                    using: using.clone(),
                    had_list: *had_list,
                }
            }
            // SQLite has no unvalidated key to tell from the others.
            DdlOp::RemoveForeignKey(fk) if dialect == Dialect::Sqlite && fk.given.validate => {
                let mut fk = fk.clone();
                fk.given.validate = false;
                DdlOp::RemoveForeignKey(fk)
            }
            DdlOp::ValidateForeignKey(fk) if dialect == Dialect::Sqlite && fk.given.validate => {
                let mut fk = fk.clone();
                fk.given.validate = false;
                DdlOp::ValidateForeignKey(fk)
            }
            DdlOp::Bulk { table, ops } => DdlOp::Bulk {
                table: table.clone(),
                ops: ops
                    .iter()
                    .map(|op| Self::redefined_for(op, dialect))
                    .collect(),
            },
            other => other.clone(),
        }
    }

    /// `apply` for the dialect the migrations run on: a SQLite `change_column` resets what it does not say.
    pub fn apply_for(&mut self, op: &DdlOp, dialect: Dialect) {
        self.apply(&Self::redefined_for(op, dialect));
    }

    /// Record one operation's effect.
    pub fn apply(&mut self, op: &DdlOp) {
        match op {
            DdlOp::CreateTable { .. }
            | DdlOp::Rebuild { .. }
            | DdlOp::DropTable { .. }
            | DdlOp::RenameTable { .. }
            | DdlOp::DropVirtualTable { .. }
            | DdlOp::DropTableCascade { .. }
            | DdlOp::CreateTableAs { .. }
            | DdlOp::Execute(_) => self.apply_table_op(op),
            DdlOp::AddColumn { .. }
            | DdlOp::RemoveColumn { .. }
            | DdlOp::RenameColumn { .. }
            | DdlOp::ChangeColumn { .. }
            | DdlOp::ChangeNull { .. }
            | DdlOp::ChangeDefault { .. } => self.apply_column_op(op),
            DdlOp::AddIndex(_)
            | DdlOp::RenameIndex { .. }
            | DdlOp::RemoveIndex(_)
            | DdlOp::RenameIndexTo { .. } => self.apply_index_op(op),
            DdlOp::AddForeignKey(_) | DdlOp::RemoveForeignKey(_) | DdlOp::ValidateForeignKey(_) => {
                self.apply_foreign_key_op(op);
            }
            DdlOp::RemoveConstraint { table, name } => {
                if let Some(op) = self.removal_of(table, name) {
                    self.apply(&op);
                }
            }
            DdlOp::ValidateConstraint { .. }
            | DdlOp::AddCheck { .. }
            | DdlOp::RemoveCheck { .. }
            | DdlOp::ValidateCheck { .. } => self.apply_check_op(op),
            DdlOp::AddUnique(_)
            | DdlOp::RemoveUnique(_)
            | DdlOp::AddExclusion(_)
            | DdlOp::RemoveExclusion(_) => self.apply_constraint_op(op),
            DdlOp::CreateEnum { .. }
            | DdlOp::DropEnum { .. }
            | DdlOp::AddEnumValue { .. }
            | DdlOp::RenameEnum { .. }
            | DdlOp::RenameEnumValue { .. }
            | DdlOp::CreateView { .. }
            | DdlOp::DropView { .. } => self.apply_type_op(op),
            DdlOp::Bulk { ops, .. } => {
                for op in ops {
                    self.apply(op);
                }
            }
            DdlOp::Backfill { .. }
            | DdlOp::SetTableComment { .. }
            | DdlOp::SetColumnComment { .. }
            // The state was renamed with the table or column that moved it.
            | DdlOp::RenameConstraint { .. }
            // Composite types are not tracked: no table rebuild depends on them.
            | DdlOp::CreateType { .. }
            | DdlOp::CreateRangeType { .. }
            | DdlOp::DropType { .. }
            | DdlOp::CreateDomain { .. }
            | DdlOp::DropDomain { .. }
            | DdlOp::CreateVirtualTable { .. }
            | DdlOp::EnableExtension { .. }
            | DdlOp::DisableExtension { .. }
            | DdlOp::CreateSchema { .. }
            | DdlOp::DropSchema { .. }
            | DdlOp::RenameSchema { .. }
            | DdlOp::Data { .. } => {}
        }
    }

    /// `apply` for the operations that create, drop or rename whole tables.
    fn apply_table_op(&mut self, op: &DdlOp) {
        match op {
            DdlOp::CreateTable { def, cond, .. }
                if cond.skip && self.tables.contains_key(&def.name) => {}
            DdlOp::CreateTable { def, indexes, .. } | DdlOp::Rebuild { def, indexes, .. } => {
                self.tables.insert(
                    def.name.clone(),
                    Table {
                        def: def.clone(),
                        indexes: indexes.clone(),
                        uniques: Vec::new(),
                        exclusions: Vec::new(),
                        tainted: false,
                        live: false,
                    },
                );
            }
            DdlOp::DropTable { name, .. }
            | DdlOp::DropVirtualTable { name }
            | DdlOp::CreateTableAs { name, .. } => {
                self.tables.remove(name);
            }
            DdlOp::RenameTable { from, to } => self.apply_rename_table(from, to),
            DdlOp::DropTableCascade { name } => {
                self.tables.remove(name);
                for table in self.tables.values_mut() {
                    table.def.foreign_keys.retain(|fk| fk.ref_table != *name);
                }
            }
            // The columns are the query's: the table is not replayed.
            DdlOp::Execute(sql) if ddl_like(sql) => {
                // These two name the index only, not its table.
                let upper = sql.to_ascii_uppercase();
                let (drops, alters) = (upper.contains("DROP INDEX"), upper.contains("ALTER INDEX"));
                for (name, table) in &mut self.tables {
                    let named = |i: &IndexDef| mentions(sql, &i.name);
                    if mentions(sql, name) || (alters && table.indexes.iter().any(named)) {
                        table.tainted = true;
                    } else if drops {
                        table.indexes.retain(|i| !named(i));
                    }
                }
            }
            _ => {}
        }
    }

    /// `apply` for `rename_table`: the table, its derived index names and the keys that point at it.
    fn apply_rename_table(&mut self, from: &str, to: &str) {
        if let Some(mut table) = self.tables.remove(from) {
            to.clone_into(&mut table.def.name);
            for index in &mut table.indexes {
                // A derived index name follows the table (Rails
                // `rename_table_indexes`).
                let derived = index.name == derived_name(index);
                to.clone_into(&mut index.table);
                if derived {
                    index.name = if self.legacy_names {
                        legacy_index_name(&index.table, &index.columns, index.expression.as_deref())
                    } else {
                        derived_name(index)
                    };
                }
            }
            // A foreign key keeps its name through a rename: Rails hashes it when it is made.
            for fk in &mut table.def.foreign_keys {
                to.clone_into(&mut fk.table);
            }
            self.tables.insert(to.to_owned(), table);
        }
        for table in self.tables.values_mut() {
            for fk in &mut table.def.foreign_keys {
                if fk.ref_table == *from {
                    to.clone_into(&mut fk.ref_table);
                }
            }
        }
    }

    /// `apply` for the operations on one column.
    fn apply_column_op(&mut self, op: &DdlOp) {
        match op {
            DdlOp::AddColumn {
                table,
                column,
                cond,
            } => {
                if let Some(t) = self.table_mut(table)
                    && !(cond.skip && t.def.column(&column.name).is_some())
                {
                    t.def.columns.push(column.clone());
                }
            }
            DdlOp::RemoveColumn { table, name, .. } => {
                if let Some(t) = self.table_mut(table) {
                    remove_column_from(t, name);
                }
            }
            DdlOp::RenameColumn { table, from, to } => self.apply_rename_column(table, from, to),
            DdlOp::ChangeColumn {
                table,
                column,
                had_list,
                ..
            } => {
                if let Some(t) = self.table_mut(table)
                    && let Some(old) = t.def.columns.iter_mut().find(|c| c.name == column.name)
                {
                    if *had_list || matches!(column.ty, ColType::EnumText(_) | ColType::EnumInt(_))
                    {
                        // The list written by hand, which the new one replaces.
                        let listed = |sql: &str| lists_values(sql, &column.name);
                        old.check = old.check.take().filter(|sql| !listed(sql));
                        let unnamed = format!("chk_{table}_");
                        t.def.checks.retain(|check| {
                            let number = check.name.strip_prefix(&unnamed);
                            !(number.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
                                && listed(&check.sql))
                        });
                    }
                    change_column_to(old, column);
                }
            }
            DdlOp::ChangeNull {
                table,
                column,
                null,
            } => {
                if let Some(c) = self
                    .table_mut(table)
                    .and_then(|t| t.def.columns.iter_mut().find(|c| c.name == *column))
                {
                    c.null = *null;
                }
            }
            DdlOp::ChangeDefault { table, column, to } => {
                if let Some(c) = self
                    .table_mut(table)
                    .and_then(|t| t.def.columns.iter_mut().find(|c| c.name == *column))
                {
                    c.default.clone_from(to);
                }
            }
            _ => {}
        }
    }

    /// `apply` for `rename_column`: every place the table names the column, and the keys that point at it.
    fn apply_rename_column(&mut self, table: &str, from: &str, to: &str) {
        if let Some(t) = self.table_mut(table) {
            rename_column_in(t, from, to);
        }
        for t in self.tables.values_mut() {
            for fk in &mut t.def.foreign_keys {
                if fk.ref_table == *table {
                    rename_in(&mut fk.ref_columns, from, to);
                }
            }
        }
    }

    /// `apply` for the operations on indexes and foreign keys.
    fn apply_index_op(&mut self, op: &DdlOp) {
        match op {
            DdlOp::AddIndex(index) => {
                if let Some(t) = self.table_mut(&index.table)
                    && !(index.if_exists && t.indexes.iter().any(|i| i.name == index.name))
                {
                    t.indexes.push(index.clone());
                }
            }
            DdlOp::RenameIndex { from, to } => {
                if let Some(t) = self.table_mut(&to.table) {
                    for index in t.indexes.iter_mut().filter(|i| i.name == *from) {
                        to.name.clone_into(&mut index.name);
                    }
                }
            }
            DdlOp::RemoveIndex(index) => {
                if let Some(t) = self.table_mut(&index.table)
                    && let Some(at) = find_index(&t.indexes, index)
                        .unwrap_or_else(|_| t.indexes.iter().position(|i| i.name == index.name))
                {
                    t.indexes.remove(at);
                }
            }
            DdlOp::RenameIndexTo { table, from, to } => {
                if let Some(t) = self.table_mut(table) {
                    for index in t.indexes.iter_mut().filter(|i| i.name == *from) {
                        to.clone_into(&mut index.name);
                    }
                }
            }
            _ => {}
        }
    }

    /// `apply` for the operations on foreign keys.
    fn apply_foreign_key_op(&mut self, op: &DdlOp) {
        match op {
            DdlOp::AddForeignKey(fk) => {
                if let Some(t) = self.table_mut(&fk.table)
                    && !(fk.if_exists && t.def.foreign_keys.iter().any(|f| same_added_key(f, fk)))
                {
                    t.def.foreign_keys.push(fk.clone());
                }
            }
            DdlOp::RemoveForeignKey(fk) => {
                if let Some(t) = self.table_mut(&fk.table)
                    && let Some(at) = find_foreign_key(&t.def.foreign_keys, fk)
                {
                    t.def.foreign_keys.remove(at);
                }
            }
            DdlOp::ValidateForeignKey(fk) => {
                if let Some(t) = self.table_mut(&fk.table)
                    && let Some(at) = find_foreign_key(&t.def.foreign_keys, fk)
                {
                    t.def.foreign_keys[at].validate = true;
                }
            }
            _ => {}
        }
    }

    /// `apply` for the operations on checks, and `validate_constraint`.
    fn apply_check_op(&mut self, op: &DdlOp) {
        match op {
            DdlOp::ValidateConstraint { table, name } => {
                if let Some(t) = self.table_mut(table) {
                    for key in t.def.foreign_keys.iter_mut().filter(|k| &k.name == name) {
                        key.validate = true;
                    }
                    for check in t.def.checks.iter_mut().filter(|c| &c.name == name) {
                        check.validate = true;
                    }
                }
            }
            DdlOp::AddCheck { table, check } => {
                if let Some(t) = self.table_mut(table) {
                    t.def.checks.push(check.clone());
                }
            }
            DdlOp::RemoveCheck { table, check } => {
                if let Some(t) = self.table_mut(table) {
                    t.def.checks.retain(|c| c.name != check.name);
                }
            }
            DdlOp::ValidateCheck { table, name } => {
                if let Some(t) = self.table_mut(table) {
                    for c in t.def.checks.iter_mut().filter(|c| &c.name == name) {
                        c.validate = true;
                    }
                }
            }
            _ => {}
        }
    }

    /// `apply` for the operations on `UNIQUE` and exclusion constraints.
    fn apply_constraint_op(&mut self, op: &DdlOp) {
        match op {
            DdlOp::AddUnique(u) => {
                if let Some(t) = self.table_mut(&u.table) {
                    let mut u = u.clone();
                    // The index becomes the constraint, under the constraint's name.
                    if let Some(at) = u
                        .using_index
                        .as_ref()
                        .and_then(|name| t.indexes.iter().position(|i| i.name == *name))
                    {
                        let index = t.indexes.remove(at);
                        u.columns = index.columns;
                        u.nulls_not_distinct = index.nulls_not_distinct;
                    }
                    t.uniques.push(u);
                }
            }
            DdlOp::RemoveUnique(u) => {
                if let Some(t) = self.table_mut(&u.table)
                    && let Some(at) = find_unique(&t.uniques, u)
                {
                    t.uniques.remove(at);
                }
            }
            DdlOp::AddExclusion(e) => {
                if let Some(t) = self.table_mut(&e.table) {
                    t.exclusions.push(e.clone());
                }
            }
            DdlOp::RemoveExclusion(e) => {
                if let Some(t) = self.table_mut(&e.table)
                    && let Some(at) = find_exclusion(&t.exclusions, e)
                {
                    t.exclusions.remove(at);
                }
            }
            _ => {}
        }
    }

    /// `apply` for the operations on enum types and views.
    fn apply_type_op(&mut self, op: &DdlOp) {
        match op {
            DdlOp::CreateEnum { name, values, .. } => {
                self.enums.insert(name.clone(), values.clone());
            }
            DdlOp::DropEnum { name, .. } => {
                self.enums.remove(name);
            }
            DdlOp::AddEnumValue {
                name,
                value,
                before,
                after,
                if_not_exists,
            } => {
                if let Some(values) = self.enums.get_mut(name)
                    && !(*if_not_exists && values.contains(value))
                {
                    let place = |label: &Option<String>| {
                        values.iter().position(|v| Some(v) == label.as_ref())
                    };
                    let at = place(before)
                        .or_else(|| place(after).map(|at| at + 1))
                        .unwrap_or(values.len());
                    values.insert(at, value.clone());
                }
            }
            DdlOp::RenameEnum { from, to } => {
                if let Some(values) = self.enums.remove(from) {
                    self.enums.insert(to.clone(), values);
                }
                for table in self.tables.values_mut() {
                    for column in &mut table.def.columns {
                        rename_enum_type(&mut column.ty, from, to);
                    }
                }
            }
            DdlOp::RenameEnumValue { name, from, to } => {
                if let Some(values) = self.enums.get_mut(name) {
                    for value in values.iter_mut().filter(|v| *v == from) {
                        to.clone_into(value);
                    }
                }
            }
            DdlOp::CreateView { name, sql } => {
                self.views.insert(name.clone(), sql.clone());
            }
            DdlOp::DropView { name } => {
                self.views.remove(name);
            }
            _ => {}
        }
    }

    /// The operation as the dialect runs it, recorded into the catalog. On SQLite an
    /// operation `ALTER TABLE` cannot do becomes a table rebuild; `long_names` leaves the table names out of the length check
    /// (`Migration[7.0]` and older).
    pub fn resolve_names(
        &mut self,
        op: &DdlOp,
        dialect: Dialect,
        long_names: bool,
    ) -> Result<Vec<DdlOp>> {
        self.legacy_names = long_names;
        if let DdlOp::Bulk { table, ops } = op {
            return self.resolve_bulk(table, ops, dialect, long_names);
        }
        validate(op, dialect, long_names)?;
        let Some(op) = self.checked(&Self::redefined_for(op, dialect))? else {
            return Ok(Vec::new());
        };
        let op = &op;
        let renamed = match op {
            DdlOp::RenameColumn { table, .. } => Some((table.clone(), self.index_names(table))),
            DdlOp::RenameTable { from, to } => Some((to.clone(), self.index_names(from))),
            _ => None,
        };
        let constraints = match op {
            DdlOp::RenameColumn { table, .. } => self.constraint_names(table),
            DdlOp::RenameTable { from, .. } => self.constraint_names(from),
            _ => Vec::new(),
        };
        let mut out = self.resolve_checked(op, dialect)?;
        if let Some((table, before)) = renamed {
            self.follow_rename(&mut out, &table, &before, constraints, dialect)?;
        }
        if long_names {
            // The index names the rename derived are held to the limit (`Migration[7.0]`).
            validate_derived_names(&out, dialect)?;
        }
        Ok(out)
    }

    /// `resolve_names` for a `change_table(bulk: true)`: each step resolved, kept together.
    fn resolve_bulk(
        &mut self,
        table: &str,
        ops: &[DdlOp],
        dialect: Dialect,
        long_names: bool,
    ) -> Result<Vec<DdlOp>> {
        let mut inner = Vec::new();
        for step in ops {
            inner.extend(self.resolve_names(step, dialect, long_names)?);
        }
        Ok(vec![DdlOp::Bulk {
            table: table.to_owned(),
            ops: inner,
        }])
    }

    /// After a table or column rename, the constraints and derived indexes whose names moved
    /// with it: renamed in place, or on SQLite a rebuild of the table.
    fn follow_rename(
        &self,
        out: &mut Vec<DdlOp>,
        table: &str,
        before: &[String],
        constraints: Vec<String>,
        dialect: Dialect,
    ) -> Result<()> {
        let moved: Vec<(String, String)> = constraints
            .into_iter()
            .zip(self.constraint_names(table))
            .filter(|(a, b)| a != b)
            .collect();
        if dialect == Dialect::Sqlite && !moved.is_empty() {
            // SQLite keeps the names in the table's own SQL: rebuild it.
            let def = self.known(table)?.def.clone();
            out.extend(self.rebuild(table, &def)?);
        } else {
            out.extend(moved.into_iter().map(|(from, to)| DdlOp::RenameConstraint {
                table: table.to_owned(),
                from,
                to,
            }));
        }
        if !out.iter().any(|o| matches!(o, DdlOp::Rebuild { .. }))
            && let Some(t) = self.tables.get(table)
        {
            for (from, to) in before.iter().zip(&t.indexes) {
                if *from != to.name {
                    out.push(DdlOp::RenameIndex {
                        from: from.clone(),
                        to: to.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    /// The names of a table's checks and foreign keys, in their order.
    fn constraint_names(&self, table: &str) -> Vec<String> {
        self.tables.get(table).map_or_else(Vec::new, |t| {
            t.def
                .checks
                .iter()
                .map(|c| c.name.clone())
                .chain(t.def.foreign_keys.iter().map(|f| f.name.clone()))
                .collect()
        })
    }

    /// The checks the migrations named themselves.
    pub(super) fn named_checks(&self, table: &str) -> Vec<String> {
        let table = self.tables.get(table).filter(|t| !t.live);
        table.map_or_else(Vec::new, |t| {
            t.def.checks.iter().map(|c| c.name.clone()).collect()
        })
    }

    pub(super) fn index_names(&self, table: &str) -> Vec<String> {
        self.tables.get(table).map_or_else(Vec::new, |t| {
            t.indexes.iter().map(|i| i.name.clone()).collect()
        })
    }

    /// What the migrations know of `table`; `None` when they did not create it or
    /// `execute()` changed it, and then nothing can be said about what it holds.
    /// An `add_foreign_key` that restores a removed one: if this catalog (the state before the
    /// removal) holds the same foreign key under a name other than the derived one, the add
    /// takes that name.
    pub(super) fn restored_foreign_key(&self, fk: &ForeignKeyDef) -> Option<DdlOp> {
        let derived = super::schema::fk_name(&fk.table, &fk.columns);
        if fk.name != derived {
            return None;
        }
        let keys = &self.replayed(&fk.table)?.def.foreign_keys;
        let held = &keys[find_foreign_key(keys, fk)?];
        if held.name == fk.name || held.columns != fk.columns {
            return None;
        }
        let mut restored = fk.clone();
        restored.name.clone_from(&held.name);
        Some(DdlOp::AddForeignKey(restored))
    }

    /// `remove_constraint`: the removal of the constraint the table has under this name.
    fn removal_of(&self, table: &str, name: &str) -> Option<DdlOp> {
        let t = self.replayed(table)?;
        if let Some(key) = t.def.foreign_keys.iter().find(|k| k.name == name) {
            let mut key = key.clone();
            key.given.name = true;
            return Some(DdlOp::RemoveForeignKey(key));
        }
        if let Some(check) = t.def.checks.iter().find(|c| c.name == name) {
            return Some(DdlOp::RemoveCheck {
                table: table.to_owned(),
                check: check.clone(),
            });
        }
        if let Some(unique) = t.uniques.iter().find(|u| u.name == name) {
            return Some(DdlOp::RemoveUnique(unique.clone()));
        }
        let exclusion = t.exclusions.iter().find(|e| e.name == name)?;
        Some(DdlOp::RemoveExclusion(exclusion.clone()))
    }

    /// The type of every column of the tables whose definition is known.
    pub(super) fn column_types(&self) -> BTreeMap<(String, String), ColType> {
        self.tables
            .iter()
            .filter(|(_, t)| !t.tainted)
            .flat_map(|(name, t)| {
                t.def
                    .columns
                    .iter()
                    .map(move |c| ((name.clone(), c.name.clone()), c.ty.clone()))
            })
            .collect()
    }

    fn replayed(&self, table: &str) -> Option<&Table> {
        self.tables.get(table).filter(|t| !t.tainted)
    }

    /// Rails' checks before a statement runs: removing an index, foreign key or check
    /// the table does not have is `Error::Configuration` (Rails `ArgumentError`), or
    /// nothing with `if_exists`; adding one that is there with `if_not_exists` is
    /// nothing. `None` is "skip the operation". A removed foreign key takes the name
    /// the table knows it by.
    fn checked(&self, op: &DdlOp) -> Result<Option<DdlOp>> {
        let decided = match op {
            DdlOp::RemoveIndex(_) | DdlOp::AddIndex(_) | DdlOp::RenameIndexTo { .. } => {
                self.checked_index(op)
            }
            DdlOp::CreateTable { .. } | DdlOp::AddColumn { .. } | DdlOp::RemoveColumn { .. } => {
                self.checked_schema(op)
            }
            DdlOp::RemoveForeignKey(_) | DdlOp::AddForeignKey(_) | DdlOp::ValidateForeignKey(_) => {
                self.checked_foreign_key(op)
            }
            DdlOp::AddCheck { .. } | DdlOp::RemoveCheck { .. } | DdlOp::ValidateCheck { .. } => {
                self.checked_check(op)
            }
            // One the catalog does not know (a primary key's) is the database's to find.
            DdlOp::RemoveConstraint { table, name } => {
                self.removal_of(table, name).map(|op| Ok(Some(op)))
            }
            DdlOp::RemoveUnique(u) => self.checked_unique(u),
            DdlOp::RemoveExclusion(e) => self.checked_exclusion(e),
            _ => None,
        };
        if let Some(decided) = decided {
            return decided;
        }
        Ok(Some(op.clone()))
    }

    /// `checked` for indexes; `None` is "the operation as given".
    fn checked_index(&self, op: &DdlOp) -> Option<Checked> {
        match op {
            DdlOp::RemoveIndex(index) => {
                let t = self.replayed(&index.table)?;
                return Some(match find_index(&t.indexes, index) {
                    Ok(Some(at)) => Ok(Some(DdlOp::RemoveIndex(index_found(
                        index,
                        &t.indexes[at].name,
                    )))),
                    Ok(None) => missing(
                        index.if_exists || index.with_column,
                        format!(
                            "No indexes found on {} with the options provided.",
                            index.table
                        ),
                    ),
                    Err(names) => Err(Error::Configuration(format!(
                        "Multiple indexes found on {} columns {}. Specify an index name from {}",
                        index.table,
                        index.columns.join(", "),
                        names.join(", ")
                    ))),
                });
            }
            DdlOp::AddIndex(index) if index.if_exists => {
                if let Some(t) = self.replayed(&index.table)
                    && t.indexes.iter().any(|i| i.name == index.name)
                {
                    return Some(Ok(None));
                }
            }
            DdlOp::RenameIndexTo { table, from, to } => {
                return self.checked_rename_index(table, from, to);
            }
            _ => {}
        }
        None
    }

    /// `checked` for tables and columns; `None` is "the operation as given".
    fn checked_schema(&self, op: &DdlOp) -> Option<Checked> {
        match op {
            DdlOp::CreateTable { def, cond, .. } if cond.skip => {
                if self.tables.contains_key(&def.name) {
                    return Some(Ok(None));
                }
            }
            DdlOp::AddColumn {
                table,
                column,
                cond,
            } if cond.skip => {
                if let Some(t) = self.replayed(table)
                    && t.def.column(&column.name).is_some()
                {
                    return Some(Ok(None));
                }
            }
            DdlOp::RemoveColumn { table, name, cond } if cond.skip => {
                if let Some(t) = self.replayed(table)
                    && t.def.column(name).is_none()
                {
                    return Some(Ok(None));
                }
            }
            _ => {}
        }
        None
    }

    /// `checked` for `rename_index`: the index must be there and the new name free.
    fn checked_rename_index(&self, table: &str, from: &str, to: &str) -> Option<Checked> {
        let t = self.replayed(table)?;
        let Some(index) = t.indexes.iter().find(|i| i.name == *from) else {
            return Some(missing(
                false,
                format!("Table '{table}' has no index named '{from}'"),
            ));
        };
        if index.mixed {
            return Some(Err(Error::Unsupported {
                feature: "renaming a SQLite index on columns and expressions",
                dialect: Dialect::Sqlite,
            }));
        }
        if t.indexes.iter().any(|i| i.name == *to) {
            return Some(missing(
                false,
                format!("Index name '{to}' on table '{table}' already exists"),
            ));
        }
        Some(Ok(Some(DdlOp::RenameIndex {
            from: from.to_owned(),
            to: IndexDef {
                name: to.to_owned(),
                ..index.clone()
            },
        })))
    }

    /// `checked` for foreign keys; `None` is "the operation as given".
    fn checked_foreign_key(&self, op: &DdlOp) -> Option<Checked> {
        match op {
            DdlOp::RemoveForeignKey(fk) => {
                let t = self.replayed(&fk.table)?;
                let keys = &t.def.foreign_keys;
                Some(match find_foreign_key(keys, fk) {
                    Some(at) => Ok(Some(DdlOp::RemoveForeignKey(ForeignKeyDef {
                        name: keys[at].name.clone(),
                        ..fk.clone()
                    }))),
                    None => missing(
                        fk.if_exists && !foreign_key_is_there(keys, fk),
                        no_foreign_key(fk),
                    ),
                })
            }
            DdlOp::AddForeignKey(fk) if fk.if_exists => {
                if let Some(t) = self.replayed(&fk.table)
                    && t.def.foreign_keys.iter().any(|f| same_added_key(f, fk))
                {
                    return Some(Ok(None));
                }
                None
            }
            DdlOp::ValidateForeignKey(fk) => self.checked_validate_foreign_key(fk),
            _ => None,
        }
    }

    /// `checked` for `validate_foreign_key`: the key, by name or by the table it points at.
    fn checked_validate_foreign_key(&self, fk: &ForeignKeyDef) -> Option<Checked> {
        let t = self.replayed(&fk.table)?;
        let keys = &t.def.foreign_keys;
        Some(match find_foreign_key(keys, fk) {
            Some(at) => Ok(Some(DdlOp::ValidateForeignKey(ForeignKeyDef {
                name: keys[at].name.clone(),
                ..fk.clone()
            }))),
            None => missing(false, no_foreign_key(fk)),
        })
    }

    /// `checked` for check constraints; `None` is "the operation as given".
    fn checked_check(&self, op: &DdlOp) -> Option<Checked> {
        match op {
            DdlOp::AddCheck { table, check } if check.if_exists => {
                if let Some(t) = self.replayed(table)
                    && t.def.checks.iter().any(|c| c.name == check.name)
                {
                    return Some(Ok(None));
                }
            }
            DdlOp::RemoveCheck { table, check } => {
                if let Some(t) = self.replayed(table)
                    && !t.def.checks.iter().any(|c| c.name == check.name)
                {
                    return Some(missing(
                        check.if_exists,
                        format!("Table '{table}' has no check constraint for {}", check.name),
                    ));
                }
            }
            DdlOp::ValidateCheck { table, name } => {
                if let Some(t) = self.replayed(table)
                    && !t.def.checks.iter().any(|c| &c.name == name)
                {
                    return Some(missing(
                        false,
                        format!("Table '{table}' has no check constraint for {name}"),
                    ));
                }
            }
            _ => {}
        }
        None
    }

    /// `checked` for `remove_unique_constraint`: the constraint the table holds, or Rails' default name.
    fn checked_unique(&self, u: &UniqueDef) -> Option<Checked> {
        if let Some(t) = self.replayed(&u.table) {
            let found = find_unique(&t.uniques, u).map(|at| &t.uniques[at]);
            let Some(found) = found else {
                return Some(missing(
                    false,
                    format!(
                        "Table '{}' has no unique constraint for {}",
                        u.table,
                        if u.name.is_empty() {
                            u.columns.join(", ")
                        } else {
                            u.name.clone()
                        }
                    ),
                ));
            };
            return Some(Ok(Some(DdlOp::RemoveUnique(found.clone()))));
        }
        if u.name.is_empty() {
            // A table the migrations did not make: Rails' default name.
            let name = super::schema::unique_constraint_name(&u.table, &u.columns);
            return Some(Ok(Some(DdlOp::RemoveUnique(UniqueDef {
                name,
                ..u.clone()
            }))));
        }
        None
    }

    /// `checked` for `remove_exclusion_constraint`: the constraint the table holds, or Rails' default name.
    fn checked_exclusion(&self, e: &ExclusionDef) -> Option<Checked> {
        if let Some(t) = self.replayed(&e.table) {
            let found = find_exclusion(&t.exclusions, e).map(|at| &t.exclusions[at]);
            let Some(found) = found else {
                return Some(missing(
                    false,
                    format!(
                        "Table '{}' has no exclusion constraint for {}",
                        e.table,
                        if e.name.is_empty() {
                            e.expression.clone()
                        } else {
                            e.name.clone()
                        }
                    ),
                ));
            };
            return Some(Ok(Some(DdlOp::RemoveExclusion(found.clone()))));
        }
        if e.name.is_empty() {
            let name = super::schema::exclusion_constraint_name(&e.table, &e.expression);
            return Some(Ok(Some(DdlOp::RemoveExclusion(ExclusionDef {
                name,
                ..e.clone()
            }))));
        }
        None
    }

    fn resolve_checked(&mut self, op: &DdlOp, dialect: Dialect) -> Result<Vec<DdlOp>> {
        if dialect != Dialect::Sqlite {
            self.apply(op);
            return Ok(vec![op.clone()]);
        }
        if let DdlOp::RemoveConstraint { table, name } = op {
            self.known(table)?;
            return Err(Error::Configuration(format!(
                "Table '{table}' has no constraint {name}"
            )));
        }
        if let Some(column) = serial_column(op) {
            return Err(Error::Unsupported {
                feature: column,
                dialect,
            });
        }
        let rebuild_table = rebuilt_table(op);
        if let DdlOp::RenameEnumValue { name, .. } = op
            && self.tables.values().any(|t| {
                t.def.columns.iter().any(
                    |c| matches!(&c.ty, ColType::EnumNative { type_name, .. } if type_name == name),
                )
            })
        {
            // SQLite keeps an enum as text with a CHECK; the stored values would stay.
            return Err(Error::Unsupported {
                feature: "rename_enum_value on a column",
                dialect,
            });
        }
        if let Some(table) = rebuild_table {
            let table = table.clone();
            return self.apply_rebuilt(op, &table);
        }
        if let DdlOp::AddEnumValue {
            name,
            value,
            before,
            after,
            if_not_exists,
        } = op
        {
            if let Some(values) = self.enums.get(name) {
                if *if_not_exists && values.contains(value) {
                    return Ok(Vec::new());
                }
                // PostgreSQL refuses it too.
                if let Some(label) = before.iter().chain(after).find(|l| !values.contains(l)) {
                    return Err(Error::Configuration(format!(
                        "add_enum_value {name}.{value}: \"{label}\" is not a value of the enum"
                    )));
                }
            }
            return self.apply_enum_value(op, name);
        }
        self.apply(op);
        let mut op = op.clone();
        match &mut op {
            DdlOp::CreateTable { def, .. } => self.fill_table(def)?,
            DdlOp::AddColumn { column, .. } => self.fill_column(column)?,
            _ => {}
        }
        Ok(vec![op])
    }

    /// `resolve_checked` for an operation SQLite runs as a rebuild of `table`.
    fn apply_rebuilt(&mut self, op: &DdlOp, table: &str) -> Result<Vec<DdlOp>> {
        let before = self.known(table)?.def.clone();
        let indexes_before = self.known(table)?.indexes.clone();
        if let DdlOp::ChangeColumn { column, .. } = op {
            self.refuse_missing(&before, &column.name)?;
        }
        if let DdlOp::ChangeNull { column, .. } | DdlOp::ChangeDefault { column, .. } = op {
            self.refuse_missing(&before, column)?;
        }
        // A column the replayed schema does not know is still a rebuild, as in Rails
        // (sqlite3_adapter `remove_column` -> `alter_table`): the copy leaves it out
        // and nothing raises (migration_test L283).
        self.apply(op);
        if let DdlOp::RemoveColumn { name, .. } = op {
            self.keep_narrowed_indexes(table, name, indexes_before);
        }
        self.rebuild(table, &before)
    }

    /// PostgreSQL refuses to change a column that is not there; a rebuild would change nothing.
    fn refuse_missing(&self, table: &TableDef, column: &str) -> Result<()> {
        // Without a database, one made by hand is not known.
        if self.offline || table.column(column).is_some() {
            return Ok(());
        }
        Err(Error::Configuration(format!(
            "Table '{}' has no column '{column}'",
            table.name
        )))
    }

    /// `resolve_checked` for `add_enum_value` on SQLite: every table with a column of the enum rebuilt.
    fn apply_enum_value(&mut self, op: &DdlOp, name: &str) -> Result<Vec<DdlOp>> {
        self.apply(op);
        let users: Vec<(String, TableDef)> = self
            .users_of_enum(name)
            .map(|(n, t)| (n.clone(), t.def.clone()))
            .collect();
        let mut out = Vec::new();
        for (table, before) in users {
            out.extend(self.rebuild(&table, &before)?);
        }
        Ok(out)
    }

    /// The tables `steps` rebuild (SQLite) or remove an index, key or constraint from that the
    /// catalog cannot describe: none created them, or `execute()` changed them. The runner reads
    /// these from the live database (`adopt`) before the migration is planned. `true` for a table
    /// that is rebuilt.
    pub(super) fn unknown_tables<'a>(
        &self,
        steps: impl Iterator<Item = &'a DdlOp>,
        dialect: Dialect,
    ) -> BTreeMap<String, bool> {
        let mut out = BTreeMap::new();
        let mut renamed = Renamed::default();
        for step in steps.filter(|step| !self.idle(step)) {
            renamed.follow(step);
            // An enum that gets a value rebuilds the tables that use it.
            if let DdlOp::AddEnumValue { name, .. } = step
                && dialect == Dialect::Sqlite
            {
                out.extend(
                    self.users_of_enum(name)
                        .map(|(table, _)| (table.clone(), true)),
                );
            }
            for (table, rebuilt) in read_tables(std::iter::once(step), dialect) {
                *out.entry(renamed.before(table)).or_default() |= rebuilt;
            }
        }
        let unsure = self.incomplete && dialect == Dialect::Sqlite;
        out.retain(|table, _| unsure || self.replayed(table).is_none());
        out
    }

    /// The tables `steps` rebuild on SQLite that the migrations describe. The database may have
    /// more: see [`supplement`](Self::supplement).
    pub(super) fn known_rebuilds<'a>(&self, steps: impl Iterator<Item = &'a DdlOp>) -> Vec<String> {
        let mut out = BTreeSet::new();
        let mut renamed = Renamed::default();
        for step in steps.filter(|step| !self.idle(step)) {
            renamed.follow(step);
            for (table, rebuilt) in read_tables(std::iter::once(step), Dialect::Sqlite) {
                if rebuilt {
                    out.insert(renamed.before(table));
                }
            }
            // An enum that gets a value rebuilds the tables that use it.
            if let DdlOp::AddEnumValue { name, .. } = step {
                out.extend(self.users_of_enum(name).map(|(table, _)| table.clone()));
            }
        }
        out.retain(|table| self.replayed(table).is_some());
        out.into_iter().collect()
    }

    /// Whether the table the database has is another than the migrations describe: a rebuild from
    /// their description would bring back a column that is gone (SQLite reads the name of a missing
    /// column as a text, and copies that), or lose a default. What the database has more is for
    /// [`supplement`](Self::supplement).
    pub(super) fn differs(&self, live: &super::live::Live) -> bool {
        let Some(table) = self.tables.get(&live.def.name) else {
            return false;
        };
        let default = |column: &ColumnDef| {
            let text = crate::render::ddl::default_text(column, Dialect::Sqlite);
            text.map(|text| bare(&text))
        };
        let column = |name: &str| {
            let mut columns = live.def.columns.iter();
            columns.find(|c| c.name.eq_ignore_ascii_case(name))
        };
        table.def.columns.iter().any(|known| {
            let Some(held) = column(&known.name) else {
                return true;
            };
            let key = known.primary_key || table.def.primary_key.contains(&known.name);
            !key && (known.null != held.null || default(known) != default(held))
        })
    }

    /// Add what the database has on a table and the migrations do not name (a column, index or
    /// key made by hand, or forgotten when an app was ported): a rebuild would leave it out, with its
    /// data. Rails copies the table the database has.
    pub(super) fn supplement(&mut self, live: super::live::Live) -> Result<()> {
        let Some(table) = self.tables.get_mut(&live.def.name) else {
            return Ok(());
        };
        let mut described = table.def.clone();
        for column in &mut described.columns {
            // Its check lists the values, which the table is kept without.
            fill_type(&mut column.ty, &self.enums)?;
        }
        let mut known = sqlite_checks_of(described);
        let same = |a: &[String], b: &[String]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.eq_ignore_ascii_case(b))
        };
        for column in live.def.columns {
            if !table
                .def
                .columns
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case(&column.name))
            {
                table.def.columns.push(column);
            }
        }
        for key in live.def.foreign_keys {
            if !table.def.foreign_keys.iter().any(|k| {
                same(&k.columns, &key.columns) && k.ref_table.eq_ignore_ascii_case(&key.ref_table)
            }) {
                table.def.foreign_keys.push(key);
            }
        }
        for check in live.def.checks {
            let sql = bare(&check.sql);
            if let Some(at) = known.iter().position(|known| *known == sql) {
                known.remove(at);
            } else {
                table.def.checks.push(check);
            }
        }
        for index in live.indexes {
            if !table.indexes.iter().any(|i| {
                i.name.eq_ignore_ascii_case(&index.name)
                    // The same index under another name, as an older app made it.
                    || (!live.index_names.contains(&i.name)
                        && same(&i.columns, &index.columns)
                        && i.unique == index.unique
                        && i.collate == index.collate
                        && i.expression.is_none()
                        && index.expression.is_none()
                        && i.where_.as_deref().map(bare) == index.where_.as_deref().map(bare))
            }) {
                table.indexes.push(index);
            }
        }
        Ok(())
    }

    /// The tables with a column of the enum `name`.
    fn users_of_enum<'a>(&'a self, name: &'a str) -> impl Iterator<Item = (&'a String, &'a Table)> {
        self.tables.iter().filter(move |(_, t)| {
            t.def.columns.iter().any(
                |c| matches!(&c.ty, ColType::EnumNative { type_name, .. } if type_name == name),
            )
        })
    }

    /// Leave the views and triggers around a rebuild to the runner.
    pub(super) const fn read_dependents_live(&mut self) {
        self.live_dependents = true;
    }

    /// Record a table read from the live database as what the catalog knows of it. SQLite has an enum as text with
    /// a CHECK: a column the migrations made as one stays one, with the check that is its own.
    pub(super) fn adopt(&mut self, mut live: super::live::Live) {
        let made = self.tables.get(&live.def.name);
        for column in &mut live.def.columns {
            let Some(old) = made.and_then(|made| made.def.column(&column.name)) else {
                continue;
            };
            let mut described = old.clone();
            if !is_enum(&old.ty) || fill_type(&mut described.ty, &self.enums).is_err() {
                continue;
            }
            let own = sqlite_checks_of(TableDef {
                name: live.def.name.clone(),
                columns: vec![described],
                ..TableDef::default()
            });
            let checks = &mut live.def.checks;
            if let Some(at) = checks.iter().position(|c| own.contains(&bare(&c.sql))) {
                checks.remove(at);
                column.ty = old.ty.clone();
            }
        }
        // A check written on a column goes back there. A column takes one.
        for (name, on) in &live.column_checks {
            let column = live.def.columns.iter_mut().find(|c| c.name == *on);
            if let Some(column) = column.filter(|c| c.check.is_none())
                && let Some(at) = live.def.checks.iter().position(|c| c.name == *name)
            {
                column.check = Some(live.def.checks.remove(at).sql);
            }
        }
        self.tables.insert(
            live.def.name.clone(),
            Table {
                def: live.def,
                indexes: live.indexes,
                uniques: live.uniques,
                exclusions: live.exclusions,
                tainted: false,
                live: true,
            },
        );
    }

    fn known(&self, table: &str) -> Result<&Table> {
        match self.tables.get(table) {
            Some(t) if t.tainted => Err(Error::Unsupported {
                feature: EXECUTE_CHANGED,
                dialect: Dialect::Sqlite,
            }),
            Some(t) => Ok(t),
            // What the database would say, had the statement reached it (Rails:
            // `StatementInvalid`, "Could not find table").
            None => Err(Error::Database(DatabaseError {
                code: None,
                message: format!(
                    "Could not find table '{table}': SQLite has to rebuild it for this change, \
                     and no migration created it"
                ),
                dialect: Dialect::Sqlite,
                statement: None,
                connection_pool: None,
                binds: None,
            })),
        }
    }

    /// SQLite `remove_column` rebuilds the table, and Rails' `copy_table_indexes`
    /// (`sqlite3_adapter.rb:683-705`) keeps an index on the columns that are left, under its
    /// old name, with its `unique`, `where` and order. Only an index left with no column goes
    /// (`apply` drops every index that names the column, which is what PostgreSQL does).
    fn keep_narrowed_indexes(&mut self, table: &str, removed: &str, before: Vec<IndexDef>) {
        let Some(t) = self.table_mut(table) else {
            return;
        };
        for mut index in before {
            let reads_it = index
                .where_
                .as_deref()
                .is_some_and(|w| reads_column(w, removed));
            if index.expression.is_some() || reads_it || !index.columns.iter().any(|c| c == removed)
            {
                continue;
            }
            index.columns.retain(|c| c != removed);
            if index.columns.is_empty() {
                continue;
            }
            index.include.retain(|c| c != removed);
            index.desc.retain(|c| c != removed);
            index.collate.retain(|(c, _)| c != removed);
            index.opclass.retain(|(c, _)| c != removed);
            index.lengths.retain(|(c, _)| c != removed);
            t.indexes.push(index);
        }
    }

    fn rebuild(&self, table: &str, before: &TableDef) -> Result<Vec<DdlOp>> {
        let after = self.known(table)?;
        let mut def = after.def.clone();
        self.fill_table(&mut def)?;
        let copy = def
            .columns
            .iter()
            .filter(|c| c.generated.is_none())
            .filter(|c| {
                before
                    .column(&c.name)
                    .is_some_and(|old| old.generated.is_none())
            })
            .map(|c| c.name.clone())
            .collect();
        // Views that read the table are dropped around the rebuild and recreated.
        let views: Vec<(&String, &String)> = self
            .views
            .iter()
            .filter(|(_, sql)| !self.live_dependents && mentions(sql, table))
            .collect();
        let mut out: Vec<DdlOp> = views
            .iter()
            .map(|(name, _)| DdlOp::DropView {
                name: (*name).clone(),
            })
            .collect();
        out.push(DdlOp::Rebuild {
            def,
            indexes: after.indexes.clone(),
            copy,
        });
        out.extend(views.iter().map(|(name, sql)| DdlOp::CreateView {
            name: (*name).clone(),
            sql: (*sql).clone(),
        }));
        Ok(out)
    }

    fn fill_table(&self, def: &mut TableDef) -> Result<()> {
        for column in &mut def.columns {
            self.fill_column(column)?;
        }
        Ok(())
    }

    /// SQLite has no enum types: an `enum_native` column checks the values the
    /// migrations gave the type.
    fn fill_column(&self, column: &mut ColumnDef) -> Result<()> {
        fill_type(&mut column.ty, &self.enums)
    }
}

/// A column of enum type `from` is of type `to` (`rename_enum`).
fn rename_enum_type(ty: &mut ColType, from: &str, to: &str) {
    match ty {
        ColType::EnumNative { type_name, .. } if type_name == from => to.clone_into(type_name),
        ColType::Array(inner) => rename_enum_type(inner, from, to),
        _ => {}
    }
}

const fn is_enum(ty: &ColType) -> bool {
    matches!(
        ty,
        ColType::EnumText(_) | ColType::EnumInt(_) | ColType::EnumNative { .. }
    )
}

/// The checks `def` has on SQLite, those of its enum columns too, each as [`bare`] text.
fn sqlite_checks_of(def: TableDef) -> Vec<String> {
    let name = def.name.clone();
    let created = crate::render::ddl::render(
        &DdlOp::CreateTable {
            def,
            indexes: Vec::new(),
            cond: crate::ast::ddl::Presence::default(),
        },
        Dialect::Sqlite,
    )
    .unwrap_or_default()
    .concat();
    super::reflect::sqlite_checks(&created, &name)
        .iter()
        .map(|check| bare(&check.expression))
        .collect()
}

/// An expression without what a database may add to it or leave out.
fn bare(sql: &str) -> String {
    sql.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '`' | '[' | ']' | '(' | ')'))
        .collect::<String>()
        .to_lowercase()
}

fn fill_type(ty: &mut ColType, enums: &BTreeMap<String, Vec<String>>) -> Result<()> {
    match ty {
        ColType::EnumNative { type_name, values } => match enums.get(type_name.as_str()) {
            Some(known) => {
                values.clone_from(known);
                Ok(())
            }
            None => Err(Error::Configuration(format!(
                "enum type `{type_name}` is not created by a migration"
            ))),
        },
        ColType::Array(inner) => fill_type(inner, enums),
        _ => Ok(()),
    }
}
/// What `checked` decided: skip the operation (`Ok(None)`), run it as returned, or fail.
type Checked = Result<Option<DdlOp>>;

/// A missing index, key or constraint: nothing with `if_exists`, else Rails' `ArgumentError`.
fn missing(skip: bool, message: String) -> Checked {
    if skip {
        Ok(None)
    } else {
        Err(Error::Configuration(message))
    }
}

/// The steps' names held to the dialect's identifier limit, table names included.
/// The names and options of `op`, whether or not it has something to do.
pub(super) fn validate(op: &DdlOp, dialect: Dialect, long_names: bool) -> Result<()> {
    let mut errors = Vec::new();
    let limit = identifier_limit(dialect);
    let tables = if long_names { usize::MAX } else { limit };
    super::schema::validate_with(op, limit, tables, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(Error::Configuration(errors.join("; ")))
    }
}

fn validate_derived_names(out: &[DdlOp], dialect: Dialect) -> Result<()> {
    let mut errors = Vec::new();
    for step in out {
        super::schema::validate_with(step, identifier_limit(dialect), usize::MAX, &mut errors);
    }
    if !errors.is_empty() {
        return Err(Error::Configuration(errors.join("; ")));
    }
    Ok(())
}

/// `change_column` on one column: the new definition, keeping the old `null` and default when told to. A unique
/// constraint and a check stay, as they do on PostgreSQL.
fn change_column_to(old: &mut ColumnDef, column: &ColumnDef) {
    let (kept, kept_default) = (old.null, old.default.clone());
    let (unique, check) = (old.unique, old.check.take());
    *old = column.clone();
    if column.keep_null {
        old.null = kept;
    }
    if column.keep_default {
        old.default = kept_default;
    }
    old.unique |= unique;
    if old.check.is_none() {
        old.check = check;
    }
}

/// `remove_column` in one table: the column and everything that names it.
fn remove_column_from(t: &mut Table, name: &str) {
    t.def.columns.retain(|c| c.name != *name);
    t.def.primary_key.retain(|c| c != name);
    t.def
        .foreign_keys
        .retain(|fk| !fk.columns.iter().any(|c| c == name));
    t.def.checks.retain(|check| !reads_column(&check.sql, name));
    t.indexes.retain(|index| {
        !index.columns.iter().any(|c| c == name)
            && !index
                .expression
                .as_deref()
                .is_some_and(|e| reads_column(e, name))
            && !index
                .where_
                .as_deref()
                .is_some_and(|w| reads_column(w, name))
    });
}

/// `rename_column` in one table: its columns, keys, constraints and indexes.
fn rename_column_in(t: &mut Table, from: &str, to: &str) {
    for column in &mut t.def.columns {
        if column.name == *from {
            to.clone_into(&mut column.name);
        }
        if let Some(check) = &mut column.check {
            *check = rename_column_text(check, from, to);
        }
        if let Some(generated) = &mut column.generated {
            *generated = rename_column_text(generated, from, to);
        }
    }
    rename_in(&mut t.def.primary_key, from, to);
    for fk in &mut t.def.foreign_keys {
        rename_in(&mut fk.columns, from, to);
    }
    for unique in &mut t.uniques {
        rename_in(&mut unique.columns, from, to);
    }
    for exclusion in &mut t.exclusions {
        exclusion.expression = rename_column_text(&exclusion.expression, from, to);
    }
    for check in &mut t.def.checks {
        check.sql = rename_column_text(&check.sql, from, to);
    }
    for index in &mut t.indexes {
        rename_column_in_index(index, from, to);
    }
}

/// `rename_column` in one index; a derived index name follows the column (Rails
/// `rename_column_indexes`).
fn rename_column_in_index(index: &mut IndexDef, from: &str, to: &str) {
    let derived = index.columns.iter().any(|c| c == from) && index.name == derived_name(index);
    rename_in(&mut index.columns, from, to);
    if derived {
        index.name = derived_name(index);
    }
    rename_in(&mut index.desc, from, to);
    let lengths = index.lengths.iter_mut().map(|(c, _)| c);
    for column in lengths.chain(index.collate.iter_mut().map(|(c, _)| c)) {
        if column == from {
            to.clone_into(column);
        }
    }
    if let Some(e) = &mut index.expression {
        *e = rename_column_text(e, from, to);
    }
    if let Some(w) = &mut index.where_ {
        *w = rename_column_text(w, from, to);
    }
}

/// What SQLite's `ALTER TABLE ADD COLUMN` accepts.
const fn sqlite_can_add(column: &ColumnDef) -> bool {
    use crate::ast::ddl::DefaultDef;
    let constant_default = !matches!(column.default, Some(DefaultDef::Sql(_)));
    let nullable_or_default = column.null || column.default.is_some();
    !column.unique
        && !column.primary_key
        && !column.identity
        && column.generated.is_none()
        && constant_default
        && nullable_or_default
}

#[cfg(test)]
mod tests {
    use super::{index_name, mentions, rename_column_text, sha256};

    #[test]
    fn sha256_known_answer() {
        let digest = sha256(b"abc");
        assert_eq!(digest[0], 0xba78_16bf);
        assert_eq!(digest[7], 0xf200_15ad);
        // Two blocks.
        let long = sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        assert_eq!(long[0], 0x248d_6a61);
    }

    #[test]
    fn index_names_follow_rails() {
        let cols = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            index_name("posts", &cols(&["a", "b"]), None),
            "index_posts_on_a_and_b"
        );
        assert_eq!(
            index_name("users", &[], Some("lower(email)")),
            "index_users_on_lower_email"
        );
        let long = index_name("posts", &cols(&[&"c".repeat(40), &"d".repeat(40)]), None);
        assert_eq!(long.len(), 62);
        assert!(long.starts_with("idx_on_cccc"));
    }

    #[test]
    fn words() {
        assert!(mentions("SELECT * FROM posts", "posts"));
        assert!(!mentions("SELECT * FROM posts_old", "posts"));
    }

    #[test]
    fn a_check_that_lists_values() {
        for (text, lists) in [
            ("status IN ('draft', 'it''s and')", true),
            ("\"status\" in ('draft')", true),
            ("[STATUS] IN(1, -2)", true),
            ("status = 'draft'", true),
            (
                "((status)::text = ANY ((ARRAY['a'::character varying, 'b'::character varying])::text[]))",
                true,
            ),
            ("(status = ANY (ARRAY[0, 1]))", true),
            ("((status)::text = 'a'::text)", true),
            ("status IN ('a') OR status = 'b'", false),
            ("status NOT IN ('a')", false),
            ("status <> 'a'", false),
            ("status IN (SELECT 1)", false),
            ("length(status) IN (1, 2)", false),
            ("((status)::text = lower((status)::text))", false),
            ("status_of IN ('a')", false),
            ("other IN ('a')", false),
        ] {
            assert_eq!(super::lists_values(text, "status"), lists, "{text}");
        }
    }

    #[test]
    fn a_renamed_column_in_an_expression() {
        for (text, renamed) in [
            ("a + ab + A", r#""b" + ab + "b""#),
            (
                "x = 'a' OR \"a\" = 'it''s a'",
                r#"x = 'a' OR "b" = 'it''s a'"#,
            ),
            ("a(a) > 1 AND a IN (1)", r#"a("b") > 1 AND "b" IN (1)"#),
            (
                "CAST(a AS a) = a::a COLLATE a",
                r#"CAST("b" AS a) = "b"::a COLLATE a"#,
            ),
            ("t.a > 'é' AND éa > 1", r#"t."b" > 'é' AND éa > 1"#),
            ("a = 'open", r#""b" = 'open"#),
        ] {
            assert_eq!(rename_column_text(text, "a", "b"), renamed);
        }
        assert_eq!(
            rename_column_text(r#""q""x" > 1"#, r#"q"x"#, "b"),
            r#""b" > 1"#
        );
    }
}
