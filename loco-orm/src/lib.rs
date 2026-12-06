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

// The model macros name the crate `::loco_orm`; the guide module below uses them in-crate.
extern crate self as loco_orm;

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
pub mod guide;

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
    CacheHit, CacheStats, Cached, Clock, ConnectOptions, Connection, Db, Dialect, Executor, FixedClock, InTransaction, Primary,
    Replica, Savepoint, StatementEvent, SystemClock, DeprecatedAssociations, DeprecationMode, TransactionEvent, TransactionKind, TransactionOutcome, ExplainRegistry, Transact, Transaction,
};
pub use query::Writes;
pub use expr::{
    Alias, Array, Bits, Bound, Compare, Cond, Expr, Frame, JsonDoc, LikePattern, RawKey, Sort,
    Text, Window,
};
pub use insert_select::{InsertColumns, InsertSelect};
pub use migrate::reflect;
pub use migrate::reflect::Reflect;
pub use load::{has_inverse, inverse_of, Include, Nested, Relation, RelationInfo, RelationOps, With};
pub use model::{Callbacks, Column, Draft, Keyed, Model, Op, Record, Required, StiWithin, Writable};
pub use write::callbacks::Chain;
pub use query::{
    exists, not_exists, select, loaded_batches, Batch, BatchOrder, Clause, Correlated, Loading, Grouped, InQuery, Locked, Page, Query, ScopeForCreate, Scoped, Select,
    Unscope, TableAlias,
};
pub use types::{Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid, Value};
pub use upsert::{excluded, Bulk, Single, Upsert, UpsertOn};
pub use write::dirty::{AttributeChange, ColumnRef, Saved};
pub use write::{
    Collection, Dependent, Destroy, Graph, InsertMany, ManyRows, NestedMany, NewRow, OneRow,
};

/// The names application code uses without thinking about them: the model macros, the
/// handle and error types, the expression and query types, and (unnamed, as `_`) the
/// traits whose methods the builders are made of. SQL functions are in [`sql`]
/// (`use loco_orm::sql::*`); everything else is at the crate root (`loco_orm::Savepoint`).
pub mod prelude {
    pub use crate::error::{Error, Result};
    pub use crate::exec::{Db, Executor, Transaction};
    pub use crate::expr::{Cond, Expr};
    pub use crate::load::Nested;
    pub use crate::model::{Callbacks, Draft, Op};
    pub use crate::query::{Page, Query, Writes};
    pub use crate::types::{Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid};
    pub use crate::write::callbacks::Chain;
    pub use crate::write::Dependent;
    pub use crate::{alias, db_enum, model, sti_enum};

    // Method carriers, imported unnamed.
    pub use crate::exec::Transact as _;
    pub use crate::expr::{
        Alias as _, Array as _, Bits as _, Compare as _, JsonDoc as _, RawKey as _, Text as _,
    };
    pub use crate::load::RelationOps as _;
    pub use crate::migrate::reflect::Reflect as _;
    pub use crate::model::{Keyed as _, Model as _, Record as _, Required as _, Writable as _};
    pub use crate::query::{InQuery as _, TableAlias as _};
}

/// SQL functions for select lists and subqueries: `use loco_orm::sql::*`.
pub mod sql {
    pub use crate::expr::{
        aliased, avg, avg_decimal, avg_distinct, case, case_of, coalesce, concat, count,
        count_distinct, count_of, dense_rank, lag, lead, length, lower, max, min, rank,
        row_number, sum, sum_distinct, upper, val, Bound, Frame, Window,
    };
    pub use crate::query::{exists, not_exists, select};
    pub use crate::upsert::excluded;
}

/// Support for the code `#[model]` and `#[db_enum]` generate. Not a public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::model::StiWithin;
    pub use crate::ast::{AssociationUse, UseContext};
    pub use crate::driver::Row;
    pub use crate::error::{Error, Result};
    pub use crate::exec::{Executor, MultiStatement, SingleStatement, Suits};
    pub use crate::expr::{
        arithmetic, compare, compare_ordered, morph_eq, morph_is, Arith, Assign, AssignExpr, Cmp,
        Comparand, Compare, Cond, Expr, Fragment, IntoExpr, Operand, Present, Value,
    };
    pub use crate::load::{
        check_single, check_through, check_through_morph, counter_column, default_hop_scope, hops_of, uses_inside, uses_of_type, load_by_keys,
        morph_hop, morph_source_hop, scope_last, owner_only_last, check_inverse, Inverse, InverseOf, NoInverse, Reached, Seeded, Cardinality, Habtm, Here, Hop, HopScope, Include, KeyField, Load, LoadSet,
        Many, One, OptionalOne, Preload, Relation, SameSet, SingleCard, There, With,
    };
    pub use crate::model::{
        Column, ColumnInfo, Draft, FoundRow, Callbacks, Keyed, Model, Morph, MorphTo, Op, Writable,
    };
    pub use crate::query::{requery, Query, Shaped};
    pub use crate::write::callbacks::Chain;
    pub use crate::scope::{End, ScopeKey, Within, H, Q0, Q1, Q2, Q3};
    pub use crate::types::{
        decode_nullable, decode_required, named_nullable, named_required, Bind, DbEnum, LogicalType, NotNull, Nullability,
        Nullable, SqlType,
    };
    pub use crate::upsert::{Bulk, Single, Upsert};
    pub use crate::validate::{ValidationContext, CONTEXT};
    pub use crate::write::{
        Assoc, Belongs, BelongsToOf, Built, Destroy, Graph, Has, IntoChild, Kid, Kids, Parent, Pending, HasManyOf, HasOneOf, Joined, Owns, PartialRow, remove_keyed_rows, remove_unkeyed_rows, retarget_keyed_row, retarget_unkeyed_row, ThroughJoin, ThroughManyOf, ThroughOneOf, HabtmOf, count_parent, insert, insert_only, run_dependent, run_dependent_habtm, run_dependent_through, touch_parent, validate_new, validate_new_with, unique_taken, SKIP_VALIDATION, Changes, Dependent, InsertMany, ManyRows, NewRow, OneRow, Set, Collection, insert_saved,
        Unset,
    };
    pub use std::future::Future;
    pub use serde;
    pub use crate::write::{nested_flag, nested_key, nested_nullable, NestedModel, NestedParams, NestedRel};
}

// The guide pages are doctests: every `rust` block compiles against `guide::bookstore`.
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/basics.md")]
pub mod guide_basics {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/querying.md")]
pub mod guide_querying {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/associations.md")]
pub mod guide_associations {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/migrations.md")]
pub mod guide_migrations {}
