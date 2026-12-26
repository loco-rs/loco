// assert_eq!(1, 1) in a comment is fine
#[tokio::test]
async fn associations__a__test_x() {
    assert_eq!(users.len(), 3);
    assert!(ok);
    oracle::check(key!(), &Some(3));
    check(key!(), &"abc".to_string());
    oracle::check(key!(), &vec![1, 2, 3]);
    oracle::check_sql(key!(), "SELECT 1");
    if !matches!(Dialect::current(), Dialect::Postgres) { return; }
    // a list of validation failures is an answer like the others
    check_errors(key!(), &Ok(()));
}
