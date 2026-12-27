// migration/check_constraint_test.rb:230 `check_constraint_exists?(:trades, something: true)` raises
// "At least one of :name or :expression must be supplied". The typed form takes the name, so a call
// that supplies neither does not compile.

use loco_orm::reflect::Reflect;
use loco_orm::Db;

async fn probe(db: &Db) {
    let _ = db.schema().check_constraint_name_exists("trades").await;
}

fn main() {}
// probe-expects: E0061
