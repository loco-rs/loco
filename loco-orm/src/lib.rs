//! loco-orm: typed models, queries and relations over SQLite and PostgreSQL.
//!
//! Layering: `render` is the only module that writes SQL text, `driver`
//! the only one that names `sqlx`. Everything else speaks Loco's own `ast`.

#![forbid(unsafe_code)]
// Style lints the kernel opts out of: every fallible call returns `loco_orm::Error`
// (documented once, on the type), builders are consumed by their terminals, and the
// `impl Future + Send` signatures are spelled out so the `Send` bound is visible.
#![allow(
    clippy::missing_errors_doc,
    clippy::return_self_not_must_use,
    clippy::manual_async_fn,
    clippy::option_if_let_else,
    clippy::too_long_first_doc_paragraph,
    clippy::type_complexity
)]
// A generic function is compiled in the application, next to those of its other models, and an
// edited model has the whole unit compiled again. `#[inline(always)]` on what only passes a model
// on puts it into the unit of its caller, which is the model's own.
#![allow(clippy::inline_always)]
// Copies and locks nobody needs: named here so that every run of clippy finds them.
#![cfg_attr(
    not(test),
    warn(
        clippy::assigning_clones,
        clippy::await_holding_lock,
        clippy::format_collect,
        clippy::format_push_string,
        clippy::implicit_clone,
        clippy::inefficient_to_string,
        clippy::large_futures,
        clippy::large_types_passed_by_value,
        clippy::mutex_atomic,
        clippy::needless_collect,
        clippy::needless_pass_by_value,
        clippy::rc_mutex,
        clippy::redundant_clone
    )
)]

#[cfg(not(any(feature = "sqlite", feature = "postgres")))]
compile_error!("loco-orm needs at least one of the features `sqlite` and `postgres`");

// The model macros name the crate `::loco_orm`; the guide module below uses them in-crate.
extern crate self as loco_orm;

mod ast;
#[doc(hidden)]
pub mod col;
mod compiled_once;
pub use ast::{AssociationUse, MethodKind, UseContext};
mod driver;
/// For the job queue of `loco-rs`, which has connections of its own.
#[cfg(feature = "postgres")]
#[doc(hidden)]
pub mod __pooler {
    pub use crate::driver::pooler::{route, Route, DIRECT};
    pub use crate::driver::refuse_misplaced_login;
}
mod hidden;
mod json_document;
mod names;
mod once_map;
mod render;

pub mod coded;
#[cfg(feature = "console")]
pub mod console;
/// What the macros generate for the console goes through this, so that it is there exactly when
/// [`console`] is.
#[cfg(feature = "console")]
#[doc(hidden)]
#[macro_export]
macro_rules! __console_items {
    ($($item:tt)*) => { $($item)* };
}
/// See the other arm.
#[cfg(not(feature = "console"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __console_items {
    ($($item:tt)*) => {};
}
pub mod constraints;
#[cfg(feature = "encryption")]
pub mod crypto;
pub mod database_url;
#[cfg(feature = "encryption")]
pub mod encryption;
#[cfg(feature = "encryption")]
pub mod encryption_case;
/// What the rest of the crate calls into `encryption` and `encryption_context`, as no-ops when the
/// `encryption` feature is off: no column can be encrypted then, so there is nothing to declare and
/// nothing to protect.
#[cfg(not(feature = "encryption"))]
mod encryption {
    pub(crate) const NO_KEYS: &str = "no encryption keys are set";
    /// Rails `ActiveRecord::Encryption` declares a model's encrypted attributes on first use; with none possible,
    /// there is nothing to declare.
    pub(crate) fn declare_encrypted_attributes<M: crate::model::Model>() {}
    #[inline(always)]
    pub(crate) fn declare_columns(_: &str, _: &[crate::model::ColumnInfo]) {}
}

/// See `encryption` above: writes are never refused for an encrypted column when none can exist, and
/// a task has no context to take along.
#[cfg(not(feature = "encryption"))]
mod encryption_context {
    /// No mode and no key provider to choose.
    pub(crate) struct EncryptionContext;

    /// Rails `ActiveRecord::Encryption.context`.
    pub(crate) const fn current() -> EncryptionContext {
        EncryptionContext
    }

    /// Rails `ActiveRecord::Encryption.with_encryption_context`.
    pub(crate) fn with_encryption_context<F>(_: EncryptionContext, future: F) -> F {
        future
    }

