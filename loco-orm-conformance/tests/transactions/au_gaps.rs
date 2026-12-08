//! Rows of unit AU (D209) triaged to a known gap (transactions); see GAPS-PP.
#![allow(non_snake_case)]
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_then_retry_save_on_new_record_with_autosave_association(
) {
    // transactions_test.rb:385: an in-memory `Author` keeps its pending `books <<` target across a rolled-back `save!` and a second `save!` writes it; `Graph::save_ref` (D264) now keeps the graph across a rolled-back save; the open step is attaching the stored `book` to the new author's graph (a stored record is not an `IntoChild` shape: try `Graph::of(&book)`), models `NqFullAuthor`/`NqOwnedBook` in `ar/assoc/nq.rs`, oracle key L396.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}
