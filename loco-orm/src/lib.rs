//! loco-orm: typed models, queries and relations over SQLite and PostgreSQL.
//!
//! Layering (SPEC §1.3): `render` is the only module that names `sea_query`, `driver`
//! the only one that names `sqlx`. Everything else speaks Loco's own `ast`.

#![forbid(unsafe_code)]

#[cfg(not(any(feature = "sqlite", feature = "postgres")))]
compile_error!("loco-orm needs at least one of the features `sqlite` and `postgres`");

mod ast;
mod driver;
mod render;

pub mod error;
pub mod exec;
pub mod expr;
pub mod load;
pub mod model;
pub mod query;
pub mod raw;
pub mod scope;
pub mod types;
pub mod write;

pub use loco_orm_macros::{db_enum, model};

pub use error::{Error, Result};
pub use exec::{
    Atomic, Clock, ConnectOptions, Connection, Db, Dialect, Executor, FixedClock, Primary,
    Replica, Savepoint, SystemClock, Transaction,
};
pub use expr::{Cond, Expr, Order};
pub use load::{Loaded, Relation};
pub use model::{Column, Keyed, Model, Record, Writable};
pub use query::{Page, Query, Select};
pub use types::{Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid};
pub use write::Changes;

/// Everything application code normally needs.
pub mod prelude {
    pub use crate::error::{Error, Result};
    pub use crate::exec::{
        Atomic, Connection, Db, Dialect, Executor, Primary, Replica, Savepoint, Transaction,
    };
    pub use crate::expr::{
        Compare, Cond, Expr, Order, Text, avg, both, coalesce, count, count_distinct, count_of,
        either, length, lower, max, min, on, sum, upper, val,
    };
    pub use crate::load::{Loaded, RelationOps};
    pub use crate::model::{Column, Keyed, Model, Record, Writable};
    pub use crate::query::{Page, Query};
    pub use crate::types::{Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid};
    pub use loco_orm_macros::{db_enum, model};
}

/// Support for the code `#[model]` and `#[db_enum]` generate. Not a public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::ast::{BinOp, Node};
    pub use crate::driver::Row;
    pub use crate::error::{Error, Result};
    pub use crate::exec::{Executor, MultiStatement, SingleStatement, Suits};
    pub use crate::expr::{Assign, AssignExpr, Cond, Expr, IntoExpr, Operand, Value, arithmetic};
    pub use crate::load::{
        Cardinality, Here, KeyField, Load, LoadSet, Loaded, Many, One, OptionalOne, Preload, Relation,
        There, load_by_keys,
    };
    pub use crate::model::{Column, ColumnInfo, Keyed, Model, Writable};
    pub use crate::types::{
        Bind, DbEnum, LogicalType, NotNull, Nullable, SqlType, decode_nullable, decode_required,
    };
    pub use crate::write::{Changes, Set, Unset, insert};
    pub use std::future::Future;
}
