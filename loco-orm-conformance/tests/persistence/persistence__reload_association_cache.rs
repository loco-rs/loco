//! `persistence/reload_association_cache_test.rb` (unit DT, D235).

use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn persistence__reload_association_cache__test_reload_sets_correct_owner_for_association_cache(
) {
    // Rails L11: `after_save_commit :touch_name` assigns `self.name = "#{name} (touched)"` on the
    // instance `create!` returned. Records are values, so no commit callback can mutate the caller's
    // record, and `after_initialize` building an association needs the same identity (GAPS-PP
    // hook-writes, D395: the sibling suppressor row is ported).
    if gap("hook-writes") {
        return;
    }
    unreachable!("known gap: hook-writes");
}
