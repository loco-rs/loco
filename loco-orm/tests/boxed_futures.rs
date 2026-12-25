//! Cold calls hand out a boxed future: the crate that awaits one compiles none of its code.
#![cfg(feature = "sqlite")]

use std::future::Future;
use std::mem::size_of_val;
use std::pin::Pin;

use loco_orm::migrate::{DumpOptions, Migrations, Migrator};
use loco_orm::Db;

const BOXED: usize = size_of::<Pin<Box<dyn Future<Output = ()> + Send>>>();

#[tokio::test]
async fn a_cold_call_returns_a_boxed_future() {
    let connect = Db::connect("sqlite::memory:");
    assert_eq!(size_of_val(&connect), BOXED, "Db::connect");
    let db = connect.await.unwrap();
    let migrations = Migrations::new();
    let migrator = Migrator::new(&db, migrations);
    let options = DumpOptions::default();

    let sizes = [
        ("Migrator::up", size_of_val(&migrator.up())),
        ("Migrator::down", size_of_val(&migrator.down(1))),
        ("Migrator::status", size_of_val(&migrator.status())),
        ("Db::dump_schema", size_of_val(&db.dump_schema(&options))),
        ("Db::close", size_of_val(&db.close())),
    ];
    for (call, size) in sizes {
        assert_eq!(size, BOXED, "{call}");
    }
}
