//! `relation/where_test.rb` (unit R4, D175). Rails compares two `to_sql` texts; the port reads
//! the text of the typed spelling with `Query::to_sql_inline` (literals written in place).

use loco_orm_conformance::ar::assoc::{Author, Comment, Post};
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;
use serde_json::json;

const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "categories",
    "categorizations",
    "cars",
    "treasures",
    "price_estimates",
    "binaries",
    "edges",
    "essays",
    "posts",
    "comments",
    "topics",
];

fn relation<T: Ser>(class: &str, rows: &loco_orm::Result<Vec<T>>) -> serde_json::Value {
    json!({ "__relation": class, "records": rows.ser() })
}

#[tokio::test]
async fn relation__where__test_belongs_to_shallow_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `author.id = 1; Post.where(author: author)`: the author's key on `author_id`.
    let q = Post::filter(Post::author_id.eq(Id::new(1)));
    check("L185", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__where__test_belongs_to_nil_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Post::filter(Post::author_id.is_null());
    check("L189", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__where__test_belongs_to_array_value_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Post::filter(Post::author_id.in_list([Id::new(1), Id::new(2)]));
    check("L193", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__where__test_belongs_to_nested_relation_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.where(author: Author.where(id: [1, 2]))`: the author keys as a subselect.
    let authors = Author::filter(Author::id.in_list([Id::new(1), Id::new(2)])).select(Author::id);
    let q = Post::filter(Post::author_id.in_query(authors));
    check("L200", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__where__test_belongs_to_nested_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.where(comments: { parent: parent }).joins(:comments)`, `parent.id = 1`.
    let q = Post::query()
        .join(Post::comments)
        .filter(Comment::parent_id.eq(1));
    check("L210", &q.to_sql_inline(tx.dialect()));
}

mod poly {
    use super::*;
    use loco_orm_conformance::ar::assoc::r4::*;
    use loco_orm_conformance::fixtures::{cars, treasures};

    type Of = R4PriceEstimateEstimateOf;
    type OfRecord = R4PriceEstimateEstimateOfRecord;

    fn treasure(id: i64) -> Id<R4Treasure> {
        Id::new(id)
    }

    /// What `PriceEstimate.all.sort_by(&:id).map(&:estimate_of)` yields, as records.
    async fn of_records(q: Query<R4PriceEstimate>, db: &impl Executor) -> serde_json::Value {
        let rows = q
            .order_by(R4PriceEstimate::id.asc())
            .with(R4PriceEstimate::estimate_of)
            .all(db)
            .await
            .unwrap();
        rows.iter()
            .map(|r| match r.estimate_of() {
                OfRecord::R4Treasure(t) => t.ser(),
                OfRecord::R4Car(c) => c.ser(),
            })
            .collect()
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_shallow_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let q = R4PriceEstimate::filter(R4PriceEstimate::estimate_of.eq(treasure(1)));
        check("L229", &q.to_sql_inline(tx.dialect()));
    }

    /// `HiddenTreasure` is the `treasures` table: its polymorphic name is `Treasure`.
    #[tokio::test]
    async fn relation__where__test_polymorphic_sti_shallow_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let q = R4PriceEstimate::filter(R4PriceEstimate::estimate_of.eq(treasure(1)));
        check("L318", &q.to_sql_inline(tx.dialect()));
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_nested_array_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let q = R4PriceEstimate::filter(R4PriceEstimate::estimate_of.any_of([treasure(1), treasure(2)]));
        check("L280", &q.to_sql_inline(tx.dialect()));
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_nested_relation_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let treasures = R4Treasure::filter(R4Treasure::id.in_list([treasure(1), treasure(2)])).select(R4Treasure::id);
        let q = R4PriceEstimate::filter(R4PriceEstimate::estimate_of.in_query::<R4Treasure, _, _>(treasures));
        check("L308", &q.to_sql_inline(tx.dialect()));
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_nested_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Treasure.where(price_estimates: { thing: thing }).joins(:price_estimates)`, `thing.id = 1`.
        let q = R4Treasure::query()
            .join(R4Treasure::price_estimates_of_thing)
            .filter(R4PriceEstimateOfThing::thing.eq(Id::<R4Post>::new(1)));
        check("L328", &q.to_sql_inline(tx.dialect()));
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_sti_nested_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let q = R4Treasure::query()
            .join(R4Treasure::price_estimates_of_thing)
            .filter(R4PriceEstimateOfThing::estimate_of.eq(treasure(1)));
        check("L338", &q.to_sql_inline(tx.dialect()));
    }

    #[tokio::test]
    async fn relation__where__test_where_not_polymorphic_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let sapphire = treasure(treasures::SAPPHIRE);
        check("L236", &of_records(R4PriceEstimate::query(), &tx).await);
        let actual = R4PriceEstimate::filter(!R4PriceEstimate::estimate_of.eq(sapphire));
        let only = R4PriceEstimate::filter(R4PriceEstimate::estimate_of.eq(sapphire));
        check("L242", &of_records(actual, &tx).await);
        check("L243", &of_records(only, &tx).await);
    }

    #[tokio::test]
    async fn relation__where__test_where_not_polymorphic_id_and_type_as_nand() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // The hash spelling of the same pair: both columns negated together.
        let sapphire = treasure(treasures::SAPPHIRE);
        check("L250", &of_records(R4PriceEstimate::query(), &tx).await);
        let actual = R4PriceEstimate::filter(!R4PriceEstimate::estimate_of.eq(sapphire));
        let only = R4PriceEstimate::filter(R4PriceEstimate::estimate_of.eq(sapphire));
        check("L256", &of_records(actual, &tx).await);
        check("L257", &of_records(only, &tx).await);
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_nested_array_where_not() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let diamond = Of::from(treasure(treasures::DIAMOND));
        let honda = Of::from(Id::<R4Car>::new(cars::HONDA));
        let q = R4PriceEstimate::filter(!R4PriceEstimate::estimate_of.any_of([diamond, honda]));
        let rows = q.order_by(R4PriceEstimate::id.asc()).all(&tx).await;
        check("L290", &rows);
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_array_where_multiple_types() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let refs = [
            Of::from(treasure(treasures::DIAMOND)),
            Of::from(treasure(treasures::SAPPHIRE)),
            Of::from(Id::<R4Car>::new(cars::HONDA)),
        ];
        let q = R4PriceEstimate::filter(R4PriceEstimate::estimate_of.any_of(refs));
        let rows = q.order_by(R4PriceEstimate::id.asc()).all(&tx).await;
        check("L301", &rows);
    }

    #[tokio::test]
    async fn relation__where__test_where_not_association_as_nand() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let treasure = R4Treasure::new().name("my_treasure").create(&tx).await.unwrap();
        R4PriceEstimate::new().estimate_of(treasure.id).price(2).currency("USD").create(&tx).await.unwrap();
        let actual = R4Treasure::query()
            .join(R4Treasure::price_estimates)
            .filter(!(R4PriceEstimate::price.eq(2) & R4PriceEstimate::currency.eq("USD")))
            .order_by(R4Treasure::id.asc())
            .all(&tx)
            .await;
        check("L268", &actual);
    }
}
