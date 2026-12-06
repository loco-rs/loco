pub use async_trait::async_trait;
pub use axum::{
    debug_handler,
    extract::{Form, Multipart, Path, Query, State},
    response::{IntoResponse, Response},
    routing::{delete, get, head, options, patch, post, put, trace},
};
pub use axum_extra::extract::cookie;
pub use chrono::NaiveDateTime as DateTime;
#[cfg(feature = "mailer")]
pub use include_dir::{include_dir, Dir};
// some types required for controller generators
#[cfg(feature = "with-db")]
pub use sea_orm::prelude::{Date, DateTimeUtc, DateTimeWithTimeZone, Decimal, Uuid};
#[cfg(feature = "with-db")]
pub use sea_orm::{
    ActiveModelBehavior, ActiveModelTrait, ActiveValue, ColumnTrait, Condition, ConnectionTrait,
    DatabaseConnection, DbErr, EntityTrait, IntoActiveModel, ModelTrait, Order, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set, TransactionTrait,
};
// The loco-orm names: `model`, `Db`, `Id`, `Timestamp`, `Uuid`, `Decimal`, `Cond`, ... The
// prelude's own explicit `Error`, `Result`, `Json` and `Query` (axum) below shadow the
// ORM's names of the same spelling (an explicit import beats a glob); the ORM ones stay
// reachable as `orm::Error`, `orm::Result`, `orm::Json` and `orm::Query`.
#[cfg(loco_orm_db)]
pub use crate::orm;
#[cfg(loco_orm_db)]
pub use loco_orm::prelude::*;
// `select` is also the HTML selector helper of `testing-html` (`loco_rs::testing::select`):
// under loco-orm the query builder's `select` is the one the prelude means.
#[cfg(loco_orm_db)]
pub use loco_orm::sql::select;
// The SQL functions (`count`, `sum`, `coalesce`, ...) and `excluded`: `sql::count()`, or
// `use loco_rs::prelude::sql::*` where a select list is built.
#[cfg(loco_orm_db)]
pub use loco_orm::sql;
// `Expr` is a type, so importing it is inert. `ExprTrait` is deliberately NOT
// here, and the tests at the bottom of this file exist to keep it out.
//
// It is `impl<T> ExprTrait for T where T: Into<Expr>`, and primitives are
// `Into<Expr>`, so exporting it reaches every value in every file that globs
// this prelude. Two distinct failures, both verified by re-adding it:
//
//   - `n.max(1)` / `n.min(1)` stop compiling: E0034 against `Ord`.
//   - `n.eq(&3)` compiles and is *wrong*. `ExprTrait::eq` takes `self` while
//     `PartialEq::eq` takes `&self`, so the by-value candidate wins without
//     ambiguity and you get an `Expr`, not a `bool`.
//
// It was exported briefly to fix `Expr::col(..).like(..)`, and the eval caught
// `params.page.max(1)` failing one run later. Loco already answers that case
// its own way: `query::condition().contains(col, s)` and its `like` /
// `starts_with` / `ends_with` siblings need no trait in scope.
#[cfg(feature = "with-db")]
pub use sea_orm::sea_query::Expr;
// sugar for controller views to use `data!({"item": ..})` instead of `json!`
pub use serde_json::json as data;

#[cfg(feature = "auth_session_encrypted")]
pub use crate::auth::cookies::EncryptedCookies;
#[cfg(feature = "auth_oauth")]
pub use crate::auth::oauth::{Identity, OAuthFailure, OAuthHandler, SignIn};
#[cfg(feature = "auth_session")]
pub use crate::auth::{
    cookies::SignedCookies,
    session::{CurrentUser, Flash, MaybeCurrentUser, Session, SessionUser},
};
#[cfg(feature = "auth")]
pub use crate::controller::extractor::auth;
#[cfg(feature = "auth")]
pub use crate::controller::extractor::webhook::{SignedWebhook, WebhookSource};
// The deprecated `SharedStore<T>` extractor stays in the prelude until 2.0;
// apps using it see the deprecation note at their use site.
#[allow(deprecated)]
pub use crate::controller::extractor::shared_store::SharedStore;
// Deprecated in favour of `Valid<Json<T>>`; in the prelude until 2.0.
#[allow(deprecated)]
pub use crate::controller::extractor::validate::{JsonValidate, JsonValidateWithMessage};
#[cfg(feature = "auth_session")]
pub use crate::controller::middleware::forgery_protection::CsrfToken;
#[cfg(feature = "with-db")]
pub use crate::model::{query, Authenticable, ModelError, ModelResult};
#[cfg(loco_orm_db)]
pub use crate::model::{Authenticable, ModelError, ModelResult};
#[cfg(feature = "multi-tenancy")]
pub use crate::model::{TenantActiveModelExt, TenantEntity, TenantQueryExt};
pub use crate::{
    app::{AppContext, Initializer},
    bgworker::{BackgroundWorker, Queue},
    clock::{self, Clock},
    controller::{
        bad_request, format,
        middleware::{
            format::{Format, RespondTo},
            remote_ip::RemoteIP,
            MiddlewareStackExt,
        },
        not_found, unauthorized,
        views::{engines::TeraView, ViewEngine, ViewRenderer},
        Json, Routes,
    },
    errors::{Error, OrErr},
    task::{self, Task, TaskInfo},
    validation::{self, Validatable, ValidatorTrait},
    Result,
};
#[cfg(feature = "mailer")]
pub use crate::{mailer, mailer::Mailer};
// Only the trait: `deliver_later` needs it in scope at every call site. It has
// no blanket impl, so it adds no methods to unrelated values. `Channel` and
// `Message` are generic names an app may well define itself; import them from
// `loco_rs::notifications`.
#[cfg(feature = "notifications")]
pub use crate::notifications::{self, Notifier};
// `query::paginate` is in this prelude and returns a `PageResponse` whose
// `meta` is literally a `PagerMeta` — but the pair you render it with was not,
// so the only reachable way to answer a paginated endpoint was to hand-roll an
// envelope carrying the same four fields.
//
// Gated to match the module it re-exports: `views::pagination` is `with-db`,
// and exporting it unconditionally broke every DB-less app at E0432. A gate on
// the definition is not a gate on the re-export.
#[cfg(loco_any_db)]
pub use crate::controller::views::pagination::{Pager, PagerMeta, PaginationQuery};
pub use validator::Validate;
#[cfg(feature = "with-db")]
pub mod model {
    pub use crate::model::query;
}
#[cfg(feature = "testing-core")]
pub use crate::testing::prelude::*;

