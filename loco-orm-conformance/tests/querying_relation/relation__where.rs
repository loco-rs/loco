//! `relation/where_test.rb` (unit R4, D175). Rails compares two `to_sql` texts; the port reads
//! the text of the typed spelling with `Query::to_sql_inline` (literals written in place).

use loco_orm_conformance::ar::assoc::{Author, Comment, Post};
use loco_orm_conformance::ar::kq::{KqBook, KqOrder};
use loco_orm_conformance::models::{Binary, CpkBook};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Sql;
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
    use loco_orm_conformance::ar::assoc::t3;
    let author = t3::Author::find(Id::new(1)).on(&tx).await.unwrap();
    let q = t3::Post::filter(t3::Post::author.is(&author).unwrap());
    check("L185", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__where__test_belongs_to_nil_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.where(author_id: nil)`, then `Post.where(author: nil)`.
    let by_column = Post::filter(Post::author_id.is_null());
    check("L189#0", &by_column.to_sql_inline(tx.dialect()));
    let by_association = Post::filter(Post::author.is_null().unwrap());
    check("L189#0", &by_association.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__where__test_belongs_to_array_value_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.where(author_id: [1, 2])`, then `Post.where(author: [1, 2])`, whose members are records here.
    let by_column = Post::filter(Post::author_id.in_list([Id::new(1), Id::new(2)]));
    check("L193#0", &by_column.to_sql_inline(tx.dialect()));
    let one = Author::find(Id::new(1)).on(&tx).await.unwrap();
    let two = Author::find(Id::new(2)).on(&tx).await.unwrap();
    let by_association = Post::filter(Post::author.is_any([&one, &two]).unwrap());
    check("L193#0", &by_association.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__where__test_belongs_to_nested_relation_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = || Author::filter(Author::id.in_list([Id::new(1), Id::new(2)]));
    // `Post.where(author_id: authors)`, then `Post.where(author: authors)`.
    let by_column = Post::filter(Post::author_id.in_query(authors().select(Author::id)));
    check("L200#0", &by_column.to_sql_inline(tx.dialect()));
    let by_association = Post::filter(Post::author.in_query(authors()).unwrap());
    check("L200#0", &by_association.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__where__test_belongs_to_nested_where() {
    use loco_orm_conformance::ar::assoc::r4::{R4Comment, R4Post};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.where(comments: { parent: parent }).joins(:comments)`, `parent.id = 1`.
    let parent = R4Comment::find(Id::new(1)).on(&tx).await.unwrap();
    let q = R4Post::query()
        .joins(R4Post::comments)
        .filter(R4Comment::parent.is(&parent).unwrap());
    check("L210", &q.to_sql_inline(tx.dialect()));
}

mod poly {
    use super::*;
    use loco_orm_conformance::ar::assoc::r4::*;
    use loco_orm_conformance::fixtures::{cars, treasures};

    type Of = R4PriceEstimateEstimateOf;
    type OfRecord = R4PriceEstimateEstimateOfRecord;

    const fn treasure(id: i64) -> Id<R4Treasure> {
        Id::new(id)
    }

    const fn hidden(id: i64) -> Id<R4HiddenTreasure> {
        Id::new(id)
    }

    /// What `PriceEstimate.all.sort_by(&:id).map(&:estimate_of)` yields, as records.
    async fn of_records(q: Query<R4PriceEstimate>, db: &impl Executor) -> serde_json::Value {
        let rows = q
            .order(R4PriceEstimate::id.asc())
            .includes(R4PriceEstimate::estimate_of)
            .all()
            .on(db)
            .await
            .unwrap();
        rows.iter()
            .map(|r| match r.estimate_of() {
                OfRecord::R4Treasure(t) => t.ser(),
                OfRecord::R4HiddenTreasure(t) => t.ser(),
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

    /// `HiddenTreasure` is a subclass of `Treasure`: its polymorphic name is `Treasure`.
    #[tokio::test]
    async fn relation__where__test_polymorphic_sti_shallow_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let q = R4PriceEstimate::filter(R4PriceEstimate::estimate_of.eq(hidden(1)));
        check("L318", &q.to_sql_inline(tx.dialect()));
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_nested_array_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let q = R4PriceEstimate::filter(
            R4PriceEstimate::estimate_of.any_of([Of::from(treasure(1)), Of::from(hidden(2))]),
        );
        check("L280", &q.to_sql_inline(tx.dialect()));
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_nested_relation_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let treasures = R4Treasure::filter(R4Treasure::id.in_list([treasure(1), treasure(2)]))
            .select(R4Treasure::id);
        let q = R4PriceEstimate::filter(
            R4PriceEstimate::estimate_of.in_query::<R4Treasure, _, _>(treasures),
        );
        check("L308", &q.to_sql_inline(tx.dialect()));
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_nested_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Treasure.where(price_estimates: { thing: thing }).joins(:price_estimates)`, `thing.id = 1`.
        let q = R4Treasure::query()
            .joins(R4Treasure::price_estimates_of_thing)
            .filter(R4PriceEstimateOfThing::thing.eq(Id::<R4Post>::new(1)));
        check("L328", &q.to_sql_inline(tx.dialect()));
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_sti_nested_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let q = R4Treasure::query()
            .joins(R4Treasure::price_estimates_of_thing)
            .filter(R4PriceEstimateOfThing::estimate_of.eq(hidden(1)));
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
        // The two columns of the reference as two conditions, negated together.
        let sapphire = || {
            R4PriceEstimateColumns::estimate_of_type.eq("Treasure")
                & R4PriceEstimateColumns::estimate_of_id.eq(treasures::SAPPHIRE)
        };
        let estimates = |ids| R4PriceEstimate::filter(R4PriceEstimate::id.in_list::<Vec<_>>(ids));
        check("L250", &of_records(R4PriceEstimate::query(), &tx).await);
        let actual = R4PriceEstimateColumns::filter(!sapphire());
        let actual = actual.pluck(R4PriceEstimateColumns::id).on(&tx).await;
        let only = R4PriceEstimateColumns::filter(sapphire());
        let only = only.pluck(R4PriceEstimateColumns::id).on(&tx).await;
        check("L256", &of_records(estimates(actual.unwrap()), &tx).await);
        check("L257", &of_records(estimates(only.unwrap()), &tx).await);
    }

    #[tokio::test]
    async fn relation__where__test_polymorphic_nested_array_where_not() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let diamond = Of::from(treasure(treasures::DIAMOND));
        let honda = Of::from(Id::<R4Car>::new(cars::HONDA));
        let q = R4PriceEstimate::filter(!R4PriceEstimate::estimate_of.any_of([diamond, honda]));
        let rows = q.order(R4PriceEstimate::id.asc()).all().on(&tx).await;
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
        let rows = q.order(R4PriceEstimate::id.asc()).all().on(&tx).await;
        check("L301", &rows);
    }

    #[tokio::test]
    async fn relation__where__test_where_not_association_as_nand() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let treasure = R4Treasure::new()
            .set(R4Treasure::name, "my_treasure")
            .create()
            .on(&tx)
            .await
            .unwrap();
        R4PriceEstimate::new()
            .set(R4PriceEstimate::estimate_of, treasure.id)
            .set(R4PriceEstimate::price, 2)
            .set(R4PriceEstimate::currency, "USD")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let actual = R4Treasure::query()
            .joins(R4Treasure::price_estimates)
            .filter(!(R4PriceEstimate::price.eq(2) & R4PriceEstimate::currency.eq("USD")))
            .order(R4Treasure::id.asc())
            .all()
            .on(&tx)
            .await;
        check("L268", &actual);
    }
}

