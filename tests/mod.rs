mod build_scripts;
// The controller tests serve through `infra_cfg::server`, which boots with
// `tests_cfg::db::AppHook`; both only exist with a database.
#[cfg(feature = "with-db")]
mod controller;
#[cfg(feature = "with-db")]
mod infra_cfg;
