//! loco-orm: typed models, queries and relations over SQLite and PostgreSQL.
//!
//! Layering (SPEC §1.3): `render` is the only module that names `sea_query`, `driver`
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

mod ast;
pub use ast::{AssociationUse, MethodKind, UseContext};
mod driver;
mod render;

pub mod error;
pub mod exec;
pub mod expr;
pub mod insert_select;
pub mod load;
pub mod migrate;
pub mod model;
pub mod query;
pub mod raw;

#[doc(hidden)]
pub mod scope;
pub mod types;
pub mod upsert;
pub mod validate;
pub mod write;

pub use loco_orm_macros::{db_enum, migrations, model, sti_enum};

pub use driver::{JournalMode, Synchronous};
pub use error::{Error, Result};
pub use exec::{
    CacheHit, CacheStats, Cached, Clock, ConnectOptions, Connection, Db, DeprecatedAssociations,
    DeprecationMode, Dialect, Executor, ExplainRegistry, FixedClock, InTransaction, Primary,
    Replica, Savepoint, StatementEvent, SystemClock, Transact, Transaction, TransactionEvent,
    TransactionKind, TransactionOutcome,
};
pub use expr::{
    Alias, Array, Bits, Bound, Compare, Cond, Expr, Frame, JsonDoc, LikePattern, RawKey, Sort,
    Text, Window,
};
pub use insert_select::{InsertColumns, InsertSelect};
pub use load::{
    has_inverse, inverse_of, Include, Nested, Relation, RelationInfo, RelationOps, With,
};
pub use migrate::reflect;
pub use migrate::reflect::Reflect;
pub use model::{
    Callbacks, Column, Draft, Keyed, Model, Op, Record, Required, StiWithin, Writable,
};
pub use query::Writes;
pub use query::{
    exists, loaded_batches, not_exists, select, Batch, BatchOrder, Clause, Correlated, Grouped,
    InQuery, Loading, Locked, Page, Query, ScopeForCreate, Scoped, Select, Unscope,
};
pub use types::{Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid, Value};
pub use upsert::{excluded, Bulk, Single, Upsert, UpsertOn};
pub use write::callbacks::Chain;
pub use write::dirty::{AttributeChange, ColumnRef, Saved};
pub use write::{InsertMany, ManyRows, NewRow, OneRow};

/// Everything application code normally needs.
pub mod prelude {
    pub use crate::alias;
    pub use crate::error::{Error, Result};
    pub use crate::exec::{
        CacheHit, CacheStats, Cached, Connection, Db, Dialect, Executor, InTransaction, Primary,
        Replica, Savepoint, Transact, Transaction,
    };
    pub use crate::expr::{
        aliased, avg, avg_decimal, avg_distinct, case, case_of, coalesce, concat, count,
        count_distinct, count_of, dense_rank, lag, lead, length, lower, max, min, rank, row_number,
        sum, sum_distinct, upper, val, Alias, Array, Bits, Bound, Compare, Cond, Expr, Frame,
        JsonDoc, LikePattern, RawKey, Text, Window,
    };
    pub use crate::load::{has_inverse, inverse_of, Include, RelationInfo, RelationOps};
    pub use crate::migrate::reflect::Reflect;
    pub use crate::model::{
        Callbacks, Column, Draft, Keyed, Model, Op, Record, Required, StiWithin, Writable,
    };
    pub use crate::query::{exists, not_exists, select, InQuery, TableAlias};
    pub use crate::query::{Batch, BatchOrder, Clause, Loading, Page, Query};
    pub use crate::types::{Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid};
    pub use crate::write::callbacks::Chain;
    pub use crate::write::{Collection, Dependent, Destroy, Graph, NestedMany};
    pub use loco_orm_macros::{db_enum, model, sti_enum};
}

/// Support for the code `#[model]` and `#[db_enum]` generate. Not a public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::ast::{AssociationUse, UseContext};
    pub use crate::driver::Row;
    pub use crate::error::{Error, Result};
    pub use crate::exec::{Executor, MultiStatement, SingleStatement, Suits};
    pub use crate::expr::{
        arithmetic, compare, compare_ordered, morph_eq, morph_is, Arith, Assign, AssignExpr, Cmp,
        Comparand, Compare, Cond, Expr, Fragment, IntoExpr, Operand, Present, Value,
    };
    pub use crate::load::{
        check_inverse, check_single, check_through, check_through_morph, counter_column,
        default_hop_scope, hops_of, load_by_keys, morph_hop, morph_source_hop, owner_only_last,
        scope_last, uses_inside, uses_of_type, Cardinality, Habtm, Here, Hop, HopScope, Include,
        Inverse, InverseOf, KeyField, Load, LoadSet, Many, NoInverse, One, OptionalOne, Preload,
        Reached, Relation, SameSet, Seeded, SingleCard, There, With,
    };
    pub use crate::model::StiWithin;
    pub use crate::model::{
        Callbacks, Column, ColumnInfo, Draft, FoundRow, Keyed, Model, Morph, MorphTo, Op, Writable,
    };
    pub use crate::query::{requery, Query, Shaped};
    pub use crate::scope::{End, ScopeKey, Within, H, Q0, Q1, Q2, Q3};
    pub use crate::types::{
        decode_nullable, decode_required, named_nullable, named_required, Bind, DbEnum,
        LogicalType, NotNull, Nullability, Nullable, SqlType,
    };
    pub use crate::upsert::{Bulk, Single, Upsert};
    pub use crate::validate::{ValidationContext, CONTEXT};
    pub use crate::write::callbacks::Chain;
    pub use crate::write::{
        count_parent, insert, insert_only, insert_saved, remove_keyed_rows, remove_unkeyed_rows,
        retarget_keyed_row, retarget_unkeyed_row, run_dependent, run_dependent_habtm,
        run_dependent_through, touch_parent, unique_taken, validate_new, validate_new_with, Assoc,
        Belongs, BelongsToOf, Built, Changes, Collection, Dependent, Destroy, Graph, HabtmOf, Has,
        HasManyOf, HasOneOf, InsertMany, IntoChild, Joined, Kid, Kids, ManyRows, NewRow, OneRow,
        Owns, Parent, PartialRow, Pending, Set, ThroughJoin, ThroughManyOf, ThroughOneOf, Unset,
        SKIP_VALIDATION,
    };
    pub use crate::write::{
        nested_flag, nested_key, nested_nullable, NestedModel, NestedParams, NestedRel,
    };
    pub use serde;
    pub use std::future::Future;
}