mod rows {
    use super::*;
    use loco_orm_conformance::ar::assoc::r4::*;
    use loco_orm_conformance::ar::assoc::t3::Topic;

    #[tokio::test]
    async fn relation__where__test_where_with_through_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Author.joins(:comments).where(comments: comments(:greetings))`.
        let greetings = loco_orm_conformance::fixtures::comments::GREETINGS;
        let by_comment = R4Author::query()
            .joins(R4Author::comments)
            .filter(R4Comment::id.eq(Id::new(greetings)))
            .all()
            .on(&tx)
            .await;
        check("L33", &relation("Author", &by_comment));
        // `Author.joins(:categories).where(categories: categories(:technology))`.
        let technology = loco_orm_conformance::fixtures::categories::TECHNOLOGY;
        let by_category = R4Author::query()
            .joins(R4Author::categories)
            .filter(R4Category::id.eq(Id::new(technology)))
            .all()
            .on(&tx)
            .await;
        check("L34", &relation("Author", &by_category));
    }

    // A row that was `na(R04)` (unit XN, D3302): the key given as text is cast before the call.
    #[tokio::test]
    async fn relation__where__test_type_casting_nested_joins() {
        use loco_orm_conformance::ar::assoc::t3;
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Comment.joins(post: :author).where(authors: { id: "2-foo" })`
        let id = Id::<t3::Author>::new(loco_orm::types::cast::integer("2-foo").unwrap());
        let found = t3::Comment::query()
            .joins(t3::Comment::post)
            .joins(t3::Post::author)
            .filter(t3::Author::id.eq(id))
            .order(t3::Comment::id)
            .all()
            .on(&tx)
            .await;
        check("L29", &relation("Comment", &found));
    }

    #[tokio::test]
    async fn relation__where__test_where_with_tuple_syntax() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = Topic::find(Id::new(loco_orm_conformance::fixtures::topics::FIRST))
            .on(&tx)
            .await
            .unwrap();
        let third = Topic::find(Id::new(loco_orm_conformance::fixtures::topics::THIRD))
            .on(&tx)
            .await
            .unwrap();
        // `Topic.where([:id] => [[first.id]])`: a one-column key is the plain column.
        let one = Topic::filter(Topic::id.in_list([first.id]))
            .all()
            .on(&tx)
            .await;
        check("L106", &relation("Topic", &one));
        let key = (Topic::title, Topic::author_name);
        let conditions = [
            (
                first.title.clone().unwrap(),
                first.author_name.clone().unwrap(),
            ),
            (
                third.title.clone().unwrap(),
                third.author_name.clone().unwrap(),
            ),
        ];
        let both = Topic::filter(key.in_list(conditions))
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await;
        check("L107", &both);
    }

    #[tokio::test]
    async fn relation__where__test_where_copies_bind_params() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = loco_orm_conformance::fixtures::authors::DAVID;
        let author = R4Author::find(Id::new(david)).on(&tx).await.unwrap();
        // `author.posts.where("posts.id != 1")`, then `Post.where(id: posts)`.
        let posts = author
            .related(R4Author::posts)
            .filter(R4Post::id.ne(Id::new(1)));
        let joined = R4Post::filter(R4Post::id.in_query(posts.select(R4Post::id)))
            .order(R4Post::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L56", &i64::try_from(joined.len()).unwrap());
        for post in &joined {
            let author = post.related(R4Post::author).first().on(&tx).await;
            check("L59", &author.unwrap());
            check("L60", &post.id.get());
        }
    }

    #[tokio::test]
    async fn relation__where__test_where_copies_bind_params_in_the_right_order() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = loco_orm_conformance::fixtures::authors::DAVID;
        let author = R4Author::find(Id::new(david)).on(&tx).await.unwrap();
        let posts = || {
            author
                .related(R4Author::posts)
                .filter(!R4Post::id.eq(Id::new(1)))
        };
        let first = posts()
            .order(R4Post::id.asc())
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let joined = R4Post::filter(
            R4Post::id.in_query(posts().select(R4Post::id)) & R4Post::title.eq(first.title.clone()),
        )
        .all()
        .on(&tx)
        .await;
        check("L69", &joined);
    }

    #[tokio::test]
    async fn relation__where__test_where_copies_arel_bind_params() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let designer = R4CakeDesigner::new().create().on(&tx).await.unwrap();
        let chef = R4Chef::new()
            .set(R4Chef::employable, designer.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
        // `CakeDesigner.joins(:chef).where(chefs: { id: chef.id })`: the designers of that chef.
        let designers = R4CakeDesigner::query()
            .joins(R4CakeDesigner::chef)
            .filter(R4Chef::id.eq(chef.id))
            .select(R4CakeDesigner::id);
        let chefs = R4Chef::filter(R4Chef::employable.in_query::<R4CakeDesigner, _, _>(designers))
            .all()
            .on(&tx)
            .await;
        check("L79", &chefs);
    }

    #[tokio::test]
    async fn relation__where__test_belongs_to_nested_where_with_relation() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = loco_orm_conformance::fixtures::authors::DAVID;
        // `Author.where(posts: { author_id: Author.where(id: author.id) }).joins(:posts)`.
        let actual =
            R4Author::query()
                .joins(R4Author::posts)
                .filter(R4Post::author_id.in_query(
                    R4Author::filter(R4Author::id.eq(Id::new(david))).select(R4Author::id),
                ))
                .all()
                .on(&tx)
                .await;
        check("L219", &actual);
    }

    #[tokio::test]
    async fn relation__where__test_where_with_table_name_and_empty_array() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let n = R4Post::filter(R4Post::id.in_list(Vec::<Id<R4Post>>::new()))
            .count()
            .on(&tx)
            .await;
        check("L389", &n);
    }

    #[tokio::test]
    async fn relation__where__test_invert_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = loco_orm_conformance::fixtures::authors::DAVID;
        let author = R4Author::find(Id::new(david)).on(&tx).await.unwrap();
        let posts = author
            .related(R4Author::posts)
            .filter(!R4Post::id.eq(Id::new(1)));
        let first = posts
            .invert_where()
            .order(R4Post::id.asc())
            .first()
            .on(&tx)
            .await;
        check("L526", &first.map(|p| p.map(|p| *p.id.get())));
    }

    #[tokio::test]
    async fn relation__where__test_nested_conditional_on_enum() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = R4Post::query()
            .order(R4Post::id.asc())
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        R4LabelledComment::new()
            .set(R4LabelledComment::label, R4Label::Default)
            .set(R4LabelledComment::post_id, post.id)
            .set(R4LabelledComment::body, "Nice weather today")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let rows = R4Post::query()
            .joins(R4Post::labelled_comments)
            .filter(
                R4LabelledComment::label.eq(R4Label::Default)
                    & R4LabelledComment::body.eq("Nice weather today"),
            )
            .all()
            .on(&tx)
            .await;
        check("L532", &rows);
    }

    use loco_orm_conformance::models::Essay;

    fn modest_proposal(rows: &loco_orm::Result<Option<Essay>>) -> serde_json::Value {
        rows.ser()
    }

    use loco_orm_conformance::ar::assoc::ag::{AgAuthor, AgEssay};

    /// `authors(:david)`, whose essays keep their writer by name (`belongs_to :writer, primary_key: :name,
    /// polymorphic: true`).
    async fn david(tx: &impl Executor) -> AgAuthor {
        let id = Id::new(loco_orm_conformance::fixtures::authors::DAVID);
        AgAuthor::find(id).on(tx).await.unwrap()
    }

    /// `Author.where(id: author.id)`.
    fn only(author: &AgAuthor) -> Query<AgAuthor> {
        AgAuthor::filter(AgAuthor::id.eq(author.id))
    }

    #[tokio::test]
    async fn relation__where__test_where_on_association_with_custom_primary_key() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let author = david(&tx).await;
        let essay = AgEssay::filter(AgEssay::writer.eq(&author))
            .first()
            .on(&tx)
            .await;
        check("L447", &essay);
    }

    #[tokio::test]
    async fn relation__where__test_where_on_association_with_custom_primary_key_with_relation() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let author = david(&tx).await;
        let names = only(&author).select(AgAuthor::name);
        let essay = AgEssay::filter(AgEssay::writer.in_query::<AgAuthor, _, _>(names))
            .first()
            .on(&tx)
            .await;
        check("L454", &essay);
    }

    #[tokio::test]
    async fn relation__where__test_where_on_association_with_relation_performs_subselect_not_two_queries(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `author = authors(:david)` is the first statement, then the one-statement block.
        let (rows, sql) = Box::pin(capture(async {
            let author = david(&tx).await;
            let names = only(&author).select(AgAuthor::name);
            AgEssay::filter(AgEssay::writer.in_query::<AgAuthor, _, _>(names))
                .all()
                .on(&tx)
                .await
        }))
        .await;
        rows.unwrap();
        // The lookup of the author, then one statement.
        check("L460/1:assert_equal", &(sql.statements.len() - 1));
        // The columns of a typed reference are listed type first, so the text is compared on the plain columns.
        use loco_orm_conformance::models::Essay;
        let (rows, sql) = Box::pin(capture(async {
            let author = david(&tx).await;
            let names = only(&author).select(AgAuthor::name);
            Essay::filter(Essay::writer_type.eq("Author") & Essay::writer_id.in_query(names))
                .all()
                .on(&tx)
                .await
        }))
        .await;
        rows.unwrap();
        check_sql("L460", &sql);
    }

    #[tokio::test]
    async fn relation__where__test_where_on_association_with_custom_primary_key_with_array_of_base()
    {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let author = david(&tx).await;
        // `Essay.where(writer: [author])`.
        let essay = AgEssay::filter(AgEssay::writer.any_of([&author]))
            .first()
            .on(&tx)
            .await;
        check("L469", &essay);
    }

    #[tokio::test]
    async fn relation__where__test_where_on_association_with_custom_primary_key_with_array_of_ids()
    {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let essay = Essay::filter(Essay::writer_id.in_list(["David"]))
            .first()
            .on(&tx)
            .await;
        check("L475", &modest_proposal(&essay));
    }

    #[tokio::test]
    async fn relation__where__test_where_with_relation_on_has_many_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let modest = loco_orm_conformance::fixtures::essays::DAVID_MODEST_PROPOSAL;
        // `Author.where(essays: Essay.where(id: essay.id))`: `has_many :essays, primary_key: :name, as: :writer`.
        let essays = AgEssay::filter(AgEssay::id.eq(Id::new(modest)));
        let author = AgAuthor::filter(AgAuthor::essays.in_query(essays).unwrap())
            .first()
            .on(&tx)
            .await;
        check("L482", &author);
    }

    #[tokio::test]
    async fn relation__where__test_where_with_relation_on_has_one_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = loco_orm_conformance::fixtures::authors::DAVID;
        // `AuthorAddress.where(author: Author.where(id: author.id))`, the `has_one :author`.
        let authors = R4Author::filter(R4Author::id.eq(Id::new(david)));
        let address = R4AuthorAddress::filter(R4AuthorAddress::author.in_query(authors).unwrap())
            .first()
            .on(&tx)
            .await;
        check("L488", &address);
    }

    #[tokio::test]
    async fn relation__where__test_where_on_association_with_select_relation() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Essay.where(author: Author.where(name: "David").select(:name)).take`: `belongs_to :author, primary_key: :name`.
        let names = AgAuthor::filter(AgAuthor::name.eq("David")).select(AgAuthor::name);
        let essay = AgEssay::filter(AgEssay::author.in_query(names).unwrap())
            .take()
            .on(&tx)
            .await;
        check("L493", &essay);
    }

    #[tokio::test]
    async fn relation__where__test_where_on_association_with_collection_polymorphic_relation() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Treasure.where(name: [..], price_estimates: PriceEstimate.all)`.
        let estimates = R4Treasure::price_estimates.in_query(R4PriceEstimate::query());
        let rows = R4Treasure::filter(
            R4Treasure::name.in_list(["diamond", "emerald"]) & estimates.unwrap(),
        )
        .order(R4Treasure::id.asc())
        .all()
        .on(&tx)
        .await;
        check("L498", &relation("Treasure", &rows));
    }

    #[tokio::test]
    async fn relation__where__test_where_with_tuple_syntax_referencing_another_table() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let mary = loco_orm_conformance::fixtures::categorizations::MARY_THINKING_GENERAL;
        let categorization = R4Categorization::find(Id::new(mary)).on(&tx).await.unwrap();
        let author = R4Author::find(categorization.author_id.unwrap())
            .on(&tx)
            .await
            .unwrap();
        // `[:category_id, "authors.name"] => [[category_id, author.name]]` over `joins(:author)`.
        let key = (R4Categorization::category_id, R4Author::name);
        let rows = R4Categorization::query()
            .joins(R4Categorization::author)
            .filter(key.in_list([(categorization.category_id.unwrap(), author.name.clone())]))
            .all()
            .on(&tx)
            .await;
        check("L169", &relation("Categorization", &rows));
    }
}

