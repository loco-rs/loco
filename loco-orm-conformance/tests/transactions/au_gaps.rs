//! Rows of unit AU (D209) triaged to a known gap (transactions); see GAPS-PP.
#![allow(non_snake_case)]
use loco_orm::Graph;
use loco_orm_conformance::ar::assoc::nq::{NqFullAuthor, NqOwnedBook};
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_then_retry_save_on_new_record_with_autosave_association(
) {
    // transactions_test.rb:385: `author.books << book` on a new author, `author.transaction { author.save!;
    // raise Rollback }`, then `author.save!` again: the graph survives the rolled-back save (`save_ref`).
    let cx = Cx::new(&["authors", "books"]).await;
    let tx = cx.tx().await;
    let book = NqOwnedBook::new().create(&tx).await.unwrap();
    let graph = Graph::create(NqFullAuthor::new().name("DHH")).has_many(NqFullAuthor::books, book.clone());
    let _block = tx
        .transaction::<_, _, loco_orm::Error>(async |sp| {
            graph.save_ref(sp).await?;
            sp.set_rollback_only();
            Ok(())
        })
        .await;
    graph.save_ref(&tx).await.unwrap();
    let book = book.reload(&tx).await.unwrap();
    check("L396", &book.related(NqOwnedBook::author).first(&tx).await.unwrap());
}
