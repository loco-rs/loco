mod build_scripts;
// The controller tests serve through `infra_cfg::server`, which boots with
// `tests_cfg::db::AppHook`; both only exist with a database.
#[cfg(loco_db)]
mod controller;
#[cfg(loco_db)]
mod infra_cfg;
