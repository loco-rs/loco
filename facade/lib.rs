#![doc = include_str!("../README.md")]

pub use ::loco_core::*;

/// What an app's files import: `use loco_rs::prelude::*;`.
pub mod prelude {
    pub use ::loco_core::prelude::*;

    #[cfg(feature = "testing")]
    pub use crate::testing::prelude::*;
    // Both preludes have a `select`; with a database this one means the query builder's.
    #[cfg(all(loco_db, feature = "testing-html"))]
    pub use ::loco_core::prelude::select;
}

#[cfg(feature = "testing")]
pub mod testing;
#[cfg(feature = "testing")]
pub use axum_test::{TestResponse, TestServer};

/// A context without an app, for tests.
#[cfg(feature = "testing")]
pub mod tests_cfg;
