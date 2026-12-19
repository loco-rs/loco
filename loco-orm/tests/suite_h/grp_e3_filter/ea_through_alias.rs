//! Unit EA (D705): `related` over a `through` chain that reads a scoped table twice
//! (Rails `test_has_many_through_with_scope_should_respect_table_alias`): the scope of the
//! earlier read follows the alias. SQLite and Postgres (`ORM_PG_URL`). `querying.md` §421.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ea_ta_users")]
#[has_one(family_tree: FamilyTree, foreign_key = member_id, scope = |q| q.filter(FamilyTree::token.is_null()))]
#[has_one(family: Family, through = family_tree, source = family)]
#[has_many(family_members: User, through = family, source = members)]
pub struct User {
    pub id: Id<User>,
    pub token: Option<String>,
}

#[model(table_name = "ea_ta_families")]
#[has_many(family_trees: FamilyTree, foreign_key = family_id, scope = |q| q.filter(FamilyTree::token.is_null()))]
#[has_many(members: User, through = family_trees, source = member)]
pub struct Family {
    pub id: Id<Family>,
}

#[model(table_name = "ea_ta_trees")]
#[belongs_to(member: User, foreign_key = member_id)]
#[belongs_to(family: Family)]
pub struct FamilyTree {
    pub id: Id<FamilyTree>,
    pub family_id: Option<Id<Family>>,
    pub member_id: Option<Id<User>>,
    pub token: Option<String>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE ea_ta_users (id INTEGER PRIMARY KEY AUTOINCREMENT, token TEXT)",
    "CREATE TABLE ea_ta_families (id INTEGER PRIMARY KEY AUTOINCREMENT)",
    "CREATE TABLE ea_ta_trees (id INTEGER PRIMARY KEY AUTOINCREMENT, family_id INTEGER, member_id INTEGER, token TEXT)",
];
const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS ea_ta_trees",
    "DROP TABLE IF EXISTS ea_ta_families",
    "DROP TABLE IF EXISTS ea_ta_users",
    "CREATE TABLE ea_ta_users (id bigserial PRIMARY KEY, token text)",
    "CREATE TABLE ea_ta_families (id bigserial PRIMARY KEY)",
    "CREATE TABLE ea_ta_trees (id bigserial PRIMARY KEY, family_id bigint, member_id bigint, token text)",
];

async fn run(db: &Db, ddl: &[&str]) {
    for sql in ddl {
        raw::execute(sql).run().on(db).await.unwrap();
    }
    let a = User::new().create().on(db).await.unwrap();
    let b = User::new().create().on(db).await.unwrap();
    let c = User::new().create().on(db).await.unwrap();
    let fam = Family::new().create().on(db).await.unwrap();
    for (u, token) in [(&a, None), (&b, None), (&c, Some("x"))] {
        let mut t = FamilyTree::new()
            .set(FamilyTree::family_id, fam.id)
            .set(FamilyTree::member_id, u.id);
        if let Some(token) = token {
            t = t.set(FamilyTree::token, token);
        }
        t.create().on(db).await.unwrap();
    }
    let ids = a
        .related(User::family_members)
        .order(User::id)
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|u| u.id)
        .collect::<Vec<_>>();
    // `c`'s tree row carries a token: the scope drops it, on the owner's side and the member's.
    assert_eq!(ids, vec![a.id, b.id]);
}

#[test]
fn the_scope_of_the_aliased_read_follows_the_alias() {
    let user = User {
        id: Id::new(1),
        token: None,
    };
    for d in [loco_orm::Dialect::Sqlite, loco_orm::Dialect::Postgres] {
        let sql = user.related(User::family_members).to_sql(d).unwrap();
        assert!(sql.contains(r#""ea_ta_trees_1"."token" IS NULL"#), "{sql}");
        assert!(sql.contains(r#""ea_ta_trees"."token" IS NULL"#), "{sql}");
    }
}

#[tokio::test]
async fn sqlite() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(&db, &SQLITE_DDL).await;
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_test_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(&db, &POSTGRES_DDL).await;
}
