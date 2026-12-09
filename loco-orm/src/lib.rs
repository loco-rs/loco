//! loco-orm: typed models, queries and relations over SQLite and PostgreSQL.
//!
//! Layering (SPEC §1.3): `render` is the only module that writes SQL text, `driver`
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
    clippy::too_long_first_doc_paragraph
)]

#[cfg(not(any(feature = "sqlite", feature = "postgres")))]
compile_error!("loco-orm needs at least one of the features `sqlite` and `postgres`");

// The model macros name the crate `::loco_orm`; the guide module below uses them in-crate.
extern crate self as loco_orm;

mod ast;
pub use ast::{AssociationUse, MethodKind, UseContext};
mod driver;
mod render;

pub mod coded;
pub mod error;
pub mod exec;
pub mod expr;
pub mod filter;
pub mod insert_select;
pub mod integration;
pub mod password;
pub mod load;
pub mod migrate;
pub mod model;
pub mod present;
pub mod query;
pub mod query_logs;
pub mod statement_cache;
pub mod rails_time;
pub mod raw;

/// The guide's bookstore models, for its doctests. Hidden, not public API.
#[cfg(feature = "guide")]
#[doc(hidden)]
#[path = "scope/bookstore.rs"]
pub mod guide_bookstore;
#[cfg(feature = "guide")]
#[doc(hidden)]
pub mod guide {
    pub use crate::guide_bookstore as bookstore;
}

#[doc(hidden)]
pub mod scope;
pub mod serializable;
pub mod serialized;
pub use model::{secure_token, SecureToken};
pub use integration::{parameterize, truncate_words, CacheFormat, CacheKey, CacheStamp, KeyedRows, ParamText, ToParam};
pub use password::{password, Passwords, SecurePassword};
pub mod types;
pub mod upsert;
pub mod messages;
pub mod validate;
pub mod write;

pub use loco_orm_macros::{db_enum, migrations, model, sti_enum};

pub use driver::{JournalMode, Synchronous};
pub use error::{Error, Result};
pub use exec::{
    CacheHit, CacheStats, Cached, Clock, ConnectOptions, Connection, Db, DeprecatedAssociations,
    Expiry, MessageVerifier, MessageVerifiers, Purpose, Signing,
    DeprecationMode, Dialect, Executor, ExplainRegistry, FixedClock, InTransaction, InstantiationEvent, Operation, Primary,
    NoTouch, QueuesCommit, Replica, Savepoint, StatementEvent, Suppressed, SystemClock, Transact, Transaction,
    TransactionEvent, after_all_commit,
    TransactionKind, TransactionOutcome,
};
pub use exec::{AsDbError, Isolation, RawConnection, Retry, TxOptions};
pub use exec::{exec_explain, inspect_binds, ExplainBind};
pub use expr::{
    Alias, Array, Bits, Bound, Compare, Cond, Expr, Frame, JsonDoc, LikePattern, RawKey,
    RowCompare, Sort, Text, Window, sanitize_like,
};
pub use insert_select::{InsertColumns, InsertSelect};
pub use load::{
    foreign_key_columns, foreign_key_of, foreign_type_of, habtm_join_table, has_inverse, RelColumn, inverse_of, Counted, Deleted, Group, Include, Nested, Participant, Preloader, Extending, LoadedRow, JoinSet, OverRows, Row, Relation,
    RelationInfo, RelationOps, ThroughScope, With,
};
pub use migrate::reflect;
pub use migrate::reflect::Reflect;
pub use model::{
    Callbacks, Column, DelegatedInfo, Draft, Keyed, Model, Op, Ordered, Record, Required, SoftDelete, StiWithin, Writable,
};
pub use query::{Lockable, 
    exists, loaded_batches, loaded_batches_by, not_exists, select, Batch, BatchOrder, Clause, Cursor, PrimaryKey, Correlated, Grouped,
    InQuery, Loaded, Loading, Locked, OrNew, Page, Partial, Query, Readonly, ReadonlyQuery, ScopeForCreate, Scoped, Select, TableAlias,
    Unscope,
};
pub use query::{aggregate_of, explain_collected, AggregateInfo, Composed, ComposedNil, ComposedWrite, Convert, ConvertNil, Part, Writes};
pub use present::{Attribute, Attributes};
pub use coded::{Codec, Coded};
pub use serializable::{to_json_list, Serializable, Spec};
pub use serialized::{AsText, Serialized, SerializedBlob};
pub use types::{CompositeKey, Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid, Value};
pub use upsert::{excluded, Bulk, Single, Upsert, UpsertOn};
pub use write::callbacks::{Chain, Pending};
pub use filter::{AttrFilter, DefaultFilters};
pub use write::dirty::{AttributeChange, ColumnRef, Key, Saved};
pub use write::{
    Collection, CounterCache, Counters, Dependent, Attached, Destroy, Graph, InnerError, InsertMany, NestedError, Member, NewValues, Owner, ManyRows,
    NestedMany, NewRow, OneRow,
};

