// inner_join_association_test.rb:153 `Author.joins(:posts).select("authors.*")`, then no author has a `@posts` instance variable. A join
// loads nothing: its rows have no accessor for the association, which only `includes`/`eager_load` rows have (D4000).
use loco_orm::prelude::*;
use loco_orm_conformance::ar::ep::EpAuthor;

async fn joined(db: &Db) -> Result<usize> {
    let authors = EpAuthor::query()
        .joins(EpAuthor::posts_with_extension)
        .all()
        .on(db)
        .await?;
    Ok(authors[0].posts_with_extension().len())
}

fn main() {}
// probe-expects: E0599
