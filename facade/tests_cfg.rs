pub use ::loco_core::tests_cfg::*;

#[cfg(all(test, feature = "postgres"))]
#[path = "../src/tests_cfg/postgres.rs"]
pub mod postgres;

pub mod config {
    use tree_fs::{Tree, TreeBuilder};

    pub use ::loco_core::tests_cfg::config::*;

    /// A `SQLite` database in a temporary folder, which is removed when the second value is
    /// dropped.
    ///
    /// # Panics
    ///
    /// When the temporary folder cannot be created.
    #[must_use]
    pub fn get_sqlite_test_config(db_filename: &str) -> (crate::config::Database, Tree) {
        let tree = TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let mut config = get_database_config();
        let file = tree.root.join(format!("{db_filename}.db?mode=rwc"));
        config.uri = format!("sqlite://{}", file.display());
        (config, tree)
    }
}
