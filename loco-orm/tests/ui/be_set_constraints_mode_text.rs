use loco_orm::constraints::set_constraints;
use loco_orm::Db;

// Rails `set_constraints(:foo)` raises ArgumentError; the mode is a `ConstraintMode`.
async fn run(db: &Db) {
    let _ = set_constraints(db, "foo", &[]).await;
}

fn main() {}