    /// Rails `ActiveRecord::Encryption.context.check_writable`: always writable here.
    pub(crate) fn ensure_writable() -> Result<(), std::convert::Infallible> {
        Ok(())
    }
}

#[cfg(feature = "encryption")]
pub mod encryption_context;
pub mod error;
pub mod exec;
pub mod expr;
mod facts;
pub mod filter;
#[cfg(feature = "fixtures")]
pub mod fixtures;
pub mod insert_select;
pub mod inspect;
pub mod integration;
pub mod integrity;
#[cfg(feature = "encryption")]
pub mod key_provider;
pub mod load;
pub mod migrate;
pub mod model;
pub mod model_callbacks;
#[cfg(feature = "msgpack")]
pub mod msgpack;
pub mod password;
mod pg_func;
mod pg_value;
/// PostgreSQL value types and their operators.
pub mod pg {
    pub use crate::coded::{CodedHstore, HstoreCodec};
    pub use crate::pg_func::*;
    pub use crate::pg_value::*;
}
pub use types::cast;
#[doc(hidden)]
pub mod array_text;
pub mod attributes;
#[doc(hidden)]
pub mod connection_pool;
#[doc(hidden)]
pub mod multiparameter;
#[doc(hidden)]
pub mod pool_settings;
pub mod present;
pub mod query;
pub mod query_assertions;
pub mod query_logs;
pub mod rails_time;
pub mod raw;
pub mod statement_cache;
pub mod structure;
pub mod zone;

/// The guide's bookstore models, for its doctests. Hidden, not public API.
///
/// Absent from trybuild's probe builds (`--cfg trybuild`): these models implement the column
/// traits, so under `--all-features` rustc's "other types implement `X`" help list would name
/// them and the recorded `.stderr` files would differ between feature sets.
#[cfg(all(feature = "guide", not(trybuild)))]
#[doc(hidden)]
#[path = "scope/bookstore.rs"]
pub mod guide_bookstore;
#[cfg(all(feature = "guide", not(trybuild)))]
#[doc(hidden)]
pub mod guide {
    pub use crate::guide_bookstore as bookstore;
}

#[doc(hidden)]
pub mod scope;
pub mod serializable;
pub mod serialized;
pub use integration::{
    parameterize, truncate_words, CacheFormat, CacheKey, CacheStamp, KeyedRows, ParamText, ToParam,
};
pub use model::{access, naming};
pub use model::{bind_is_blank, secure_token, ByKey, SecureToken};
pub use password::{password, Passwords, ResetToken, ResetsPassword, SecurePassword};
pub mod error_reporter;
pub mod locale;
pub mod messages;
pub mod types;
mod unprepared;
pub mod upsert;
pub mod validate;

/// `ensuring_owner_was: :destroyed?` for `dependent = destroy_async`: a record read from the
/// database is never destroyed, so the job fails with [`Error::OwnerNotDestroyed`] while the owner exists.
#[must_use]
pub const fn destroyed<M>(_owner: &M) -> bool {
    false
}
/// Server warnings (`Db::warnings`).
#[doc(hidden)]
pub mod warnings {
    pub use crate::driver::warnings::{forget_unknown_oids, WarningAction, WarningPolicy};
    pub use crate::error::Warning;
}
pub mod write;

pub use loco_orm_macros::{
    console, cte, db_enum, migrations, model, projection, scope, scopes, sti_enum, terminals, Row,
};

