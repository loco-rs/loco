//! `adapter_test.rb` `inspect_does_not_show_secrets` (D3607): Rails' connection `inspect` names the
//! adapter, its environment and role, never the configuration. A `Db`'s `Debug` is its dialect and
//! pool counters: the pattern is anchored at both ends, so no URL, user or password can be in it.
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn adapter__test_inspect_does_not_show_secrets() {
    let cx = Cx::new(&[]).await;
    check_match(
        "L369",
        &format!("{:?}", cx.db()),
        r"\ADb \{ dialect: (Sqlite|Postgres), pool: [^@/]*, \.\. \}\z",
    );
}
