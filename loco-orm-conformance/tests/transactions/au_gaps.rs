//! Rows of unit AU (D209) triaged to a known gap (transactions); see GAPS-PP.
#![allow(non_snake_case)]
use loco_orm::Graph;
use loco_orm_conformance::ar::assoc::nq::{NqFullAuthor, NqOwnedBook};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_then_retry_save_on_new_record_with_autosave_association(
) {
    // transactions_test.rb:385: `author.books << book` on a new author keeps the pending target across a
    // rolled-back `save!`; the second `save!` writes it. The graph is the in-memory author (D264).
    let cx = Cx::new(&["authors", "author_addresses", "books"]).await;
    let tx = cx.tx().await;
    let book = NqOwnedBook::new().create().on(&tx).await.unwrap();
    let graph = Graph::create(NqFullAuthor::new().set(NqFullAuthor::name, "DHH"))
        .has_many(NqFullAuthor::books, Graph::of(&book));
    tx.transaction(async |sp| {
        graph.save_ref().on(sp).await?;
        sp.set_rollback_only();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    graph.save_ref().on(&tx).await.unwrap();
    let reloaded = book.reload().on(&tx).await.unwrap();
    let author = reloaded
        .related(NqOwnedBook::author)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L396", &author);
}