/// `Cpk::Book.create!(id: [a, b])`.
async fn book(tx: &impl loco_orm::Primary, key: (i32, i32), title: Option<&str>) -> CpkBook {
    let new = CpkBook::new()
        .set(CpkBook::author_id, key.0)
        .set(CpkBook::id, key.1);
    match title {
        Some(title) => new
            .set(CpkBook::title, title)
            .create()
            .on(tx)
            .await
            .unwrap(),
        None => new.create().on(tx).await.unwrap(),
    }
}

#[tokio::test]
async fn relation__where__test_where_with_tuple_syntax_on_composite_models() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    book(&tx, (1, 2), None).await;
    book(&tx, (3, 4), None).await;
    // `Cpk::Book.where([:author_id, :id] => [[1, 2]])`.
    let one = CpkBook::query().filter_keys([(1, 2)]).all().on(&tx).await;
    check("L114", &relation("Cpk::Book", &one));
    // `where(Cpk::Book.primary_key => [[1, 2], [3, 4]]).sort`.
    let mut both = CpkBook::query()
        .filter_keys([(1, 2), (3, 4)])
        .all()
        .on(&tx)
        .await
        .unwrap();
    both.sort_by_key(CpkBook::key);
    check("L115", &both);
    // `assert_empty Cpk::Book.where([:author_id, :id] => [[1, 4], [3, 2]])`.
    let (none, sql) = capture(CpkBook::query().filter_keys([(1, 4), (3, 2)]).all().on(&tx)).await;
    check("L116/0:assert", &none.map(|rows| rows.is_empty()));
    check_relation_sql("L116", &sql);
}

