/* assert!(x) inside a block comment */
#[tokio::test]
async fn arel__x__test_a() {
    let users = User::all(&db).await;
    oracle::check(key!(), &users.len());
    oracle::check(key!("second", 2), &users.iter().map(|u| u.name.clone()).collect::<Vec<_>>());
    check_errors(key!(), &user.validate());
    oracle::check_err(key!(), &User::find(&db, 99).await);
    oracle::check_sql(key!(), &Post::query().filter(post::TITLE.eq("x")));
    if rails_skipped() || known_gap(Dialect::Sqlite, "g") { return; }
    s.change_table("trades", |t| t.check("price_check", "price > 0"));
}
