//! `scoping/relation_scoping_test.rb` rows reopened in the sprint (XL, D3115): `scoping(all_queries: true)` as a
//! [`Scoped`](loco_orm::Scoped) made with `scoping_all_queries`, and the string `reverse_order` / joins rows.
#![allow(non_snake_case)]

use loco_orm::raw::condition;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture;

#[model(table_name = "authors")]
pub struct XAuthor {
    pub id: Id<XAuthor>,
    pub name: String,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
}

#[model(table_name = "posts")]
#[has_many(comments: XComment, foreign_key = post_id)]
pub struct XPost {
    pub id: Id<XPost>,
    pub title: String,
}

#[model(table_name = "comments")]
pub struct XComment {
    pub id: Id<XComment>,
    pub post_id: Id<XPost>,
    pub body: String,
    pub author_id: Option<i64>,
}

/// `Developer` with the columns Rails' `developers` table lists (no `first_name`).
#[model(table_name = "developers")]
pub struct DevPlain {
    pub id: Id<DevPlain>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}

const FIXTURES: &[&str] = &["authors", "author_addresses", "posts", "comments"];

/// The statement of `sql` that starts with `verb`.
fn statement<'a>(sql: &'a loco_orm_conformance::sql::Sql, verb: &str) -> &'a str {
    sql.statements
        .iter()
        .find(|s| s.trim_start().to_uppercase().starts_with(verb))
        .unwrap_or_else(|| panic!("no {verb} statement in {:?}", sql.statements))
}

/// What follows `WHERE`: Rails' pattern asks about the condition, not about the column list `select *` hides.
fn conditions(sql: &str) -> &str {
    sql.split_once(" WHERE ")
        .map_or("", |(_, rest)| rest)
        .split(" RETURNING ")
        .next()
        .unwrap_or("")
}

async fn organization(tx: &Transaction<'_>) {
    XAuthor::query()
        .limit(5)
        .change()
        .set(XAuthor::organization_id, Some("1".to_owned()))
        .update_all()
        .on(tx)
        .await
        .unwrap();
}

fn in_organization() -> Query<XAuthor> {
    XAuthor::filter(XAuthor::organization_id.eq("1"))
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoping_applies_to_update_with_all_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    organization(&tx).await;
    let dev = in_organization().first().on(&tx).await.unwrap().unwrap();
    let plain = in_organization().scoping();
    let _ = plain;
    let (_, sql) = capture(dev.change().set(XAuthor::name, "Eileen").update().on(&tx)).await;
    check_match(
        "L369",
        conditions(statement(&sql, "UPDATE")),
        "organization_id",
    );
    let all = in_organization().scoping_all_queries();
    let (_, sql) = capture(
        dev.change()
            .set(XAuthor::name, "Not Eileen")
            .within(&all)
            .update()
            .on(&tx),
    )
    .await;
    check_match(
        "L374",
        conditions(statement(&sql, "UPDATE")),
        "organization_id",
    );
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoping_applies_to_delete_with_all_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    organization(&tx).await;
    let dev1 = in_organization()
        .order(XAuthor::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let dev2 = in_organization()
        .order(XAuthor::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let plain = in_organization().scoping();
    let (_, sql) = capture(plain.delete(&dev1).on(&tx)).await;
    check_match(
        "L386",
        conditions(statement(&sql, "DELETE")),
        "organization_id",
    );
    let all = in_organization().scoping_all_queries();
    let (_, sql) = capture(all.delete(&dev2).on(&tx)).await;
    check_match(
        "L391",
        conditions(statement(&sql, "DELETE")),
        "organization_id",
    );
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoping_applies_to_reload_with_all_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    organization(&tx).await;
    let dev = in_organization().first().on(&tx).await.unwrap().unwrap();
    let plain = in_organization().scoping();
    let (_, sql) = capture(plain.reload(&dev).on(&tx)).await;
    check_match(
        "L402",
        conditions(statement(&sql, "SELECT")),
        "organization_id",
    );
    let all = in_organization().scoping_all_queries();
    let (_, sql) = capture(all.reload(&dev).on(&tx)).await;
    check_match(
        "L407",
        conditions(statement(&sql, "SELECT")),
        "organization_id",
    );
}

#[tokio::test]
async fn scoping__relation_scoping__test_nested_scoping_applies_with_all_queries_set() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    organization(&tx).await;
    let all = in_organization().scoping_all_queries();
    let (_, sql) = capture(all.all().first().on(&tx)).await;
    check_match(
        "L416",
        conditions(statement(&sql, "SELECT")),
        "organization_id",
    );
    let nested = all.scoping(XAuthor::filter(XAuthor::owned_essay_id.is_null()));
    let (_, sql) = capture(nested.all().first().on(&tx)).await;
    check_match(
        "L420",
        conditions(statement(&sql, "SELECT")),
        "organization_id",
    );
    check_match(
        "L421",
        conditions(statement(&sql, "SELECT")),
        "owned_essay_id",
    );
    let (_, sql) = capture(all.all().first().on(&tx)).await;
    check_match(
        "L425",
        conditions(statement(&sql, "SELECT")),
        "organization_id",
    );
    check_match(
        "L426",
        conditions(statement(&sql, "SELECT")),
        "owned_essay_id",
    );
}

#[tokio::test]
async fn scoping__relation_scoping__test_raises_error_if_all_queries_is_set_to_false_while_nested()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    organization(&tx).await;
    let all = in_organization().scoping_all_queries();
    let (_, sql) = capture(all.all().first().on(&tx)).await;
    check_match(
        "L435",
        conditions(statement(&sql, "SELECT")),
        "organization_id",
    );
    let nested = all.scoping_with(in_organization(), false).map(|_| ());
    check_err("L437", &nested);
    check(
        "L441",
        &match nested {
            Err(loco_orm::Error::Configuration(message)) => Some(message),
            _ => None,
        },
    );
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoping_applies_to_all_queries_on_has_many_when_set() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = XPost::find(1).on(&tx).await.unwrap();
    welcome
        .related(XPost::comments)
        .change()
        .set(XComment::author_id, Some(1))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let plain = XComment::filter(XComment::author_id.eq(1)).scoping();
    let (_, sql) = capture(plain.apply(welcome.related(XPost::comments)).all().on(&tx)).await;
    check_match("L583", conditions(statement(&sql, "SELECT")), "author_id");
    let all = XComment::filter(XComment::author_id.eq(1)).scoping_all_queries();
    let (_, sql) = capture(all.apply(welcome.related(XPost::comments)).all().on(&tx)).await;
    check_match("L587", conditions(statement(&sql, "SELECT")), "author_id");
    let (_, sql) = capture(welcome.related(XPost::comments).all().on(&tx)).await;
    check_match("L591", conditions(statement(&sql, "SELECT")), "author_id");
}