#[tokio::test]
async fn relation__where__test_where_with_tuple_syntax_and_regular_syntax_combined() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    book(&tx, (1, 2), Some("The Alchemist")).await;
    book(&tx, (3, 4), Some("The Alchemist")).await;
    let sorted = |mut rows: Vec<CpkBook>| {
        rows.sort_by_key(CpkBook::key);
        rows
    };
    // `Cpk::Book.where(title: "The Alchemist")`.
    let titled = CpkBook::filter(CpkBook::title.eq("The Alchemist"))
        .all()
        .on(&tx)
        .await
        .map(sorted);
    check("L137", &titled);
    // `.where(title: "The Alchemist", [:author_id, :id] => [[1, 2], [3, 4]])`.
    let (pairs, sql) = capture(
        CpkBook::filter(CpkBook::title.eq("The Alchemist"))
            .filter_keys([(1, 2), (3, 4)])
            .all()
            .on(&tx),
    )
    .await;
    check("L138", &pairs.map(sorted));
    check_sql("L138", &sql);
    // `.where(title: "The Alchemist", [:author_id, :id] => [[3, 4]])`.
    let (single, sql) = capture(
        CpkBook::filter(CpkBook::title.eq("The Alchemist"))
            .filter_keys([(3, 4)])
            .all()
            .on(&tx),
    )
    .await;
    check("L139", &relation("Cpk::Book", &single));
    check_sql("L139", &sql);
}

