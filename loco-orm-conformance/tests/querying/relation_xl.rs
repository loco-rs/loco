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
    let q = Post::query().order_by(raw_expr::<String>("title ASC, comments_count DESC"));
    let flipped = q.reverse_order();
    check("L99", &order(&flipped).first().cloned());
    check("L100", &order(&flipped).last().cloned());
    let back = flipped.reverse_order();
    check("L104", &order(&back).first().cloned());
    check("L105", &order(&back).last().cloned());
}
