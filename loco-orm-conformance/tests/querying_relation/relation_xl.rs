//! `relation_test.rb` rows reopened in the sprint (XL).
#![allow(non_snake_case)]

use loco_orm::sql::raw_expr;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::bind;

/// `where!(title: ["foo", "bar", "hello"])`: `where_values_hash` records the list under the column name.
#[tokio::test]
async fn relation__test_where_values_hash_with_in_clause() {
    let _cx = Cx::new(&[]).await;
    let q = Post::query().filter(Post::title.in_list(["foo", "bar", "hello"]));
    let hash: serde_json::Map<String, serde_json::Value> = q
        .where_values_in()
        .into_iter()
        .map(|(name, binds)| {
            (
                name.to_owned(),
                serde_json::Value::Array(binds.iter().map(bind).collect()),
            )
        })
        .collect();
    check("L84", &serde_json::Value::Object(hash));
}

/// `Post.order("title ASC, comments_count DESC")`, `reverse_order!` twice: each term's direction flips, and flips back.
#[tokio::test]
async fn relation__mutation__test_reverse_order() {
    let _cx = Cx::new(&[]).await;
    let order = |q: &Query<Post>| -> Vec<String> {
        q.order_values(loco_orm::Dialect::Sqlite)
            .unwrap()
            .into_iter()
            .map(|t| t.replace("\"posts\".", "").replace('"', ""))
            .collect()
    };
    let q = Post::query().order(raw_expr::<String>("title ASC, comments_count DESC"));
    let flipped = q.reverse_order();
    check("L99", &order(&flipped).first().cloned());
    check("L100", &order(&flipped).last().cloned());
    let back = flipped.reverse_order();
    check("L104", &order(&back).first().cloned());
    check("L105", &order(&back).last().cloned());
}

// ---- scoping/named_scoping_test.rb: Enumerable delegation of a relation ------------------------------------------

mod named {
    use loco_orm_conformance::ar::assoc::r3::RTopic as Topic;
    use loco_orm_conformance::oracle::check_held;
    use loco_orm_conformance::prelude::*;
    use loco_orm_conformance::ser::Ser;
    use loco_orm_conformance::sql::capture;

    const FIXTURES: &[&str] = &["posts", "authors", "topics", "comments", "author_addresses"];

    struct Rel<'a, M>(&'a str, &'a [M]);

    impl<M: Ser> Ser for Rel<'_, M> {
        fn ser(&self) -> serde_json::Value {
            serde_json::json!({
                "__relation": self.0,
                "records": self.1.iter().map(Ser::ser).collect::<Vec<_>>(),
            })
        }
    }

    fn base() -> Query<Topic> {
        Topic::query().order(Topic::id.asc())
    }

    /// `Topic.all` is not empty and equals `Topic.base`, its array, its first row and its `map { |i| i }`.
    #[tokio::test]
    async fn scoping__named_scoping__test_implements_enumerable() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let all = base().all().on(&tx).await.unwrap();
        check_held("L16", &["refute_empty"], !all.is_empty());
        check("L18", &Rel("Topic", &base().all().on(&tx).await.unwrap()));
        check("L19", &base().all().on(&tx).await.unwrap());
        check("L20", &base().first().on(&tx).await.unwrap());
        let mapped = base().all().on(&tx).await.unwrap();
        check("L21", &mapped.into_iter().collect::<Vec<_>>());
    }

    /// `topics.any? { true }` loads the relation once and asks the block of each row: one statement.
    #[tokio::test]
    async fn scoping__named_scoping__test_any_should_call_proxy_found_if_using_a_block() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (_, sql) = Box::pin(capture(async {
            base().all().on(&tx).await.unwrap().iter().any(|_| true)
        }))
        .await;
        check("L248", &sql.statements.len());
    }

    /// `topics.many? { true }`: one statement, the count of the rows the block accepts.
    #[tokio::test]
    async fn scoping__named_scoping__test_many_should_call_proxy_found_if_using_a_block() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (_, sql) = Box::pin(capture(async {
            base()
                .all()
                .on(&tx)
                .await
                .unwrap()
                .iter()
                .filter(|_| true)
                .count()
                > 1
        }))
        .await;
        check("L278", &sql.statements.len());
    }

    /// `Topic.base.to_a.find_all(&:approved)` is the rows `select(&:approved)` keeps.
    #[tokio::test]
    async fn scoping__named_scoping__test_find_all_should_behave_like_select() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = base().all().on(&tx).await.unwrap();
        let found: Vec<Topic> = rows
            .iter()
            .filter(|t| t.approved == Some(true))
            .cloned()
            .collect();
        check("L417", &found);
    }
}