#[tokio::test]
async fn relation__where__test_where_with_tuple_syntax_and_association_syntax_combined() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `order = Cpk::Order.create!(id: [1, 2])`; `order.books.create!(id: [3, 4])`.
    let order = KqOrder::new()
        .set(KqOrder::shop_id, Some(1))
        .set(KqOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    order
        .assoc(KqOrder::books)
        .create(KqBook::new().set(KqBook::author_id, 3).set(KqBook::id, 4))
        .on(&tx)
        .await
        .unwrap();
    // `where(order: order)` is the composite foreign key `(shop_id, order_id)` of the order.
    let tuple = || (KqBook::shop_id, KqBook::order_id).in_list([(1, 2)]);
    // `Cpk::Book.where([:shop_id, :order_id] => [[1, 2]], order: order)`.
    let rows = KqBook::filter(tuple())
        .filter(KqBook::order.is(&order).unwrap())
        .all()
        .on(&tx)
        .await;
    check("L146", &relation("Cpk::Book", &rows));
    // The same with the arguments reversed.
    let (rows, sql) = capture(
        KqBook::filter(KqBook::order.is(&order).unwrap())
            .filter(tuple())
            .all()
            .on(&tx),
    )
    .await;
    check("L147", &relation("Cpk::Book", &rows));
    check_sql("L147", &sql);
}

