//! An ordered read names the columns in the table's own order on PostgreSQL, so that a sort takes
//! the stored rows as they are; the values land in the right fields all the same.
use loco_orm::prelude::*;
use loco_orm::sql::raw_expr;
use loco_orm::{raw, Dialect};

use super::support::{run, statements, targets, Log};

#[model(table_name = "listed_authors")]
#[has_many(listed_posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

/// The keys and timestamps are not in the struct: `#[model]` puts them after its fields.
#[model(table_name = "listed_posts", timestamps)]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub body: String,
    pub subtitle: Option<String>,
}

#[model(table_name = "listed_pins")]
pub struct Pin {
    pub id: Id<Pin>,
    pub label: String,
    #[polymorphic(Post, Author)]
    pub target: PinTarget,
}

/// Each database, with the references first in both tables and `subtitle` added last.
async fn posts(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        let (id, time) = match db.dialect() {
            Dialect::Postgres => ("BIGSERIAL PRIMARY KEY", "TIMESTAMPTZ"),
            _ => ("INTEGER PRIMARY KEY", "TEXT"),
        };
        for ddl in [
            format!("CREATE TABLE listed_authors (id {id}, name TEXT NOT NULL)"),
            format!(
                "CREATE TABLE listed_posts (author_id BIGINT NOT NULL, id {id}, body TEXT NOT NULL, \
                 title TEXT NOT NULL, created_at {time} NOT NULL, updated_at {time} NOT NULL)"
            ),
            "ALTER TABLE listed_posts ADD COLUMN subtitle TEXT".to_owned(),
            format!(
                "CREATE TABLE listed_pins (target_type TEXT NOT NULL, target_id BIGINT NOT NULL, \
                 id {id}, label TEXT NOT NULL)"
            ),
        ] {
            run(&db, &ddl).await;
        }
        let author = Author::new()
            .set(Author::name, "Ann")
            .create()
            .on(&db)
            .await
            .unwrap();
        for title in ["b", "a"] {
            Post::new()
                .set(Post::author_id, author.id)
                .set(Post::title, title)
                .set(Post::body, format!("body of {title}"))
                .set(Post::subtitle, Some(format!("under {title}")))
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        out.push(db);
    }
    out
}

/// The columns a select lists, without quotes and table names.
fn columns(sql: &str) -> Vec<String> {
    let list = sql["SELECT ".len()..sql.find(" FROM").unwrap()].replace('"', "");
    list.split(", ")
        .map(|column| column.rsplit('.').next().unwrap().to_owned())
        .collect()
}

/// The columns of the last read of `table`.
fn listed(log: &Log, table: &str) -> Vec<String> {
    let from = format!("\"{table}\"");
    let mut sent = log.all().into_iter();
    let read = sent.rfind(|sql| sql.starts_with("SELECT") && sql.contains(&from));
    columns(&read.unwrap())
}

fn check(posts: &[Post]) {
    let titles: Vec<_> = posts.iter().map(|post| post.title.as_str()).collect();
    assert_eq!(titles, ["a", "b"]);
    for post in posts {
        assert_eq!(post.body, format!("body of {}", post.title));
        assert_eq!(post.subtitle, Some(format!("under {}", post.title)));
        assert_eq!(post.author_id.to_string(), "1");
        assert!(post.created_at <= post.updated_at);
    }
}

const TABLE: [&str; 7] = [
    "author_id",
    "id",
    "body",
    "title",
    "created_at",
    "updated_at",
    "subtitle",
];
const STRUCT: [&str; 7] = [
    "id",
    "title",
    "body",
    "subtitle",
    "author_id",
    "created_at",
    "updated_at",
];

#[tokio::test]
async fn an_ordered_read_lists_the_tables_order() {
    for db in posts("own_listed_order").await {
        let log = statements(&db);
        // The first answer tells the order.
        for _ in 0..3 {
            check(
                &Post::query()
                    .order(Post::title)
                    .all()
                    .on(&db)
                    .await
                    .unwrap(),
            );
        }
        let postgres = db.dialect() == Dialect::Postgres;
        assert_eq!(
            listed(&log, "listed_posts"),
            if postgres { TABLE } else { STRUCT }
        );

        let first = Post::query()
            .order(Post::title.desc())
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (first.title.as_str(), first.body.as_str()),
            ("b", "body of b")
        );
    }
}

