//! `relation/update_all_test.rb` (unit R2, D171).

use loco_orm_conformance::ar::assoc::t3;
use loco_orm_conformance::ar::ht::HtAuthor;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::{Comment, Post, WarehouseThing};
use loco_orm_conformance::oracle::{check_instants, Instants};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__update_all__test_update_all_with_non_standard_table_name() {
    let cx = Cx::new(&["warehouse-things"]).await;
    let tx = cx.tx().await;
    // `update_all(["value = ?", 0])` is `change().value(0)`.
    let n = WarehouseThing::filter(WarehouseThing::id.eq(Id::new(1)))
        .change()
        .set(WarehouseThing::value, 0)
        .update_all()
        .on(&tx)
        .await;
    check("L46", &n.map(|n| i64::try_from(n).unwrap()));
    let thing = WarehouseThing::find(Id::new(1)).on(&tx).await.unwrap();
    check("L47", &thing.value);
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_blank_argument() {
    let cx = Cx::new(&["comments"]).await;
    let tx = cx.tx().await;
    // `Comment.update_all({})`: an empty list of attributes to change.
    let r = Comment::query()
        .all_rows()
        .change()
        .update_all()
        .on(&tx)
        .await;
    check_err("L51", &r);
    let message = match &r {
        Err(loco_orm::Error::Configuration(message)) => message.clone(),
        other => format!("{other:?}"),
    };
    check("L53", &message);
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_order_and_limit_updates_subset_only() {
    let cx = Cx::new(&["authors", "author_addresses", "posts"]).await;
    let tx = cx.tx().await;
    // `author.posts_sorted_by_id_limited`: `has_many :posts, -> { order("posts.id").limit(1) }`.
    let author = HtAuthor::find(Id::new(fixtures::authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let limited = || author.related(HtAuthor::posts_sorted_by_id_limited);
    check(
        "L511",
        &limited()
            .size()
            .on(&tx)
            .await
            .map(|n| i64::try_from(n).unwrap()),
    );
    check(
        "L512",
        &limited()
            .limit(2)
            .size()
            .on(&tx)
            .await
            .map(|n| i64::try_from(n).unwrap()),
    );
    let n = limited()
        .change()
        .set(t3::Post::body, "bulk update!")
        .update_all()
        .on(&tx)
        .await;
    check("L513", &n.map(|n| i64::try_from(n).unwrap()));
    let welcome = Post::find(Id::new(1)).on(&tx).await.unwrap();
    check("L514", &welcome.body);
    let thinking = Post::find(Id::new(2)).on(&tx).await.unwrap();
    check("L515", &thinking.body);
}

// ---- touch_all (Rails `Developer.where(name: "David").touch_all(..)`) ---------------------

use loco_orm_conformance::ar::assoc::r2::TouchDeveloper;

const DEVELOPERS: &[&str] = &["developers"];

fn david() -> Query<TouchDeveloper> {
    TouchDeveloper::filter(TouchDeveloper::name.eq("David"))
}

#[tokio::test]
async fn relation__update_all__test_touch_all_with_given_time() {
    let cx = Cx::new(DEVELOPERS).await;
    let tx = cx.tx().await;
    let _before = david().first().on(&tx).await.unwrap().unwrap();
    // `Time.utc(2015, 2, 16, 4, 54, 0)`.
    let new_time = loco_orm::Timestamp::from_timestamp(1_424_062_440, 0).unwrap_or_default();
    david()
        .change()
        .touch_all_columns(TouchDeveloper::legacy_created_at, Some(new_time))
        .on(&tx)
        .await
        .unwrap();
    let after = david().first().on(&tx).await.unwrap().unwrap();
    // `refute_equal previously, developer.created_at` records the new value.
    check("L317", &after.legacy_created_at);
    check("L318", &after.legacy_updated_at);
    check("L319", &after.legacy_created_at);
    check("L320", &after.legacy_updated_at);
}

// The clock stands at `now` (`Cx::at`), so the stamps a touch writes are known; Rails records the
// compared values as volatile, so the relation they hold is what `check_instants` asserts.
fn now() -> loco_orm::Timestamp {
    loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default()
}

fn jamis() -> Query<TouchDeveloper> {
    TouchDeveloper::filter(TouchDeveloper::name.eq("Jamis"))
}

#[tokio::test]
async fn relation__update_all__test_touch_all_updates_records_timestamps() {
    let cx = Cx::at(DEVELOPERS, now()).await;
    let tx = cx.tx().await;
    let david_before = david().first().on(&tx).await.unwrap().unwrap();
    let jamis_before = jamis().first().on(&tx).await.unwrap().unwrap();
    david().change().touch_all(None).on(&tx).await.unwrap();
    let david_after = david().first().on(&tx).await.unwrap().unwrap();
    let jamis_after = jamis().first().on(&tx).await.unwrap().unwrap();
    check_instants(
        "L281",
        Instants::NotEqual,
        david_before.legacy_updated_at.unwrap(),
        david_after.legacy_updated_at.unwrap(),
    );
    check_instants(
        "L282",
        Instants::Equal,
        jamis_before.legacy_updated_at.unwrap(),
        jamis_after.legacy_updated_at.unwrap(),
    );
}

#[tokio::test]
async fn relation__update_all__test_touch_all_with_custom_timestamp() {
    let cx = Cx::at(DEVELOPERS, now()).await;
    let tx = cx.tx().await;
    let before = david().first().on(&tx).await.unwrap().unwrap();
    david()
        .change()
        .touch_all_columns(TouchDeveloper::legacy_created_at, None)
        .on(&tx)
        .await
        .unwrap();
    let after = david().first().on(&tx).await.unwrap().unwrap();
    check_instants(
        "L292",
        Instants::NotEqual,
        before.legacy_created_at.unwrap(),
        after.legacy_created_at.unwrap(),
    );
    check_instants(
        "L293",
        Instants::NotEqual,
        before.legacy_updated_at.unwrap(),
        after.legacy_updated_at.unwrap(),
    );
}

/// `Developer.where(name: "David").touch_all(:updated_at)`: `updated_at` is an alias of the
/// `legacy_updated_at` column.
#[tokio::test]
async fn relation__update_all__test_touch_all_with_aliased_for_update_timestamp() {
    let cx = Cx::at(DEVELOPERS, now()).await;
    let tx = cx.tx().await;
    check_held(
        "L297",
        &["assert"],
        <TouchDeveloper as Model>::ALIASES
            .iter()
            .any(|(alias, column)| *alias == "updated_at" && *column == "legacy_updated_at"),
    );
    let before = david().first().on(&tx).await.unwrap().unwrap();
    david()
        .change()
        .touch_all_columns(TouchDeveloper::updated_at, None)
        .on(&tx)
        .await
        .unwrap();
    let after = david().first().on(&tx).await.unwrap().unwrap();
    check_instants(
        "L305",
        Instants::Equal,
        before.legacy_created_at.unwrap(),
        after.legacy_created_at.unwrap(),
    );
    check_instants(
        "L306",
        Instants::NotEqual,
        before.legacy_updated_at.unwrap(),
        after.legacy_updated_at.unwrap(),
    );
}
