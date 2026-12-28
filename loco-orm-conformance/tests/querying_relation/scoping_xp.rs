//! `scoping/relation_scoping_test.rb` rows left at na(R03) (unit XP, D3507): the scope is a
//! [`Scoped`] value (D131); a raw `where` inside it is `raw::condition`, a `where("projects.id" =>
//! 2)` hash over an included table the typed condition on the joined column.

use loco_orm::raw::condition;
use loco_orm_conformance::ar::assoc::t3::Developer as TDeveloper;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::oracle::{check_held, check_match};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["developers", "projects", "developers_projects"];

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_include() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.includes(:projects).scoping { Developer.where("projects.id" => 2).to_a }`
    let scope = TDeveloper::query().includes(TDeveloper::projects).scoping();
    let scoped = scope
        .all()
        // The condition on its table turns the include into a join (D6100: as text).
        .filter(condition("projects.id = ?").bind(2_i64))
        .references(TDeveloper::projects)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let rows: Vec<_> = scoped
        .iter()
        .map(|d| loco_orm_conformance::ser::record::<TDeveloper>(d))
        .collect();
    loco_orm_conformance::oracle::check_member("L199", &rows);
    loco_orm_conformance::oracle::check_not_member("L200", &rows);
    check("L201", &i64::try_from(scoped.len()).unwrap());
}

#[tokio::test]
async fn scoping__relation_scoping__test_merge_options() {
    let cx = Cx::new(FIXTURES).await;
    // `Developer.where("salary = 80000").scoping { Developer.limit(10).scoping { Developer.all.to_sql } }`
    let outer = Developer::filter(condition("salary = 80000")).scoping();
    let inner = outer.scoping(Developer::query().limit(10));
    let sql = inner.all().to_sql_inline(cx.db().dialect()).unwrap();
    check_match("L455", &sql, &regex::escape("(salary = 80000)"));
    check_match(
        "L456",
        &sql,
        "LIMIT 10|ROWNUM <= 10|FETCH FIRST 10 ROWS ONLY",
    );
}