#[tokio::test]
async fn relation__where__test_with_tuple_syntax_and_large_values_list() {
    // Rails skips it on SQLite ("Expression tree is too large"); on PostgreSQL the recorded value is the
    // `to_sql` text of 1500 alternated keys. The port renders the same query with `to_sql_inline` and
    // compares it through the equivalence-aware text path (`check_relation_sql`).
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let keys: Vec<(i32, i32)> = (0..1500).map(|_| (1, 2)).collect();
    let text = CpkBook::query()
        .filter_keys(keys)
        .to_sql_inline(cx.db().dialect())
        .unwrap_or_else(|e| panic!("to_sql_inline: {e}"));
    let sql = Sql {
        statements: vec![text],
        binds: vec![Vec::new()],
    };
    check_relation_sql("L154", &sql);
}

#[tokio::test]
async fn relation__where__test_where_with_nil_cpk_association() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `order = Cpk::Order.create!(id: [1, 2])`; `book = order.books.create!(id: [3, 4])`.
    let order = KqOrder::new()
        .set(KqOrder::shop_id, Some(1))
        .set(KqOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = order
        .assoc(KqOrder::books)
        .create(KqBook::new().set(KqBook::author_id, 3).set(KqBook::id, 4))
        .on(&tx)
        .await
        .unwrap();
    // `assert_includes Cpk::Book.where(order: order), book`.
    let (rows, sql) = capture(
        KqBook::filter(KqBook::order.is(&order).unwrap())
            .all()
            .on(&tx),
    )
    .await;
    check_relation_sql("L175", &sql);
    check("L175/1:assert", &rows.map(|rows| rows.contains(&book)));
    // `book.update!(order: nil)`, then `assert_includes Cpk::Book.where(order: nil), book`.
    let book = book.assoc(KqBook::order).clear().on(&tx).await.unwrap();
    let (rows, sql) = capture(
        KqBook::filter(KqBook::order.is_null().unwrap())
            .all()
            .on(&tx),
    )
    .await;
    check_relation_sql("L178", &sql);
    check("L178/1:assert", &rows.map(|rows| rows.contains(&book)));
}

#[tokio::test]
async fn relation__where__test_rewhere_on_root() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.rewhere(title: ..)`: `rewhere` on a relation with no condition is a `where`.
    let first = Post::query()
        .rewhere(Post::title.eq("Welcome to the weblog"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L92", &first);
}

#[tokio::test]
async fn relation__where__test_where_with_emoji_for_binary_column() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    Binary::new()
        .set(Binary::data, "🥦".as_bytes().to_vec())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let sql =
        Binary::filter(Binary::data.in_list(["🥦", "🍦"].map(|text| text.as_bytes().to_vec())))
            .to_sql_inline(tx.dialect())
            .unwrap();
    check("L439", &sql.to_lowercase().contains("f09fa5a6"));
    check("L440", &sql.to_lowercase().contains("f09f8da6"));
}
