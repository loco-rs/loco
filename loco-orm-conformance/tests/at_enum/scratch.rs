use super::models::*;
use loco_orm::types::DbIntEnum;
use loco_orm_conformance::int_enums::LastRead;
use loco_orm_conformance::prelude::*;
fn id(b: Option<EBook>) -> i64 { b.map_or(-1, |b| i64::from(*b.id.get())) }
#[tokio::test]
async fn scratch() {
    let cx = Cx::new(&["books", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let p = BStatus::Published; let w = BStatus::Written;
    let mut o = vec![];
    o.push(("77", id(EBook::filter(EBook::status.eq(p)).first(&tx).await.unwrap())));
    o.push(("78", id(EBook::filter(EBook::last_read.eq(LastRead::Read)).first(&tx).await.unwrap())));
    o.push(("79", id(EBook::filter(EBook::language.eq(Language::English)).first(&tx).await.unwrap())));
    o.push(("80", id(EBook::filter(EBook::author_visibility.eq(Visibility::Visible)).first(&tx).await.unwrap())));
    o.push(("81", id(EBook::filter(EBook::illustrator_visibility.eq(Visibility::Visible)).first(&tx).await.unwrap())));
    o.push(("82", id(EBook::filter(EBook::difficulty.eq(Difficulty::Medium)).first(&tx).await.unwrap())));
    o.push(("83", id(EBook::filter(EBook::last_read.is_null()).first(&tx).await.unwrap())));
    let david = EAuthor::find(loco_orm_conformance::fixtures::authors::DAVID, &tx).await.unwrap();
    o.push(("84", id(david.related(EAuthor::unpublished_books).first(&tx).await.unwrap())));
    o.push(("96", id(EBook::filter(EBook::status.eq(w)).first(&tx).await.unwrap())));
    o.push(("98", id(EBook::filter(EBook::status.in_list([w, w])).first(&tx).await.unwrap())));
    o.push(("99", id(EBook::filter(EBook::status.ne(p)).first(&tx).await.unwrap())));
    o.push(("100", id(EBook::filter(EBook::status.ne(w)).first(&tx).await.unwrap())));
    o.push(("124", id(EBook::filter(EBook::cover.eq(Cover::Soft)).first(&tx).await.unwrap())));
    o.push(("125", id(EBook::filter(EBook::cover.ne(Cover::Hard)).first(&tx).await.unwrap())));
    let _ = DbIntEnum::as_int(&p);
    eprintln!("IDS {o:?}");
}
