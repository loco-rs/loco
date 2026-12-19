// fixtures_test.rb:1201 `funny_jokes(:a_joke)` with no `set_fixture_class` raises FixtureClassNotFound: the
// fixture set has no model class to read the row with. A loco-orm fixture set names its model by type; `get`
// without the type cannot infer it.

use loco_orm::fixtures::Fixtures;

async fn read(fx: &Fixtures, db: &loco_orm::exec::Db) {
    let _ = fx.get("a_joke").on(db).await;
}

fn main() {}
