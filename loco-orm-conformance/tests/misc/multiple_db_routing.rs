//! `multiple_db_test.rb` rows about which connection a class resolves to (D3320). A model that
//! declares its database (`#[model(database = "arunit2")]`, Rails `establish_connection` on the class)
//! is routed by [`Model::routed`]; the connection objects Rails compares are pools here
//! ([`Routed::pool_id`]), and `StatementInvalid#connection_pool` is `Error::connection_pool`.
use loco_orm::raw;
use loco_orm::{Base, Registry, Scope, ShardKey};
use loco_orm_conformance::oracle::{check_err, check_held};
use loco_orm_conformance::prelude::*;

const PRIMARY: Base = Base("ActiveRecord::Base");

/// `Entrant`: no database declared, so the primary one.
#[model(table_name = "entrants")]
pub struct MdEntrant {
    pub id: Id<MdEntrant>,
    pub name: String,
}

/// `Bird`: no database declared either.
#[model(table_name = "birds")]
pub struct MdBird {
    pub id: Id<MdBird>,
    pub name: String,
}

/// `Course < ARUnit2Model`: `establish_connection :arunit2`.
#[model(table_name = "courses", database = "arunit2")]
pub struct MdCourse {
    pub id: Id<MdCourse>,
    pub name: String,
}

fn registry(cx: &Cx) -> Registry {
    Registry::new()
        .connect(PRIMARY, ShardKey::DEFAULT, cx.db().clone())
        .connect(Base("arunit2"), ShardKey::DEFAULT, cx.db2().clone())
}

fn pool<M: Model>(registry: &Registry) -> u64 {
    M::routed(registry, &Scope::new())
        .expect("the model's database is registered")
        .pool_id()
}

#[tokio::test]
async fn multiple_db__test_connected() {
    let cx = Cx::with_second(&[]).await;
    let registry = registry(&cx);
    let scope = Scope::new();
    check_held(
        "L18",
        &["refute_nil"],
        MdEntrant::routed(&registry, &scope).is_ok(),
    );
    check_held(
        "L19",
        &["refute_nil"],
        MdCourse::routed(&registry, &scope).is_ok(),
    );
}

#[tokio::test]
async fn multiple_db__test_proper_connection() {
    let cx = Cx::with_second(&[]).await;
    let registry = registry(&cx);
    check_held(
        "L23",
        &["refute_equal"],
        pool::<MdEntrant>(&registry) != pool::<MdCourse>(&registry),
    );
    // `retrieve_connection` is the pool the class already leases from: a second route is the same pool.
    check_held(
        "L24",
        &["assert_equal"],
        pool::<MdEntrant>(&registry) == pool::<MdEntrant>(&registry),
    );
    check_held(
        "L25",
        &["assert_equal"],
        pool::<MdCourse>(&registry) == pool::<MdCourse>(&registry),
    );
    // `ActiveRecord::Base.lease_connection` is the primary database's.
    let base = registry.route(PRIMARY, &Scope::new()).unwrap().pool_id();
    check_held(
        "L26",
        &["assert_equal"],
        base == pool::<MdEntrant>(&registry),
    );
}

#[tokio::test]
async fn multiple_db__test_swapping_the_connection() {
    let cx = Cx::with_second(&[]).await;
    // `Course.connection_specification_name = "ActiveRecord::Base"`: a model's database name is a constant, and
    // which pool the name stands for is the registry's to say, so the swap is made there.
    let swapped = registry(&cx).connect(Base("arunit2"), ShardKey::DEFAULT, cx.db().clone());
    check_held(
        "L31",
        &["assert_equal"],
        pool::<MdEntrant>(&swapped) == pool::<MdCourse>(&swapped),
    );
}

#[tokio::test]
async fn multiple_db__test_connection() {
    let cx = Cx::with_second(&[]).await;
    let registry = registry(&cx);
    check_held(
        "L95",
        &["assert_same"],
        pool::<MdEntrant>(&registry) == pool::<MdBird>(&registry),
    );
    check_held(
        "L96",
        &["refute_same"],
        pool::<MdEntrant>(&registry) != pool::<MdCourse>(&registry),
    );
}

#[tokio::test]
async fn multiple_db__test_exception_contains_connection_pool() {
    let cx = Cx::with_second(&[]).await;
    let registry = registry(&cx);
    let routed = MdCourse::routed(&registry, &Scope::new()).unwrap();
    // `Course.where(wrong_column: "wrong").first!`: a column the table does not have can only be named as SQL.
    let result = MdCourse::query()
        .filter(raw::condition("wrong_column = 'wrong'"))
        .first()
        .on(&routed)
        .await;
    check_err("L114", &result);
    check_held(
        "L118",
        &["assert_equal"],
        result
            .as_ref()
            .err()
            .and_then(loco_orm::Error::connection_pool)
            == Some(routed.pool_id()),
    );
}

