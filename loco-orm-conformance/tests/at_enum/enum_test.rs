//! `enum_test.rb`: `enum` declarations of `Book` (`#[db_enum]` columns of `EBook`).
use super::models::*;
use loco_orm::types::DbIntEnum;
use loco_orm_conformance::fixtures::books;
use loco_orm_conformance::int_enums::LastRead;
use loco_orm_conformance::prelude::*;

/// `fixtures :books, :authors, :author_addresses` (`enum_test.rb:9`).
const FIXTURES: &[&str] = &["books", "authors", "author_addresses"];

/// `@book = books(:awdr)` (`enum_test.rb:12`).
async fn awdr(tx: &impl Executor) -> EBook {
    EBook::find(books::AWDR as i32, tx).await.unwrap()
}

#[tokio::test]
async fn enum__test_query_state_by_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L54", &(book.status == Some(BStatus::Published)));
    check("L55", &(book.status == Some(BStatus::Written)));
    check("L56", &(book.status == Some(BStatus::Proposed)));
    check("L58", &(book.last_read == Some(LastRead::Read)));
    check("L59", &(book.language == Some(Language::English)));
    check("L60", &(book.author_visibility == Some(Visibility::Visible)));
    check("L61", &(book.illustrator_visibility == Some(Visibility::Visible)));
    check("L62", &(book.font_size == Some(FontSize::Medium)));
    check("L63", &(book.difficulty == Some(Difficulty::Medium)));
}