pub use ast::ddl::{CreateDatabase, LocaleProvider};
#[cfg(feature = "yaml")]
pub use coded::Yaml;
pub use coded::{Codec, Coded, CodedHstore, HstoreCodec, JsonEscaped, JsonText};
pub use driver::{JournalMode, Synchronous};
#[cfg(feature = "encryption")]
pub use encryption::{
    Encrypted, EncryptedBytes, EncryptedDocument, EncryptedJson, EncryptionConfig, EncryptionError,
    Encryptor, Previous, Scheme, TextCodec,
};
#[cfg(feature = "encryption")]
pub use encryption_case::IgnoreCase;
pub use error::{Error, Result};
pub use exec::{
    after_all_commit, is_read_statement, set_strict_strings_by_default, CacheHit, CacheStats,
    Cached, CallbackPhase, Clock, ConnectOptions, Connection, Current, Db, DefaultTimezone,
    DeprecatedAssociations, DeprecationMode, Dialect, Executor, Expiry, ExplainRegistry,
    FixedClock, InTransaction, InstantiationEvent, MessageVerifier, MessageVerifiers, NoTouch,
    Operation, PreventWrites, Primary, Purpose, QueryCacheSetting, QueuesCommit, Replica, Role,
    RoleDb, Run, Savepoint, SessionValue, Signing, StatementEvent, StrictLoadingAction,
    StrictLoadingEvent, Suppressed, SystemClock, Transact, Transaction, TransactionEvent,
    TransactionHandle, TransactionKind, TransactionOutcome, TransactionState,
};
pub use exec::{
    default_transaction_isolation_level, disable_prepared_statements, now,
    set_disable_prepared_statements, transaction, transaction_with,
    with_transaction_isolation_level, AsDbError, CreateOptions, Isolation, RawConnection, Retry,
    TxOptions,
};
pub use exec::{exec_explain, exec_explain_with, inspect_binds, ExplainBind, ExplainOptions};
pub use exec::{AsyncDestroyer, DestroyJob};
pub use exec::{
    Base, ConnectEvent, DatabaseSelector, On, Registry, Resolver, RoleConfig, Routed, Scope,
    SelectorContext, Session, SessionStore, ShardKey, ShardSelector,
};
pub use exec::{Canceller, Protection};
pub use expr::{
    sanitize_like, Alias, Array, ArrayFuncs, Bits, Bound, Compare, Cond, Expr, Frame, JsonDoc,
    LikePattern, RawKey, RowCompare, Sort, Text, Window,
};
pub use filter::{AttrFilter, DefaultFilters};
pub use insert_select::{InsertColumns, InsertSelect};
pub use inspect::{Inspect, InspectList};
pub use load::{
    before_add_count, foreign_key_columns, foreign_key_of, foreign_type_of, habtm_join_table,
    has_inverse, inverse_of, klass_of, CountAlias, Counted, Deleted, Extending, Group, Include,
    JoinSet, LoadedRow, Nested, OverRows, Participant, Preloader, RelColumn, Relation,
    RelationInfo, RelationOps, Row, ThroughScope, With,
};
pub use migrate::reflect;
pub use migrate::reflect::Reflect;
pub use model::{
    Callbacks, Column, DelegatedInfo, Draft, EncryptedColumn, Keyed, Model, Op, Ordered, Record,
    Required, SoftDelete, StiWithin, Writable,
};
pub use present::{Attribute, Attributes};
pub use query::{
    aggregate_of, explain_collected, explain_collected_with, AggregateInfo, Composed, ComposedNil,
    ComposedWrite, Convert, ConvertNil, Part, Writes,
};
pub use query::{
    correlate_alias, exists, loaded_batches, loaded_batches_by, not_exists, select, Batch,
    BatchOrder, Clause, Correlated, Cursor, Extension, ExtensionSet, Grouped, InQuery, Loaded,
    Loading, Lockable, Locked, OrNew, Page, Partial, PrimaryKey, Query, ReadAs, ReadAsAttribute,
    Readonly, ReadonlyQuery, RowStream, ScopeForCreate, Scoped, Select, TableAlias, Unscope,
};
pub use query::{KeyTerm, KeyTerms, Keyset, KeysetPage, KeysetQuery, Term as KeysetTerm};
pub use serializable::{to_json_list, Serializable, Spec};
pub use serialized::{AsText, Serialized, SerializedBlob, Stored};
pub use types::{
    CompositeKey, Date, Decimal, Id, Json, LenientJson, NaiveDateTime, Time, Timestamp, Uuid, Value,
};
pub use upsert::{excluded, Bulk, Single, Upsert, UpsertOn};
pub use write::callbacks::{Chain, Finish, Pending, Point, SavedChanges, Yield};
pub use write::dirty::{AttributeChange, ColumnRef, Key, Saved};
pub use write::{
    index_nested_attribute_errors, set_index_nested_attribute_errors, AssembledInput, Attached,
    Build, CastInput, ChangeRow, Collection, ComposedParts, CounterCache, Counters, Dependent,
    Destroy, Destroyed, Entry, Graph, InnerError, InsertMany, JoinHooks, ManyRows, Member,
    NestedError, NestedMany, NewRecord, NewRow, NewValues, OneRow, Owner, Shared, Sibling, Stamps,
};