#[tokio::test]
async fn multiple_db__test_exception_contains_correct_pool() {
    let cx = Cx::with_second(&[]).await;
    let registry = registry(&cx);
    let course = MdCourse::routed(&registry, &Scope::new()).unwrap();
    let entrant = MdEntrant::routed(&registry, &Scope::new()).unwrap();
    check_held(
        "L125",
        &["refute_equal"],
        course.pool_id() != entrant.pool_id(),
    );
    // Each database lacks the other's table in Rails; here both hold the whole schema, so a table
    // that exists in one database only stands in for it.
    raw::execute("CREATE TABLE md_primary_only (id INTEGER)")
        .run()
        .on(entrant.db())
        .await
        .unwrap();
    raw::execute("CREATE TABLE md_second_only (id INTEGER)")
        .run()
        .on(course.db())
        .await
        .unwrap();
    let course_error = raw::query::<(i64,)>("SELECT * FROM md_primary_only")
        .all()
        .on(course.db())
        .await;
    check_err("L127", &course_error);
    check_held(
        "L131",
        &["assert_equal"],
        course_error
            .as_ref()
            .err()
            .and_then(loco_orm::Error::connection_pool)
            == Some(course.pool_id()),
    );
    let entrant_error = raw::query::<(i64,)>("SELECT * FROM md_second_only")
        .all()
        .on(entrant.db())
        .await;
    check_err("L133", &entrant_error);
    check_held(
        "L137",
        &["assert_equal"],
        entrant_error
            .as_ref()
            .err()
            .and_then(loco_orm::Error::connection_pool)
            == Some(entrant.pool_id()),
    );
    raw::execute("DROP TABLE md_primary_only")
        .run()
        .on(entrant.db())
        .await
        .unwrap();
    raw::execute("DROP TABLE md_second_only")
        .run()
        .on(course.db())
        .await
        .unwrap();
}

// ---- `associations_test.rb`: a polymorphic preload across two databases ----------------------------

/// `Dog`: the primary database's `dogs`.
#[model(table_name = "dogs")]
pub struct MdDog {
    pub id: Id<MdDog>,
}

/// `OtherDog < ARUnit2Model`: a table named `dogs` in the second database.
#[model(table_name = "dogs", database = "arunit2")]
pub struct MdOtherDog {
    pub id: Id<MdOtherDog>,
}

/// `Comment`: `belongs_to :origin, polymorphic: true`.
#[model(table_name = "comments")]
pub struct MdComment {
    pub id: Id<MdComment>,
    pub post_id: i64,
    pub body: String,
    #[polymorphic(MdDog = "Dog", MdOtherDog = "OtherDog")]
    pub origin: Option<MdCommentOrigin>,
}

#[tokio::test]
async fn associations__test_multi_database_polymorphic_preload_with_same_table_name() {
    let cx = Cx::with_second(&[]).await;
    raw::execute("INSERT INTO dogs (id) VALUES (1)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    raw::execute("INSERT INTO dogs (id) VALUES (1)")
        .run()
        .on(cx.db2())
        .await
        .unwrap();
    for (id, body, kind) in [(1, "greetings", "Dog"), (2, "more greetings", "OtherDog")] {
        raw::execute(&format!(
            "INSERT INTO comments (id, post_id, body, origin_type, origin_id) VALUES ({id}, 1, '{body}', '{kind}', 1)"
        ))
        .run().on(cx.db())
        .await
        .unwrap();
    }
    let routed = cx.db().routed_by(registry(&cx));
    // Both `Dog` and `OtherDog` are backed by a table named `dogs`, stored in different databases, so
    // they are two statements, not one batch: count what each database was sent.
    let sent = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for db in [cx.db(), cx.db2()] {
        let sent = std::sync::Arc::clone(&sent);
        db.on_statement(move |event| {
            // Rails' comments are in memory: only the reads of the targets are counted.
            if event.sql().contains("dogs") {
                sent.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        });
    }
    let comments = MdComment::query()
        .includes(MdComment::origin)
        .all()
        .on(&routed)
        .await
        .unwrap();
    let sent = sent.load(std::sync::atomic::Ordering::Relaxed);
    check("L1282", &(comments.len() == 2).then_some(sent));
}
