//! `associations/bidirectional_destroy_dependencies_test.rb` (unit HY, D242): `Content` and
//! `ContentPosition` each destroy the other (`has_one .. dependent: :destroy` and
//! `belongs_to .. dependent: :destroy`) and each destroys itself once.

use loco_orm_conformance::ar::assoc::hy::{
    HyContent, HyContentPosition, HyContentTwice, CONTENT_DESTROYED, DESTROY_COUNT,
    POSITION_DESTROYED,
};
use loco_orm_conformance::prelude::*;

/// The two logs are process-wide, as Rails' class-level `destroyed_ids` are: one test at a time.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const FIXTURES: &[&str] = &["content", "content_positions"];

/// `setup`: clear both logs.
fn clear() {
    for log in [&CONTENT_DESTROYED, &POSITION_DESTROYED] {
        log.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
}

fn read(log: &std::sync::Mutex<Vec<i64>>) -> Vec<i64> {
    log.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

#[tokio::test]
async fn associations__bidirectional_destroy_dependencies__test_bidirectional_dependence_when_destroying_item_with_belongs_to_association(
) {
    let _serial = SERIAL.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    clear();
    let position = HyContentPosition::find(1).on(&tx).await.unwrap();
    // `content_position.content`: `assert_not_nil` records the record.
    let content = position
        .related(HyContentPosition::content)
        .first()
        .on(&tx)
        .await;
    check("L17", &content);
    position.destroy().on(&tx).await.unwrap();
    check("L21", &read(&POSITION_DESTROYED));
    check("L22", &read(&CONTENT_DESTROYED));
}

#[tokio::test]
async fn associations__bidirectional_destroy_dependencies__test_bidirectional_dependence_when_destroying_item_with_has_one_association(
) {
    let _serial = SERIAL.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    clear();
    let content = HyContent::find(1).on(&tx).await.unwrap();
    // `content.content_position`.
    let position = content
        .related(HyContent::content_position)
        .first()
        .on(&tx)
        .await;
    check("L28", &position);
    content.destroy().on(&tx).await.unwrap();
    check("L32", &read(&CONTENT_DESTROYED));
    check("L33", &read(&POSITION_DESTROYED));
}

#[tokio::test]
async fn associations__bidirectional_destroy_dependencies__test_bidirectional_dependence_when_destroying_item_with_has_one_association_fails_first_time(
) {
    let _serial = SERIAL.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    clear();
    DESTROY_COUNT.store(0, std::sync::atomic::Ordering::SeqCst);
    let content = HyContentTwice::find(1).on(&tx).await.unwrap();
    // `2.times { content.destroy }`: the callback stops the first one, and what it had deleted is back.
    let first = content.clone().destroy().on(&tx).await;
    let kept = first.is_err()
        && HyContentTwice::filter(HyContentTwice::id.eq(content.id))
            .exists()
            .on(&tx)
            .await
            .unwrap()
        && HyContentPosition::filter(HyContentPosition::content_id.eq(Id::new(1)))
            .exists()
            .on(&tx)
            .await
            .unwrap();
    let id = content.id;
    let second = content.destroy().on(&tx).await;
    second.unwrap();
    let gone = !HyContentTwice::filter(HyContentTwice::id.eq(id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L41", &(kept && gone));
}
