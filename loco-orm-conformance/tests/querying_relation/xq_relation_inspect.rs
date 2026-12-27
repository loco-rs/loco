//! `relations_test.rb` inspect / `pretty_print` rows (D3602): `Query::inspect`,
//! `Query::pretty_print` and `inspect::relation` for records already loaded. Rails builds each
//! row as its own class, so the rows are read through the `posts` family (`AnyPost`): a
//! `SpecialPost` row reads `#<SpecialPost id: 2, ..>`.
use loco_orm::inspect;
use loco_orm_conformance::ar::assoc::t3::Post;
use loco_orm_conformance::ar::assoc::xq::AnyPost;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts"];

/// How many of the statements match `pattern` (the helper's own `assert_operator`).
fn matching(sql: &Sql, pattern: &str) -> usize {
    let re = regex::Regex::new(pattern).unwrap_or_else(|e| panic!("bad pattern {pattern}: {e}"));
    sql.statements.iter().filter(|s| re.is_match(s)).count()
}

/// `assert_queries_match(pattern) { .. }`: the statements match, one of them (`assert_operator`).
#[track_caller]
fn queries_match(key: &str, sql: &Sql, pattern: &str) {
    check_match(key, &sql.statements.join("\n"), pattern);
    check(&format!("{key}/1:assert_operator"), &matching(sql, pattern));
}

#[tokio::test]
async fn relations__test_relations_show_the_records_in_inspect() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let shown = AnyPost::inspect_query(Post::query().limit(2))
        .on(&tx)
        .await
        .unwrap();
    check("L2169", &shown);
}

#[tokio::test]
async fn relations__test_relations_limit_the_records_in_inspect_at_10() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let shown = AnyPost::inspect_query(Post::query().limit(11))
        .on(&tx)
        .await
        .unwrap();
    check("L2174", &shown);
}

#[tokio::test]
async fn relations__test_relations_don_t_load_all_records_in_inspect() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (shown, sql) = capture(Post::query().inspect().on(&tx)).await;
    shown.unwrap();
    queries_match("L2178", &sql, "LIMIT|ROWNUM <=|FETCH FIRST");
}

#[tokio::test]
async fn relations__test_loading_query_is_annotated_in_inspect() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (shown, sql) = capture(Post::query().inspect().on(&tx)).await;
    shown.unwrap();
    queries_match("L2184", &sql, r"/\* loading for inspect \*/");
}

#[tokio::test]
async fn relations__test_already_loaded_relations_don_t_perform_a_new_query_in_inspect() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `relation.to_a`: the records are loaded; the loaded relation is the `Vec`.
    let loaded = Post::query().limit(2).all().on(&tx).await.unwrap();
    // `inspect::relation` writes the records of one model; a family's rows go through the text it is made with.
    let (shown, sql) = capture(async {
        let records: Vec<AnyPost> = loaded
            .iter()
            .cloned()
            .map(|p| AnyPost::from_base(p).unwrap())
            .collect();
        inspect::relation_text(records.iter().map(AnyPost::inspect).collect())
    })
    .await;
    check("L2195/0:assert_equal", &shown);
    check("L2195/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_relations_limit_the_records_in_pretty_print_at_10() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let out = AnyPost::pretty_print_query(Post::query().limit(11))
        .on(&tx)
        .await
        .unwrap();
    let records = regex::Regex::new(r"#<\w*Post:").unwrap();
    check("L2204", &records.find_iter(&out).count());
    check("L2205", &out.ends_with("\"...\"]\n"));
}

#[tokio::test]
async fn relations__test_relations_don_t_load_all_records_in_pretty_print() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (out, sql) = capture(Post::query().pretty_print().on(&tx)).await;
    out.unwrap();
    queries_match("L2209", &sql, "LIMIT|ROWNUM <=|FETCH FIRST");
}

#[tokio::test]
async fn relations__test_loading_query_is_annotated_in_pretty_print() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (out, sql) = capture(Post::query().pretty_print().on(&tx)).await;
    out.unwrap();
    queries_match("L2215", &sql, r"/\* loading for pp \*/");
}

#[tokio::test]
async fn relations__test_already_loaded_relations_don_t_perform_a_new_query_in_pretty_print() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let loaded = Post::query().limit(2).all().on(&tx).await.unwrap();
    let (_out, sql) = capture(async { inspect::relation_pretty_print(&loaded) }).await;
    check("L2224/1:assert_equal", &sql.statements.len());
}
