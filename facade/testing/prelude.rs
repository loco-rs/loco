#[cfg(loco_db)]
pub use crate::testing::db::*;
#[cfg(feature = "testing-html")]
pub use crate::testing::selector::*;
// In a test, `select` is the HTML selector; the SQL builder stays reachable
// as `loco_rs::orm::sql::select`.
#[cfg(feature = "testing-html")]
pub use crate::testing::selector::select;
#[cfg(feature = "auth")]
pub use crate::testing::session::sign_in;
pub use axum::http::Method;

pub use crate::controller::routing::RouteTable;
pub use crate::testing::{
    app::*, inertia::*, jobs::EnqueuedJob, redaction::*, request::*, response::*, routing::*,
};
// A test file needs the app prelude too (`Result`, `Json`, `Job`, ...).
pub use crate::prelude::*;