/// The SQL log has no streamed reads: PostgreSQL is asked what it prepared.
#[tokio::test]
async fn a_streamed_read_does_too() {
    for db in posts("own_listed_stream").await {
        for _ in 0..2 {
            let query = Post::query().order(Post::title);
            let mut rows = query.stream().on(&db).await.unwrap();
            let mut found = Vec::new();
            while let Some(post) = rows.next().await.unwrap() {
                found.push(post);
            }
            check(&found);
        }
        if db.dialect() == Dialect::Postgres {
            let prepared = "SELECT statement FROM pg_prepared_statements \
                            WHERE statement LIKE 'SELECT \"listed_posts%' \
                            ORDER BY prepare_time DESC LIMIT 1";
            let sent = raw::query::<(String,)>(prepared).one().on(&db).await;
            assert_eq!(columns(&sent.unwrap().0), TABLE);
        }
    }
}

#[tokio::test]
async fn a_polymorphic_reference_declared_first() {
    for db in posts("own_listed_pins").await {
        let post = Post::query()
            .order(Post::title)
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        let author = Author::query().first().on(&db).await.unwrap().unwrap();
        Pin::new()
            .set(Pin::label, "p")
            .set(Pin::target, post.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        Pin::new()
            .set(Pin::label, "q")
            .set(Pin::target, author.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        let log = statements(&db);
        for _ in 0..2 {
            let pins = Pin::query().order(Pin::label).all().on(&db).await.unwrap();
            let found: Vec<_> = pins
                .iter()
                .map(|pin| (pin.label.as_str(), pin.target.clone()))
                .collect();
            assert_eq!(
                found,
                [
                    ("p", PinTarget::Post(post.id)),
                    ("q", PinTarget::Author(author.id))
                ]
            );
        }
        if db.dialect() == Dialect::Postgres {
            assert_eq!(
                listed(&log, "listed_pins"),
                ["target_type", "target_id", "id", "label"]
            );
        }
    }
}

/// `UNION` matches columns by position, and an order written as text may name a position.
#[tokio::test]
async fn a_list_whose_positions_count_stays() {
    for db in posts("own_listed_positions").await {
        check(
            &Post::query()
                .order(Post::title)
                .all()
                .on(&db)
                .await
                .unwrap(),
        );
        let log = statements(&db);
        check(
            &Post::query()
                .order(raw_expr::<String>("2"))
                .all()
                .on(&db)
                .await
                .unwrap(),
        );
        assert_eq!(listed(&log, "listed_posts"), STRUCT);

        let a = Post::query().filter(Post::title.eq("a"));
        let both = a
            .union(Post::query().filter(Post::title.eq("b")))
            .order(Post::title);
        check(&both.all().on(&db).await.unwrap());
        assert_eq!(listed(&log, "listed_posts")[..7], STRUCT);
    }
}

/// A table made anew in another order, behind the pool's back: slower at worst, never wrong.
#[tokio::test]
async fn a_table_changed_since_is_read_right() {
    for db in posts("own_listed_changed").await {
        for _ in 0..2 {
            check(
                &Post::query()
                    .order(Post::title)
                    .all()
                    .on(&db)
                    .await
                    .unwrap(),
            );
        }
        for ddl in [
            "CREATE TABLE listed_new AS SELECT title, updated_at, created_at, subtitle, id, body, \
             author_id FROM listed_posts",
            "DROP TABLE listed_posts",
            "ALTER TABLE listed_new RENAME TO listed_posts",
        ] {
            run(&db, ddl).await;
        }
        check(
            &Post::query()
                .order(Post::title)
                .all()
                .on(&db)
                .await
                .unwrap(),
        );
    }
}

fn trimmed(name: String) -> String {
    name.trim().to_lowercase()
}

#[model(table_name = "handles")]
pub struct Handle {
    pub id: Id<Handle>,
    #[column(normalize = trimmed)]
    pub name: String,
}

/// A changeset answers the value the update will write (Rails normalizes on assignment).
#[tokio::test]
async fn a_changeset_reads_the_normalized_value() {
    for options in targets("own_qb_handles").await {
        let db = Db::connect_with(options).await.unwrap();
        run(
            &db,
            "CREATE TABLE handles (id bigint PRIMARY KEY, name text NOT NULL)",
        )
        .await;
        run(&db, "INSERT INTO handles VALUES (1, 'ann')").await;
        let handle = Handle::query().sole().on(&db).await.unwrap();
        let change = handle.clone().change().set(Handle::name, " Bob ");
        assert_eq!(change.attribute(Handle::name).as_deref(), Some("bob"));
        let kept = change.clone().clear_change(Handle::name);
        assert_eq!(kept.attribute(Handle::name).as_deref(), Some("bob"));
        let forced = handle.change().will_change(Handle::name);
        let forced = forced.set(Handle::name, " ANN ");
        let (was, now) = forced.attribute_change(Handle::name).unwrap();
        assert_eq!((was.as_deref(), now.as_deref()), (Some("ann"), Some("ann")));
        let saved = change.update().on(&db).await.unwrap();
        assert_eq!(saved.name, "bob");
    }
}
