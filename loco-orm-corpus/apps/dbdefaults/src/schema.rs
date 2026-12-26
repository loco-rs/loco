//! Schema (raw DDL: NOT NULL defaults, a sequence default, expression defaults) and the model.

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

pub async fn migrate(db: &Db) {
    let ddl: &[&str] = match db.dialect() {
        Dialect::Sqlite => &[
            "CREATE TABLE things (id INTEGER PRIMARY KEY, label varchar(20) NOT NULL DEFAULT 'none', \
             rank integer NOT NULL DEFAULT 0, seq integer, born date DEFAULT CURRENT_DATE, \
             code varchar(10) DEFAULT (upper('abc')), flag boolean NOT NULL DEFAULT 0, \
             ratio float DEFAULT 1.5, price decimal(8,2) DEFAULT 9.99)",
        ],
        _ => &[
            "DROP TABLE IF EXISTS things",
            "DROP SEQUENCE IF EXISTS things_seq",
            "CREATE SEQUENCE things_seq",
            "CREATE TABLE things (id bigserial PRIMARY KEY, label varchar(20) NOT NULL DEFAULT 'none', \
             rank integer NOT NULL DEFAULT 0, seq integer DEFAULT nextval('things_seq'), born date DEFAULT CURRENT_DATE, \
             code varchar(10) DEFAULT upper('abc'), flag boolean NOT NULL DEFAULT false, \
             ratio double precision DEFAULT 1.5, price numeric(8,2) DEFAULT 9.99)",
        ],
    };
    for sql in ddl {
        raw::execute(sql).run().on(db).await.expect("create things");
    }
}

fn none_label() -> String {
    "none".to_owned()
}
fn zero() -> i32 {
    0
}
fn off() -> bool {
    false
}
fn ratio() -> f64 {
    1.5
}
fn price() -> Decimal {
    "9.99".parse().expect("decimal")
}

/// The schema's static defaults are stated with `initial` (Rails reads them from the table); the
/// function and sequence defaults are not: the database fills them in.
#[model(table_name = "things")]
pub struct Thing {
    pub id: Id<Thing>,
    #[column(default, initial = none_label)]
    pub label: String,
    #[column(default, initial = zero)]
    pub rank: i32,
    #[column(default_function)]
    pub seq: Option<i32>,
    #[column(default_function)]
    pub born: Option<Date>,
    #[column(default_function)]
    pub code: Option<String>,
    #[column(default, initial = off)]
    pub flag: bool,
    #[column(default, initial = ratio)]
    pub ratio: Option<f64>,
    #[column(default, initial = price)]
    pub price: Option<Decimal>,
}
