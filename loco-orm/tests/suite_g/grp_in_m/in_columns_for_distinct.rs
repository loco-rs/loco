//! D785: Rails' PostgreSQL `columns_for_distinct`, and its output running as a `SELECT DISTINCT`.

use loco_orm::raw::quoting::columns_for_distinct as cfd;

#[test]
fn rails_cases() {
    assert_eq!(cfd("posts.id", &[]), "posts.id");
    assert_eq!(
        cfd("posts.id", &["posts.created_at desc"]),
        "posts.created_at AS alias_0, posts.id"
    );
    assert_eq!(
        cfd("posts.id", &["posts.created_at desc", "posts.position asc"]),
        "posts.created_at AS alias_0, posts.position AS alias_1, posts.id"
    );
    let case = "CASE WHEN author.is_active THEN UPPER(author.name) ELSE UPPER(author.email) END";
    assert_eq!(
        cfd("posts.id", &[case]),
        format!("{case} AS alias_0, posts.id")
    );
    assert_eq!(
        cfd("posts.id", &["posts.created_at desc", "", "   "]),
        "posts.created_at AS alias_0, posts.id"
    );
    for o in [
        "posts.updater_id desc nulls first",
        "posts.updater_id desc nulls last",
        "posts.updater_id",
        "posts.updater_id nulls last",
        "posts.updater_id NULLS   FIRST",
    ] {
        assert_eq!(
            cfd("posts.title", &[o]),
            "posts.updater_id AS alias_0, posts.title",
            "{o}"
        );
    }
    // word boundary: a column merely starting with "desc" is kept.
    assert_eq!(
        cfd("t.id", &["t.x description"]),
        "t.x description AS alias_0, t.id"
    );
}

#[tokio::test]
async fn runs_on_both_dialects() {
    use loco_orm::{raw, Db};
    let mut urls = vec!["sqlite::memory:".to_string()];
    if let Ok(u) = crate::common::pg_url() {
        urls.push(u);
    }
    for url in urls {
        let db = Db::connect(&url).await.unwrap();
        raw::execute("DROP TABLE IF EXISTS cfd_posts")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("CREATE TABLE cfd_posts (id integer, created_at integer)")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("INSERT INTO cfd_posts VALUES (1, 5), (2, 3), (2, 3)")
            .run()
            .on(&db)
            .await
            .unwrap();
        let sql = format!(
            "SELECT DISTINCT {} FROM cfd_posts ORDER BY created_at DESC",
            cfd("id", &["created_at desc"])
        );
        let n = raw::execute(&sql).run().on(&db).await;
        assert!(n.is_ok(), "{url}: {n:?}");
        raw::execute("DROP TABLE cfd_posts")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
}