/// The names application code uses without thinking about them: the model macros, the
/// handle and error types, the expression and query types, and (unnamed, as `_`) the
/// traits whose methods the builders are made of. SQL functions are in [`sql`]
/// (`use loco_orm::sql::*`); everything else is at the crate root (`loco_orm::Savepoint`).
pub mod prelude {
    #[cfg(feature = "yaml")]
    pub use crate::coded::Yaml;
    pub use crate::coded::{Codec, Coded};
    #[cfg(feature = "encryption")]
    pub use crate::encryption::EncryptedRecord;
    pub use crate::error::{Error, Result};
    pub use crate::exec::{
        now, transaction, transaction_with, Current, Db, Executor, InTransaction, Isolation,
        Primary, Transact, Transaction, TransactionHandle, TransactionState, TxOptions,
    };
    pub use crate::expr::{Cond, Expr};
    pub use crate::filter::AttrFilter;
    pub use crate::inspect::Inspect;
    pub use crate::load::Nested;
    pub use crate::load::Preloader;
    pub use crate::model::{Callbacks, Draft, Op};
    pub use crate::query::{Extension, Keyset, KeysetPage, OrNew, Page, Query, Writes};
    pub use crate::raw;
    pub use crate::serialized::{AsText, Serialized, SerializedBlob, Stored};
    pub use crate::types::{
        CompositeKey, Date, Decimal, Id, Json, LenientJson, NaiveDateTime, Time, Timestamp, Uuid,
    };
    pub use crate::types::{DbBoolEnum, DbEnum, DbFloatEnum, DbIntEnum, EnumLabels};
    pub use crate::validate::{EachValidator, ModelValidator, Validator};
    pub use crate::write::callbacks::Chain;
    pub use crate::write::Dependent;
    pub use crate::write::{Graph, NestedMany};
    pub use crate::{alias, cte, db_enum, model, projection, scope, scopes, sti_enum, Row};
    // The attribute only: `crate::console` would bring the module along, hiding a crate of that
    // name.
    pub use loco_orm_macros::console;

    // Method carriers, imported unnamed.
    pub use crate::exec::Transact as _;
    pub use crate::expr::{
        Alias as _, Array as _, ArrayFuncs as _, Bits as _, Compare as _, JsonDoc as _,
        RawKey as _, RowCompare as _, Text as _,
    };
    #[cfg(feature = "fixtures")]
    pub use crate::fixtures::Fixture as _;
    pub use crate::integration::{CacheKey as _, ToParam as _};
    pub use crate::load::RelationOps as _;
    pub use crate::migrate::reflect::Reflect as _;
    pub use crate::model::access::Access as _;
    pub use crate::model::hints::{QueryMethods as _, RailsMethods as _};
    pub use crate::model::naming::{Conversion as _, ModelName};
    pub use crate::model::{
        ExecutorGuards as _, GeneratesTokens as _, Keyed as _, Model as _, Ordered as _,
        Record as _, Required as _, SignedId as _, SoftDelete as _, Writable as _,
    };
    pub use crate::password::{password, SecurePassword as _};
    pub use crate::pg::{
        AreaOps as _, BitOps as _, BoxOps as _, CenterOps as _, CircleOps as _, GeometricOps as _,
        HstoreEdit as _, HstoreOps as _, LengthOps as _, LineRelations as _, MacOps as _,
        MoneyOps as _, MultirangeOps as _, NetFuncs as _, NetOps as _, PathOps as _, RangeOps as _,
        RangePointOps as _, ShapeRelations as _, TsQueryOps as _, TsvectorMore as _,
        TsvectorOps as _, VertexOps as _, XmlOps as _, XmlText as _,
    };
    pub use crate::present::Attributes as _;
    pub use crate::query::ReadAsAttribute as _;
    pub use crate::query::{Composed as _, InQuery as _, TableAlias as _};
    pub use crate::validate::Holding as _;
    pub use crate::write::CounterCache as _;
    pub use crate::write::PartialRow as _;
    pub use crate::write::{ChangeSet as _, ChangeSetMany as _, ChangeSetOne as _};
}

/// SQL functions for select lists and subqueries: `use loco_orm::sql::*`.
pub mod sql {
    pub use crate::ast::{DatePart, RoundMode, TruncUnit};
    pub use crate::expr::{
        abs, add_days, aliased, as_db, avg, avg_decimal, avg_distinct, avg_interval, case, case_of,
        cast, coalesce, coalesce_joined, coalesce_of, collate, concat, count, count_distinct,
        count_of, cube, date, date_trunc, days_between, dense_rank, extract, function, greatest,
        grouping_sets, infix, joined, json_text, lag, lead, least, length, lower, ltrim, max,
        max_distinct, min, min_distinct, null, prefix, rank, raw_expr, rollup, round, row_number,
        rtrim, seconds_between, sum, sum_distinct, together, trim, typed_as, unqualified_column,
        upper, val, Bound, Frame, GroupingElement, Window,
    };
    pub use crate::query::compose::{Cte, TableName};
    pub use crate::query::{exists, not_exists, select};
    pub use crate::upsert::excluded;
}