/// The names application code uses without thinking about them: the model macros, the
/// handle and error types, the expression and query types, and (unnamed, as `_`) the
/// traits whose methods the builders are made of. SQL functions are in [`sql`]
/// (`use loco_orm::sql::*`); everything else is at the crate root (`loco_orm::Savepoint`).
pub mod prelude {
    pub use crate::error::{Error, Result};
    pub use crate::exec::{Db, Executor, Isolation, Transaction, TxOptions};
    pub use crate::expr::{Cond, Expr};
    pub use crate::filter::AttrFilter;
    pub use crate::load::Nested;
    pub use crate::model::{Callbacks, Draft, Op};
    pub use crate::validate::Validator;
    pub use crate::load::Preloader;
    pub use crate::query::{OrNew, Page, Query, Writes};
    pub use crate::coded::{Codec, Coded};
    pub use crate::serialized::{AsText, Serialized, SerializedBlob};
    pub use crate::types::{CompositeKey, Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid};
    pub use crate::write::callbacks::Chain;
    pub use crate::write::Dependent;
    pub use crate::{alias, db_enum, model, sti_enum};

    // Method carriers, imported unnamed.
    pub use crate::exec::Transact as _;
    pub use crate::expr::{
        Alias as _, Array as _, Bits as _, Compare as _, JsonDoc as _, RawKey as _,
        RowCompare as _, Text as _,
    };
    pub use crate::load::RelationOps as _;
    pub use crate::validate::Holding as _;
    pub use crate::migrate::reflect::Reflect as _;
    pub use crate::model::{
        ExecutorGuards as _, GeneratesTokens as _, Keyed as _, Model as _, Ordered as _, Record as _, Required as _, SignedId as _, SoftDelete as _, Writable as _,
    };
    pub use crate::present::Attributes as _;
    pub use crate::query::{Composed as _, InQuery as _, TableAlias as _};
    pub use crate::write::CounterCache as _;
    pub use crate::integration::{CacheKey as _, ToParam as _};
    pub use crate::password::{password, SecurePassword as _};
    pub use crate::write::PartialRow as _;
}

/// SQL functions for select lists and subqueries: `use loco_orm::sql::*`.
pub mod sql {
    pub use crate::expr::{
        abs, aliased, avg, avg_decimal, avg_distinct, case, case_of, cast, coalesce, coalesce_of, concat, greatest, least,
        count, count_distinct, count_of, dense_rank, joined, lag, lead, length, lower, max, min, null,
        rank, row_number, sum, sum_distinct, upper, val, Bound, Frame, Window,
        cube, grouping_sets, rollup, together, GroupingElement,
        extract,
    };
    pub use crate::ast::DatePart;
    pub use crate::query::{exists, not_exists, select};
    pub use crate::upsert::excluded;
}