// ---- string `reverse_order` and joins ---------------------------------------------------------------------------

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_joins() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let scope = Developer::query()
        .joins_sql("JOIN developers_projects ON id = developer_id")
        .scoping();
    let found = scope
        .all()
        .filter(condition("developers_projects.project_id = 2"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ids: Vec<i64> = found.iter().map(|d| d.id.into_inner()).collect();
    check_held("L209", &["assert_includes"], ids.contains(&1));
    check_held("L210", &["refute_includes"], !ids.contains(&2));
    check("L211", &found.len());
}

/// A relation of developers as Rails records it: `last_name` is the column the generated model calls `first_name`.
fn developers(rows: &[Developer]) -> serde_json::Value {
    let records = rows.iter().map(|developer| {
        let mut row = loco_orm_conformance::ser::record(developer);
        if let Some(attributes) = row["attributes"].as_object_mut()
            && let Some(name) = attributes.remove("first_name")
        {
            attributes.insert("last_name".into(), name);
        }
        row
    });
    serde_json::json!({ "__relation": "Developer", "records": records.collect::<Vec<_>>() })
}

#[tokio::test]
async fn scoping__relation_scoping__test_reverse_order() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let ordered = Developer::query()
        .order(raw_expr::<i64>("id DESC"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut expected = ordered.clone();
    expected.reverse();
    let reversed = Developer::query()
        .order(raw_expr::<i64>("id DESC"))
        .reverse_order()
        .all()
        .on(&tx)
        .await
        .unwrap();
    let same = expected == reversed;
    check("L42", &same.then(|| developers(&reversed)));
}

#[tokio::test]
async fn scoping__relation_scoping__test_reverse_order_with_arel_attributes_and_strings() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let mut expected = Developer::query()
        .order(raw_expr::<i64>("id DESC"))
        .order(raw_expr::<String>("name DESC"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    expected.reverse();
    let reversed = Developer::query()
        .order(raw_expr::<i64>("id DESC"))
        .order(Developer::name.desc())
        .reverse_order()
        .all()
        .on(&tx)
        .await
        .unwrap();
    let same = expected == reversed;
    check("L63", &same.then(|| developers(&reversed)));
}

#[tokio::test]
async fn scoping__relation_scoping__test_double_reverse_order_produces_original_order() {
    let cx = Cx::new(&["developers"]).await;
    let q = DevPlain::query()
        .order(raw_expr::<String>("name DESC"))
        .reverse_order()
        .reverse_order();
    loco_orm_conformance::oracle::check_relation_sql(
        "L67",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}