pub use crate::controller::extractor::valid::{Invalid, Valid};
#[cfg(feature = "with-db")]
pub use crate::controller::extractor::valid::{Rules, ValidWith, ValidateWith};
// Typed access to what the app registered: `Service(svc): Service<Arc<Svc>>`,
// `Settings(s): Settings<AppSettings>`, `Db(db): Db`.
#[cfg(feature = "with-db")]
pub use crate::controller::extractor::app::Db;
pub use crate::controller::extractor::app::{Service, Settings};

// Errors that know their status (`impl HttpError for MyError`, then `?`) and
// `.or_404()` on an `Option` or on `find_by_id(id).one(&db).await`. Neither
// has a blanket impl over all types: the only method they add to std types is
// `or_404`, on `Option` and `Result<Option<_>, _>`. The
// derive shares the trait's name, as serde's do; they live in different
// namespaces.
pub use crate::errors::{HttpError, OrNotFound};
// What `HttpError::status` returns.
pub use axum::http::StatusCode;
#[cfg(feature = "macros")]
pub use loco_macros::HttpError;

// URLs from routes: `path(posts::show, id)` in a handler. A renamed handler
// breaks the call at compile time instead of leaving a dead link.
pub use crate::controller::{path, PathParams};

#[cfg(test)]
mod tests {
    //! A prelude is a glob import in every file of every app, so a trait added
    //! here is added to every value in scope. These call the std methods that a
    //! blanket-impl'd extension trait would shadow; if one stops compiling, the
    //! prelude has started breaking ordinary Rust in user code.
    #![allow(clippy::eq_op)]

    // The glob is the subject of these tests, not a convenience: it is what
    // brings any blanket-impl'd trait into scope. Nothing here names a prelude
    // item on purpose — a test that referenced one would pass even if the
    // shadowing returned.
    #[allow(unused_imports)]
    use super::*;

    #[test]
    fn ordinary_std_methods_are_not_shadowed() {
        let page: u64 = 3;
        assert_eq!(page.max(1), 3);
        assert_eq!(page.min(1), 1);
        assert!(page.eq(&3));
        assert!(page.ne(&4));
    }

    #[test]
    fn ordinary_std_ops_are_not_shadowed() {
        use std::ops::{Add, Div, Mul, Sub};
        assert_eq!(6_u64.add(2), 8);
        assert_eq!(6_u64.sub(2), 4);
        assert_eq!(6_u64.mul(2), 12);
        assert_eq!(6_u64.div(2), 3);
    }
}

/// Guard for audit F5 (E0659): one file imports the whole prelude and uses a loco-orm
/// model next to axum's `Query`, loco's `Json` and `Result`. If an ORM name ever stops
/// being shadowed by the prelude's own explicit import, this stops compiling.
///
/// ```
/// use loco_rs::prelude::*;
///
/// #[model]
/// pub struct X {
///     pub id: Id<X>,
/// }
///
/// async fn handler(
///     Query(page): Query<PaginationQuery>,
///     Json(body): Json<serde_json::Value>,
/// ) -> Result<Response> {
///     let _ = (page.page, body);
///     Ok(().into_response())
/// }
///
/// fn main() {}
/// ```
#[cfg(loco_orm_db)]
#[doc(hidden)]
pub mod orm_prelude_guard {}