/// Support for the code `#[model]` and `#[db_enum]` generate. Not a public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::model::{secure_token, SecureToken};
    pub use crate::integration::{CacheFormat, CacheStamp, ParamText};
    pub use crate::password::SecurePassword;
    pub use crate::write::Assignable;
    pub use crate::load::Frozen;
    pub use crate::query::Readonly;
    pub use crate::write::touch_parent_cols;
    pub use crate::write::normalize_binds;
    pub use crate::ast::{AssociationUse, UseContext};
    pub use crate::driver::Row;
    pub use crate::error::{Error, Result};
    pub use crate::exec::{Db, Executor, MultiStatement, Primary, SingleStatement, Suits, Transaction};
    pub use crate::query::Lockable;
    pub use crate::expr::{
        arithmetic, compare, compare_ordered, morph_any, morph_any_opt, morph_eq, morph_id_columns, morph_key_part, split_key, split_key_owned, morph_in_query, morph_is, morph_none,
        morph_some, Arith, MorphAssign,
        Assign, AssignExpr, Cmp, Comparand, Compare, Cond, Expr, Fragment, IntoExpr, Operand,
        Present, Text, Value,
    };
    pub use crate::load::{
        check_inverse, check_single, check_through, check_through_morph, column_name,
        association_primary_key_of, chain_of, habtm_join_table, counter_column, KeyProbe, RelColumn, RelationInfo, ViaKeyed, ViaNone, default_hop_scope, foreign_key_column, hops_of, load_by_keys, load_by_keys_scoped, load_by_column, morph_hop, morph_id_column, morph_source_hop, morph_type_column, same_str,
        decode_key, first_last, link_scope_ast, owner_only_last, through_owner_scope, LinkScope, scope_last, scope_link, uses_inside, uses_of_type, Cardinality, Counted, Habtm, Here,
        Hop, HopScope, Include, InfoInverseOf, Inverse, InverseOf, KeyField, Load, LoadSet, LoadedRow, Many, MorphLoaded, MorphTarget, MorphVariant, MorphView, MorphWith, Under, UnderSet,
        NoInverse, PolymorphicInverse, Reflected, One, OptionalOne, Preload, Reached, Relation, SameSet, Seeded, SingleCard,
        There, ThroughScope, With,
    };
    pub use crate::model::StiWithin;
    pub use crate::model::{
        Blank, Callbacks, Column, ColumnInfo, Draft, FoundRow, Keyed, Model, Morph, MorphTo, Op, OptionalMorph, Ordered, SoftDelete, Writable, require_optional_morph,
    };
    pub use crate::query::ValuesOf;
    pub use crate::query::{parent_missing, requery, Query, Shaped};
    pub use crate::scope::{End, ScopeKey, Within, H, Q0, Q1, Q2, Q3};
    pub use crate::scope::Scope as ScopeOf;
    pub use crate::load::{EagerScope, EagerStep, JoinedNested};
    pub use crate::types::Timestamp;
    pub use crate::types::{
        CompositeKey, decode_nullable, decode_required, decode_key_at, named_nullable, named_required, Bind, DbEnum,
        DbFloatEnum, DbIntEnum, LogicalType, NotNull, Nullability, Nullable, SqlType,
    };
    pub use crate::upsert::{Bulk, Single, Upsert};
    pub use crate::validate::{ChildCheck, ContextName, ValidationContext, Valid, Validator, CONTEXT};
    pub use crate::write::callbacks::Chain;
    pub use crate::write::StampColumns;
    pub use crate::write::dirty::{new_record_change_to, new_record_changes};
    pub use crate::filter::{Active as ActiveFilters, AttrFilter};
    pub use crate::write::{
        count_parent, count_parent_on, count_parent_on_touch, count_parent_touch, insert, insert_only, insert_saved, remove_keyed_rows,
        remove_unkeyed_rows, retarget_keyed_row, retarget_unkeyed_row, run_dependent,
        run_dependent_habtm, run_dependent_through, touch_children, touch_parent, touch_parent_on,
        unique_taken, valid_record_in, validate_new, validate_new_with, Assoc, Belongs, BelongsBoth, BelongsMorph, BelongsToOf, Built, Changes,
        Collection, Dependent, Attached, Destroy, Graph, HabtmKid, HabtmOf, Has, HasManyOf, HasOneOf, Member, NewValues, Owner, Through,
        InsertMany, IntoChild, Joined, Kid, Kids, ManyRows, NewRow, OneRow, Owns, Parent,
        PartialRow, Pending, Set, MorphVia, RelOf, ThroughJoin, ThroughManyOf, ThroughOneOf, ThroughSource, Unset, SKIP_VALIDATION,
    };
    pub use crate::write::{
        nested_flag, nested_key, nested_nullable, NestedModel, NestedParams, NestedRel,
    };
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