/// Support for the code `#[model]` and `#[db_enum]` generate. Not a public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::ast::{AssociationUse, UseContext};
    pub use crate::col::{Col, ColOrdered, ColSpec, No, Nth, Ro, Rw, Settable, Spec, Virtual, Yes};
    pub use crate::driver::Row;
    pub use crate::error::ValidationErrors;
    pub use crate::error::{Error, Result};
    pub use crate::exec::{
        self, Base, Current, Db, Executor, MultiStatement, Primary, SingleStatement, Suits,
        Transaction,
    };
    pub use crate::expr::{
        arithmetic, compare, compare_ordered, morph_any, morph_any_opt, morph_eq, morph_id_columns,
        morph_in_query, morph_is, morph_key_part, morph_none, morph_some, split_key,
        split_key_owned, Arith, ArithRhs, Assign, AssignExpr, Cmp, Comparand, Compare, Cond, Expr,
        Fragment, IntoExpr, MorphAssign, Operand, Present, Text, Value,
    };
    pub use crate::filter::{debug_record, AttrFilter};
    pub use crate::inspect::Inspect;
    pub use crate::inspect::{own_debug, relation_pretty, relation_text, Entry as InspectEntry};
    pub use crate::integration::{CacheFormat, CacheStamp, ParamText};
    pub use crate::load::CollectionPoint;
    pub use crate::load::Frozen;
    pub use crate::load::WireRow;
    pub use crate::load::{
        association_primary_key_of, chain_of, chained_hops, check_inverse, check_single,
        check_through, check_through_morph, column_name, counter_column, database_of, decode_key,
        default_hop_scope, first_last, foreign_key_column, habtm_join_table, hops_of, is_text,
        keyed_hops, link_scope_ast, link_scope_merge, load_by_column, load_by_keys,
        load_by_keys_scoped, morph_hop, morph_id_column, morph_is_by_column, morph_key_is_text,
        morph_links_by, morph_source_hop, morph_take, morph_type_column, owner_only_last, same_str,
        scope_last, scope_link, through_owner_scope, uses_inside, uses_of_type, Adopt, AdoptHead,
        AutoInverse, Cardinality, CollectionMark, CountName, Counted, CountedAs, Declared,
        DeclaredStrict, Habtm, Here, Holds, HoldsCount, Hop, HopScope, Include, InfoInverseOf,
        Inverse, InverseOf, KeptMark, KeyComponent, KeyField, KeyProbe, LazyLoads, LinkScope, Load,
        LoadSet, LoadedRow, LooseMark, Many, MarkHead, MarkSet, MarkUnders, ModeAll, ModeNPlusOne,
        ModeNPlusOneDeclared, MorphLoaded, MorphProbe, MorphProbeSub, MorphSeed, MorphTarget,
        MorphVariant, MorphView, MorphWith, NPlusOneMark, NestedUses, NoInverse, One, OptionalOne,
        OwnerScope, PolymorphicInverse, PolymorphicSeeded, Preload, Reached, Reflected, RelColumn,
        Relation, RelationInfo, SameSet, Seeded, SeededMorph, SingleCard, Strict, StrictMark,
        StrictMode, There, ThroughScope, Under, UnderSet, ViaNone, With, WithCount,
    };
    pub use crate::load::{EagerScope, EagerStep, JoinedNested};
    pub use crate::model::bind_of;
    pub use crate::model::StiWithin;
    pub use crate::model::{__new_from_values, bind_is_blank, secure_token, SecureToken};
    pub use crate::model::{
        reference_set, related_of, related_through_of, related_unscoped_of, NPlusOneRecord, Record,
    };
    pub use crate::model::{
        require_optional_morph, Blank, Callbacks, Column, ColumnInfo, CountedParent, Draft,
        FixtureRecord, FoundRow, Instantiable, Keyed, Model, ModelTag, Morph, MorphTo, Op,
        OptionalMorph, Ordered, ScopeNames, SoftDelete, Writable,
    };
    pub use crate::password::{
        assign_password, check_password, password, Algorithm, AssignedValues, ResetsPassword,
        SecurePassword,
    };
    pub use crate::query::LazyReads;
    pub use crate::query::Lockable;
    pub use crate::query::Readonly;
    pub use crate::query::SameRows;
    pub use crate::query::ScopedQuery;
    pub use crate::query::ValuesOf;
    pub use crate::query::{parent_missing, requery, scoped, Query, Shaped};
    pub use crate::scope::Scope as ScopeOf;
    pub use crate::scope::{Eagered, Opt, ScopeKey, Within, H, Q0, Q1, Q2, Q3};
    pub use crate::serializable::ser::{SerHead, SerLoaded, SerSet};
    pub use crate::types::ReadColumn;
    pub use crate::types::Timestamp;
    pub use crate::types::{
        decode_key_at, decode_nullable, decode_nullable_lenient, decode_nullable_strict,
        decode_required, named_nullable, named_required, unknown_enum_is_null, ArrayItem, Bind,
        CompositeKey, DbBoolEnum, DbEnum, DbFloatEnum, DbIntEnum, Element, EnumHolds, EnumLabels,
        LogicalType, NotNull, Nullability, Nullable, SqlType,
    };
    pub use crate::upsert::{Bulk, Single, Upsert};
    pub use crate::validate::{
        ChildCheck, ContextName, ModelValidator, UniqueRule, Valid, ValidationContext,
        ValidationContexts, Validator, CONTEXT, NO_CONTEXT,
    };
    pub use crate::write::callbacks::{registered_once, Chain, ChainCore};
    pub use crate::write::dirty::ColumnRef;
    pub use crate::write::dirty::{new_record_change_to, new_record_changes};
    pub use crate::write::fields::{put, put_null, DeMap};
    pub use crate::write::Assignable;
    pub use crate::write::BuildValue;
    pub use crate::write::StampColumns;
    pub use crate::write::{__validate_entries, NestedMany};
    pub use crate::write::{cast_enum, CastInput};
    pub use crate::write::{
        count_parent, count_parent_on, count_parent_on_touch, count_parent_touch, insert,
        insert_only, insert_saved, run_dependent, run_dependent_async,
        run_dependent_async_ensuring, run_dependent_habtm, run_dependent_through, stored_size,
        touch_children, touch_parent, touch_parent_on, unique_rows, unique_taken, unique_value,
        valid_record_in, validate_new, validate_new_with, Assoc, Attached, Belongs, BelongsBoth,
        BelongsMorph, BelongsToOf, Built, ChangeRow, ChangeSet, Changes, Collection, Dependent,
        Destroy, Destroyed, Entry, Graph, HabtmKid, HabtmOf, Has, HasManyOf, HasOneOf, HookedRows,
        InsertMany, IntoChild, JoinHooks, Joined, KeyedRows, Kid, Kids, ManyRows, Member, MorphOf,
        MorphVia, NewRecord, NewRow, NewValues, OneRow, Owner, Owns, Parent, PartialRow, Pending,
        RelOf, Size, Strictly, Through, ThroughJoin, ThroughManyOf, ThroughOneOf, ThroughSource,
        UnkeyedRows, SKIP_VALIDATION,
    };
    pub use crate::write::{delete_target, run_target_async};
    pub use crate::write::{
        nested_flag, nested_key, nested_nullable, NestedModel, NestedParams, NestedRel,
    };
    pub use crate::write::{normalize_binds, put_morph};
    pub use crate::write::{touch_condition, touch_parent_cols};
    pub use crate::write::{LinkFn, LinkHabtm, LinkOf, NoLink};
    pub use loco_orm_macros::terminals;
    pub use regex::Regex;
    pub use serde;
    pub use std::future::Future;
}

// The guide pages are doctests (`cargo test -p loco-orm --doc --features guide`): every `rust` block compiles against `guide::bookstore`.
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/basics.md")]
pub mod guide_basics {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/querying.md")]
pub mod guide_querying {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/associations.md")]
pub mod guide_associations {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/migrations.md")]
pub mod guide_migrations {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/fixtures.md")]
pub mod guide_fixtures {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/encryption.md")]
pub mod guide_encryption {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/differences.md")]
pub mod guide_differences {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/associations-loading.md")]
pub mod guide_associations_loading {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/writes.md")]
pub mod guide_writes {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/callbacks-and-validations.md")]
pub mod guide_callbacks_and_validations {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/models-and-types.md")]
pub mod guide_models_and_types {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/pg-types.md")]
pub mod guide_pg_types {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/guide/connections-and-schema.md")]
pub mod guide_connections_and_schema {}
#[cfg(all(doctest, feature = "guide"))]
#[doc = include_str!("../docs/differential-tests.md")]
pub mod guide_differential_tests {}
