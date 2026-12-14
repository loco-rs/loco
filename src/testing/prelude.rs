#[cfg(feature = "with-db")]
pub use crate::testing::db::*;
#[cfg(feature = "testing-html")]
pub use crate::testing::selector::*;
// In a test, `select` is the HTML selector; the SQL builder stays reachable
// as `loco_rs::orm::sql::select`.
#[cfg(feature = "testing-html")]
pub use crate::testing::selector::select;
#[cfg(feature = "auth_session")]
pub use crate::testing::session::sign_in;
pub use crate::testing::{redaction::*, request::*};
// A test file needs the app prelude too (`Required`, `Db`, `model`, ...).
#[cfg(feature = "with-db")]
pub use crate::prelude::*;
