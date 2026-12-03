//! `arel/update_manager_test.rb`: `UpdateManager` statements, ported as
//! `Query::change()…update_all`. Setting the key is a compile-fail case
//! (`tests/ui/arel__update_manager__test_set_takes_a_list_of_lists.rs`).

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__update_manager__test_set_updates_with_null() {
    let cx = Cx::arel().await;
    let update = User::query().all_rows().change().name(None::<String>);
    let (n, sql) = capture(update.update_all(cx.db())).await;
    n.expect("update");
    // Rails inlines NULL; loco-orm binds `None`.
    check_sql("L82", &sql);
}
