//! `scoping/default_scoping_test.rb` (D109).
//!
//! A default scope is a typed function named in `#[model(default_scope = f)]`
//! (`src/ar/assoc/d1.rs`); `unscoped()` and `unscope(..)` take it off again. Rails reads a
//! relation as a value; here that is the rows it loads, and the recorded SQL of a captured
//! statement stands for a `assert_match(/mentor_id/, sql)`.

use loco_orm::__private::Model;
use loco_orm::Clause;
use loco_orm::NewRow as _;
use loco_orm_conformance::ar::assoc::d1::{
    BySalary, BySalaryScopes as _, CalledDavid, CalledDavidCond, CalledJamis, MentorAllQueries,
    MentorScoped, MixedScopes, ModulePoorJamis, MultiplePoorJamis, NamedDeveloper,
    NamedDeveloperScopes as _, NilableFirm, PoorJamis, ViaNamedScope,
};
use loco_orm_conformance::ar::assoc::t3::{Comment as StiComment, Post as StiPost};
use loco_orm_conformance::ar::sc::{
    CommentWithDefaultScopeReferencesAssociation as RefComment, DeveloperWithIncludes,
    PostWithCommentWithDefaultScopeReferencesAssociation as RefPost, ScAuditLog, ScComment,
    SpecialPostWithDefaultScope, ThreadsafeDeveloper, DEFAULT_SCOPE_DELAY,
};
use loco_orm_conformance::models::{Developer, Mentor};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

/// `fixtures :developers, :posts, :comments` (`default_scoping_test.rb:14`); the rows ported
/// here read developers only.
const FIXTURES: &[&str] = &["developers"];

/// `rows.collect(&:name)` for a relation whose order the test does not fix: by key, as the
/// database returns them.
macro_rules! names {
    ($rows:expr) => {{
        let mut rows = $rows;
        rows.sort_by_key(|d| d.id);
        rows.into_iter().map(|d| d.name).collect::<Vec<_>>()
    }};
}

/// `rows.collect(&:name)`, in the order they came.
macro_rules! names_as_read {
    ($rows:expr) => {
        $rows.into_iter().map(|d| d.name).collect::<Vec<_>>()
    };
}

/// The class of an Arel node, as the oracle records it.
struct ArelClass(&'static str);
impl loco_orm_conformance::ser::Ser for ArelClass {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": self.0 })
    }
}

/// The conditions the `WHERE` of `sql` joins with `AND`.
fn conditions(sql: &str) -> Vec<&str> {
    sql.split_once(" WHERE ")
        .map(|(_, w)| w.split(" AND ").collect())
        .unwrap_or_default()
}

/// `rows.collect(&:name).sort`.
macro_rules! sorted_names {
    ($rows:expr) => {{
        let mut v = $rows.into_iter().map(|d| d.name).collect::<Vec<_>>();
        v.sort();
        v
    }};
}

/// `rows.collect { |dev| [dev.name, dev.id] }`, in the given order.
macro_rules! pairs {
    ($rows:expr) => {
        $rows
            .into_iter()
            .map(|d| (d.name, d.id.into_inner()))
            .collect::<Vec<_>>()
    };
}

/// A statement as Rails sends it. loco-orm reads a written row back whole
/// (`RETURNING "id", "name", ..`) where Rails asks for the key, sends no `RETURNING` on an
/// update, and names the columns of a select that Rails writes `"t".*`; everything the
/// assertions look at (the conditions) is untouched.
fn rails_form(statement: &str) -> String {
    let s = statement.trim();
    let head = s.find(" RETURNING ").map_or(s, |i| &s[..i]);
    let head = &head.replace(" ORDER BY \"developers\".\"id\" ASC LIMIT", " LIMIT");
    if s.starts_with("INSERT") {
        format!("{head} RETURNING \"id\"")
    } else if s.starts_with("SELECT") {
        let from = head.find(" FROM ").unwrap();
        format!("SELECT \"developers\".*{}", &head[from..])
    } else {
        head.to_owned()
    }
}

/// The two sides of a Rails `assert_equal` that the oracle records once (it keeps the second
/// argument): the first is computed too, and a difference fails the test before the oracle
/// compares the recorded side.
#[track_caller]
fn same_as_rails_other_side<T: PartialEq + std::fmt::Debug>(other: &T, recorded_side: &T) {
    if other != recorded_side {
        panic!("the two sides of the Rails assertion differ: {other:?} vs {recorded_side:?}");
    }
}

/// A relation as the oracle records it: its class and the rows it loads.
struct Rel<'a, M>(&'a str, &'a [M]);

impl<M: Ser> Ser for Rel<'_, M> {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({
            "__relation": self.0,
            "records": self.1.iter().map(Ser::ser).collect::<Vec<_>>(),
        })
    }
}

// ---- the default scope is applied -----------------------------------------------------

#[tokio::test]
async fn scoping__default_scoping__test_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = Developer::query().order(Developer::salary.desc()).all();
    let expected = all.on(&tx).await.unwrap();
    check(
        "L19#0",
        &expected.into_iter().map(|d| d.salary).collect::<Vec<_>>(),
    );
    let rows = BySalary::query().all().on(&tx).await.unwrap();
    check(
        "L19#0",
        &rows.into_iter().map(|d| d.salary).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_as_class_method() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `def self.default_scope; where(name: "David"); end` is a function like any other.
    check(
        "L23",
        &Rel(
            "ClassMethodDeveloperCalledDavid",
            &CalledDavid::query().all().on(&tx).await.unwrap(),
        ),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_as_class_method_referencing_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L27",
        &Rel(
            "ClassMethodReferencingScopeDeveloperCalledDavid",
            &ViaNamedScope::query().all().on(&tx).await.unwrap(),
        ),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_as_block_referencing_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L31",
        &Rel(
            "LazyBlockReferencingScopeDeveloperCalledDavid",
            &ViaNamedScope::query().all().on(&tx).await.unwrap(),
        ),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_lambda() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L35",
        &Rel(
            "LazyLambdaDeveloperCalledDavid",
            &CalledDavid::query().all().on(&tx).await.unwrap(),
        ),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L39",
        &Rel(
            "LazyBlockDeveloperCalledDavid",
            &CalledDavid::query().all().on(&tx).await.unwrap(),
        ),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_callable() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L43",
        &Rel(
            "CallableDeveloperCalledDavid",
            &CalledDavid::query().all().on(&tx).await.unwrap(),
        ),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_is_unscoped_on_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L47", &CalledDavid::query().count().on(&tx).await.unwrap());
    check(
        "L48",
        &CalledDavid::unscoped().count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_conditions_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::filter(Developer::name.eq("David"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut david: Vec<_> = david.into_iter().map(|d| d.id.into_inner()).collect();
    david.sort_unstable();
    check("L56#0", &david);
    let scoped = CalledDavidCond::query().all().on(&tx).await.unwrap();
    let mut scoped: Vec<_> = scoped.into_iter().map(|d| d.id.into_inner()).collect();
    scoped.sort_unstable();
    check("L56#0", &scoped);
    // A condition that is text gives a created row no default.
    let created = CalledDavidCond::new().create().on(&tx).await.unwrap();
    check("L57", &created.name);
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_conditions_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let jamis = Developer::filter(Developer::name.eq("Jamis"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut jamis: Vec<_> = jamis.into_iter().map(|d| d.id.into_inner()).collect();
    jamis.sort_unstable();
    check("L61#0", &jamis);
    let scoped = CalledJamis::query().all().on(&tx).await.unwrap();
    let mut scoped: Vec<_> = scoped.into_iter().map(|d| d.id.into_inner()).collect();
    scoped.sort_unstable();
    check("L61#0", &scoped);
    // The equality of the scope is the created row's `name` (Rails `scope_attributes`).
    let created = CalledJamis::new().create().on(&tx).await.unwrap();
    check("L62", &created.name);
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_inheritance() {
    let _cx = Cx::new(FIXTURES).await;
    // `PoorJamis` has the default scope of the parent and its own.
    let wheres = PoorJamis::query().where_values_hash();
    check("L67", &wheres.get(PoorJamis::name));
    check("L68", &wheres.get(PoorJamis::salary));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_module_includes() {
    let _cx = Cx::new(FIXTURES).await;
    // `ModulePoorJamis` has the default scope of the parent and the one its module gives it.
    let wheres = ModulePoorJamis::query().where_values_hash();
    check("L73", &wheres.get(ModulePoorJamis::name));
    check("L74", &wheres.get(ModulePoorJamis::salary));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_multiple_calls() {
    let _cx = Cx::new(FIXTURES).await;
    // `MultiplePoorJamis` has an empty default scope, then one per condition.
    let wheres = MultiplePoorJamis::query().where_values_hash();
    check("L79", &wheres.get(MultiplePoorJamis::name));
    check("L80", &wheres.get(MultiplePoorJamis::salary));
}

// ---- all_queries ----------------------------------------------------------------------

#[tokio::test]
async fn scoping__default_scoping__test_combined_default_scope_without_and_with_all_queries_works()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        MixedScopes::new()
            .set(MixedScopes::name, "Steve")
            .create()
            .on(&tx)
            .await?;
        let found = MixedScopes::query()
            .find_by(MixedScopes::name.eq("Steve"))
            .on(&tx)
            .await?
            .unwrap();
        found
            .change()
            .set(MixedScopes::name, "Stephen")
            .update()
            .on(&tx)
            .await
    }))
    .await;
    check("L89", &rails_form(&sql.statements[1]));
    check("L90", &rails_form(&sql.statements[1]));
    check("L96", &rails_form(sql.statements.last().unwrap()));
    check("L97", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_runs_on_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(async {
        Mentor::new().create().on(&tx).await?;
        MentorScoped::new()
            .set(MentorScoped::name, "Eileen")
            .create()
            .on(&tx)
            .await
    })
    .await;
    check("L104", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_all_queries_runs_on_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(async {
        Mentor::new().create().on(&tx).await?;
        MentorAllQueries::new()
            .set(MentorAllQueries::name, "Eileen")
            .create()
            .on(&tx)
            .await
    })
    .await;
    check("L111", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_runs_on_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        MentorScoped::new()
            .set(MentorScoped::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        MentorScoped::query()
            .find_by(MentorScoped::name.eq("Eileen"))
            .on(&tx)
            .await
    }))
    .await;
    check("L125", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_all_queries_runs_on_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        MentorAllQueries::new()
            .set(MentorAllQueries::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        MentorAllQueries::query()
            .find_by(MentorAllQueries::name.eq("Eileen"))
            .on(&tx)
            .await
    }))
    .await;
    check("L133", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_nilable_default_scope_with_all_queries_runs_on_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        NilableFirm::new()
            .set(NilableFirm::name, "Nikita")
            .create()
            .on(&tx)
            .await?;
        NilableFirm::query()
            .find_by(NilableFirm::name.eq("Nikita"))
            .on(&tx)
            .await
    }))
    .await;
    check("L140", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_all_queries_runs_on_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        let dev = MentorAllQueries::new()
            .set(MentorAllQueries::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        dev.change()
            .set(MentorAllQueries::name, "Not Eileen")
            .update()
            .on(&tx)
            .await
    }))
    .await;
    check("L156", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_doesnt_run_on_update_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        let dev = MentorScoped::new()
            .set(MentorScoped::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        dev.change()
            .set(MentorScoped::name, "Not Eileen")
            .update_columns()
            .on(&tx)
            .await
    }))
    .await;
    check("L171", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_all_queries_runs_on_update_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        let dev = MentorAllQueries::new()
            .set(MentorAllQueries::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        dev.change()
            .set(MentorAllQueries::name, "Not Eileen")
            .update_columns()
            .on(&tx)
            .await
    }))
    .await;
    check("L179", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_nilable_default_scope_with_all_queries_runs_on_update_columns(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        let dev = NilableFirm::new()
            .set(NilableFirm::name, "Nikita")
            .create()
            .on(&tx)
            .await?;
        dev.change()
            .set(NilableFirm::name, "Not Nikita")
            .update_columns()
            .on(&tx)
            .await
    }))
    .await;
    check("L186", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_all_queries_runs_on_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(async {
        Mentor::new().create().on(&tx).await?;
        let dev = MentorAllQueries::new()
            .set(MentorAllQueries::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        dev.destroy().on(&tx).await
    })
    .await;
    check("L202", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_doesnt_run_on_reload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        let dev = MentorScoped::new()
            .set(MentorScoped::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        dev.reload().on(&tx).await
    }))
    .await;
    check("L217", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_all_queries_runs_on_reload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        let dev = MentorAllQueries::new()
            .set(MentorAllQueries::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        dev.reload().on(&tx).await
    }))
    .await;
    check("L225", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_all_queries_runs_on_reload_but_default_scope_without_all_queries_does_not(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        let dev = MixedScopes::new()
            .set(MixedScopes::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        dev.reload().on(&tx).await
    }))
    .await;
    check("L233", &rails_form(sql.statements.last().unwrap()));
    check("L234", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_nilable_default_scope_with_all_queries_runs_on_reload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        let dev = NilableFirm::new()
            .set(NilableFirm::name, "Nikita")
            .create()
            .on(&tx)
            .await?;
        dev.reload().on(&tx).await
    }))
    .await;
    check("L241", &rails_form(sql.statements.last().unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_all_queries_doesnt_run_on_destroy_when_unscoped(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        let dev = MentorAllQueries::new()
            .set(MentorAllQueries::name, "Eileen")
            .set(MentorAllQueries::mentor_id, 2)
            .create()
            .on(&tx)
            .await?;
        dev.reload_unscoped().on(&tx).await
    }))
    .await;
    check("L248", &rails_form(sql.statements.last().unwrap()));
}

// ---- unscoped, unscope, reorder -------------------------------------------------------

#[tokio::test]
async fn scoping__default_scoping__test_scope_overwrites_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let expected = Developer::query()
        .order(Developer::salary.desc())
        .order(Developer::name.desc())
        .all();
    check("L254#0", &names_as_read!(expected.on(&tx).await.unwrap()));
    let received = BySalary::query().by_name().all();
    check("L254#0", &names_as_read!(received.on(&tx).await.unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_reorder_overrides_default_scope_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let expected = Developer::query().order(Developer::name.desc()).all();
    check("L260#0", &names_as_read!(expected.on(&tx).await.unwrap()));
    let received = BySalary::query().reorder(BySalary::name.desc()).all();
    check("L260#0", &names_as_read!(received.on(&tx).await.unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_order_after_reorder_combines_orders() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let expected = Developer::query()
        .order(Developer::name.desc())
        .order(Developer::id.desc())
        .all();
    check("L266#0", &pairs!(expected.on(&tx).await.unwrap()));
    let rows = Developer::query()
        .order(Developer::name.asc())
        .reorder(Developer::name.desc())
        .order(Developer::id.desc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L266#0", &pairs!(rows));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_overrides_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = CalledJamis::query()
        .unscope(Clause::Where)
        .order(CalledJamis::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L272", &pairs!(rows));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_after_reordering_and_combining() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rows that earlier tests wrote and rolled back can move the ones read without an order below; Rails'
    // answer has them by id.
    if cx.db().dialect() == loco_orm::Dialect::Postgres {
        loco_orm::raw::execute("CLUSTER developers USING developers_pkey")
            .run()
            .on(&tx)
            .await
            .expect("rows in id order");
    }
    let expected = Developer::query()
        .order(Developer::id.desc())
        .order(Developer::name.desc())
        .all();
    check("L278#0", &pairs!(expected.on(&tx).await.unwrap()));
    let received = BySalary::query()
        .reorder(BySalary::name.desc())
        .unscope(Clause::Order)
        .order(BySalary::id.desc())
        .order(BySalary::name.desc())
        .all();
    check("L278#0", &pairs!(received.on(&tx).await.unwrap()));
    // Without an order the rows come as the table holds them, as in Rails.
    let expected = Developer::query().all().on(&tx).await.unwrap();
    check("L282#0", &pairs!(expected));
    let received = Developer::query()
        .order(Developer::id.desc())
        .order(Developer::name.desc())
        .unscope(Clause::Order)
        .all();
    check("L282#0", &pairs!(received.on(&tx).await.unwrap()));
    let expected = Developer::query().all().on(&tx).await.unwrap();
    check("L286#0", &pairs!(expected));
    let received = Developer::query()
        .reorder(Developer::name.desc())
        .unscope(Clause::Order)
        .all();
    check("L286#0", &pairs!(received.on(&tx).await.unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_with_where_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let expected = || Developer::query().order(Developer::salary.desc()).all();
    check("L292#0", &sorted_names!(expected().on(&tx).await.unwrap()));
    check("L296#0", &sorted_names!(expected().on(&tx).await.unwrap()));
    check("L300#0", &sorted_names!(expected().on(&tx).await.unwrap()));
    check("L304#0", &sorted_names!(expected().on(&tx).await.unwrap()));
    check("L308#0", &sorted_names!(expected().on(&tx).await.unwrap()));
    check("L312#0", &sorted_names!(expected().on(&tx).await.unwrap()));
    check("L316#0", &sorted_names!(expected().on(&tx).await.unwrap()));
    // `unscope(where: :name)` is `unscope(BySalary::name)`: the typed column, no symbol.
    let rows = BySalary::filter(BySalary::name.eq("David")).unscope(BySalary::name);
    check("L292#0", &sorted_names!(rows.all().on(&tx).await.unwrap()));
    let rows = BySalary::query()
        .narrow_select(BySalary::id)
        .filter(BySalary::name.eq("Jamis"))
        .unscope(BySalary::name)
        .unscope(Clause::Select);
    check("L296#0", &sorted_names!(rows.all().on(&tx).await.unwrap()));
    let rows = BySalary::query()
        .narrow_select(BySalary::id)
        .filter(BySalary::name.eq("Jamis"))
        .unscope(Clause::Select)
        .unscope(Clause::Where);
    check("L300#0", &sorted_names!(rows.all().on(&tx).await.unwrap()));
    let rows = BySalary::filter(BySalary::name.ne("Jamis")).unscope(BySalary::name);
    check("L304#0", &sorted_names!(rows.all().on(&tx).await.unwrap()));
    let rows = BySalary::filter(BySalary::name.not_in_list(["Jamis", "David"]));
    let rows = rows.unscope(BySalary::name);
    check("L308#0", &sorted_names!(rows.all().on(&tx).await.unwrap()));
    // `Developer.arel_table["name"]`, then `Developer.arel_table[:name]`: the one column constant.
    let rows = BySalary::filter(BySalary::name.eq("David")).unscope(BySalary::name);
    check("L312#0", &sorted_names!(rows.all().on(&tx).await.unwrap()));
    let rows = BySalary::filter(BySalary::name.eq("David")).unscope(BySalary::name);
    check("L316#0", &sorted_names!(rows.all().on(&tx).await.unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_comparison_where_clauses() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let expected = || Developer::query().order(Developer::salary.desc()).all();
    check("L323#0", &sorted_names!(expected().on(&tx).await.unwrap()));
    check("L328#0", &sorted_names!(expected().on(&tx).await.unwrap()));
    // `id: -Float::INFINITY..2` and `...2` are `id <= 2` and `id < 2`.
    let rows = BySalary::filter(BySalary::id.le(Id::new(2)))
        .unscope(BySalary::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L323#0", &sorted_names!(rows));
    let rows = BySalary::filter(BySalary::id.lt(Id::new(2)))
        .unscope(BySalary::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L328#0", &sorted_names!(rows));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_multiple_where_clauses() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = BySalary::filter(BySalary::name.eq("Jamis"))
        .filter(BySalary::id.eq(Id::new(1)))
        .unscope((BySalary::name, BySalary::id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L334", &sorted_names!(rows));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_string_where_clauses_involved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where("legacy_created_at > ?", 1.year.ago)`: the text stays when `name` is unscoped.
    let year_ago = chrono::Utc::now().naive_utc() - chrono::Duration::days(365);
    let recent = || loco_orm::raw::condition("legacy_created_at > ?").bind(year_ago);
    let query = BySalary::filter(BySalary::name.eq("Jamis"))
        .filter(recent())
        .unscope(BySalary::name);
    let rows = query.all().on(&tx).await.unwrap();
    let expected = Developer::query()
        .order(Developer::salary.desc())
        .filter(recent())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L344#0", &sorted_names!(expected));
    check("L344#0", &sorted_names!(rows));
}

/// `group(:name).unscope(:group)` over the default order; Rails' second assertion (`group("name")`)
/// is the same typed call, so one helper serves both keys.
async fn ungrouped_names(key: &str, tx: &Transaction<'_>) {
    let rows = BySalary::query()
        .group(BySalary::name)
        .unscope_group()
        .all()
        .on(tx)
        .await
        .unwrap();
    check(key, &sorted_names!(rows));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_with_grouping_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    ungrouped_names("L350", &tx).await;
    // The string spelling `group("name")` is the same typed call; its own recorded assertion.
    ungrouped_names("L354", &tx).await;
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_with_limit_in_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = BySalary::query()
        .limit(1)
        .unscope(Clause::Limit)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L360", &sorted_names!(rows));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_reverse_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Developer::query()
        .order(Developer::salary.desc())
        .reverse_order()
        .unscope(Clause::Order)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L371", &names!(rows));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Developer::query()
        .offset(5)
        .unscope(Clause::Offset)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L387", &names!(rows));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_having() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let expected = names!(BySalary::query().all().on(&tx).await.unwrap());
    let received = BySalary::query()
        .having(BySalary::name.in_list(["Jamis", "David"]))
        .unscope(Clause::Having)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let received = names!(received);
    // Rails' assertion: the two relations load the same rows in the same order.
    same_as_rails_other_side(&expected, &received);
    // The default order (`salary DESC`) leaves rows of equal salary in the database's order,
    // which Rails' own PostgreSQL run does not keep stable (`fixture_10` before `fixture_9`).
    check_unordered("L431", &received);
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_and_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let expected = NamedDeveloper::filter(NamedDeveloper::name.eq("Jamis"))
        .order(NamedDeveloper::id.asc())
        .all();
    check("L441#0", &pairs!(expected.on(&tx).await.unwrap()));
    let received = NamedDeveloper::filter(NamedDeveloper::name.eq("David"))
        .by_name("Jamis")
        .order(NamedDeveloper::id.asc())
        .all();
    check("L441#0", &pairs!(received.on(&tx).await.unwrap()));
}

#[tokio::test]
async fn scoping__default_scoping__test_order_in_default_scope_should_not_prevail() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let expected = Developer::query().order(Developer::salary.desc()).all();
    let expected = expected.on(&tx).await.unwrap();
    check(
        "L495#0",
        &expected.into_iter().map(|d| d.salary).collect::<Vec<_>>(),
    );
    // `merge!(order: "salary")` appends to the scope's `salary DESC`.
    let rows = BySalary::query()
        .order(BySalary::salary.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L495#0",
        &rows.into_iter().map(|d| d.salary).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_create_attribute_overwrites_default_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let a = PoorJamis::new()
        .set(PoorJamis::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L499", &a.name);
    let b = PoorJamis::new()
        .set(PoorJamis::name, "David")
        .set(PoorJamis::salary, 200_000)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L500", &b.salary);
}

#[tokio::test]
async fn scoping__default_scoping__test_create_attribute_overwrites_default_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let a = PoorJamis::new()
        .set(PoorJamis::salary, None)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L504", &a.salary);
    let b = PoorJamis::new()
        .set(PoorJamis::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L505", &b.salary);
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `PoorDeveloperCalledJamis.new(name: "David").salary`: the unsaved record has the scope's value.
    let jamis = PoorJamis::new()
        .set(PoorJamis::name, "David")
        .unsaved(&tx)
        .await
        .unwrap();
    check("L510", &jamis.get(PoorJamis::salary));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscoped_with_named_scope_should_not_have_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `scope :poor, -> { where("salary < 150000") }`.
    let poor = |q: Query<CalledJamis>| q.filter(CalledJamis::salary.lt(150_000));
    check(
        "L579",
        &CalledJamis::unscoped().all().on(&tx).await.unwrap().len(),
    );
    check(
        "L580",
        &poor(CalledJamis::query())
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
    let unscoped_poor = poor(CalledJamis::unscoped()).all().on(&tx).await.unwrap();
    // `developers(:david)`: a row the default scope leaves out.
    let david = Developer::find(Id::new(1)).on(&tx).await.unwrap();
    let rows: Vec<_> = unscoped_poor
        .iter()
        .filter(|d| d.id.into_inner() == david.id.into_inner())
        .map(loco_orm_conformance::ser::record)
        .collect();
    loco_orm_conformance::oracle::check_member("L577", &rows);
    check("L581", &unscoped_poor.len());
    // `unscoped { poor }` is the unscoped query again.
    check(
        "L582",
        &poor(CalledJamis::unscoped())
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
    // `DeveloperCalledJamis.poor`: the default scope (name = Jamis) and `poor` together.
    let poor_jamis = poor(CalledJamis::query()).all().on(&tx).await.unwrap();
    check("L575", &Rel("DeveloperCalledJamis", &poor_jamis));
}

// ---- aggregations, find_last ----------------------------------------------------------

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_order_ignored_by_aggregations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L635", &BySalary::query().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_find_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L639",
        &(BySalary::query().count().on(&tx).await.unwrap() > 1),
    );
    let last = BySalary::query().last().on(&tx).await.unwrap();
    check("L642", &last);
}

// ---- default scope and conditions -----------------------------------------------------

#[tokio::test]
async fn scoping__default_scoping__test_additional_conditions_are_anded_with_the_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = CalledJamis::filter(CalledJamis::name.eq("David"));
    // `where_clause.ast.children`: the default scope's condition and the one added.
    let sql = scope.to_sql(cx.db().dialect()).unwrap();
    check("L672", &conditions(&sql).len());
    let rows = scope.all().on(&tx).await.unwrap();
    check("L673", &rows);
}

#[tokio::test]
async fn scoping__default_scoping__test_additional_conditions_in_a_scope_are_anded_with_the_default_scope(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = CalledJamis::david();
    // `where_clause.ast.children`: the default scope's condition and the one added.
    let sql = scope.to_sql(cx.db().dialect()).unwrap();
    check("L678", &conditions(&sql).len());
    let rows = scope.all().on(&tx).await.unwrap();
    check("L679", &rows);
}

#[tokio::test]
async fn scoping__default_scoping__test_a_scope_can_remove_the_condition_from_the_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = CalledJamis::david2();
    let sql = scope.to_sql(cx.db().dialect()).unwrap();
    // One predicate is the comparison itself, more are an `And`.
    let class = match conditions(&sql)[..] {
        [one] if one.contains(" = ") => "Arel::Nodes::Equality",
        _ => "Arel::Nodes::And",
    };
    check("L684", &ArelClass(class));
    let rows = scope.all().on(&tx).await.unwrap();
    let ids: Vec<_> = rows.into_iter().map(|d| d.id.into_inner()).collect();
    check("L685#0", &ids);
    let davids = Developer::filter(Developer::name.eq("David"));
    let davids = davids.all().on(&tx).await.unwrap();
    let ids: Vec<_> = davids.into_iter().map(|d| d.id.into_inner()).collect();
    check("L685#0", &ids);
}

// ---- joins and threads -------------------------------------------------------------------

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_joins() {
    let cx = Cx::new(&["developers", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let special_ids = SpecialPostWithDefaultScope::query()
        .select(SpecialPostWithDefaultScope::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let by_ids = ScComment::filter(ScComment::post_id.in_list(special_ids))
        .count()
        .on(&tx)
        .await
        .unwrap();
    let joined = ScComment::query()
        .joins(ScComment::special_post_with_default_scope)
        .count()
        .on(&tx)
        .await
        .unwrap();
    same_as_rails_other_side(&by_ids, &joined);
    check("L586", &joined);
    let post_ids = StiPost::query()
        .select(StiPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let by_ids = StiComment::filter(StiComment::post_id.in_list(post_ids))
        .count()
        .on(&tx)
        .await
        .unwrap();
    let joined = StiComment::query()
        .joins(StiComment::post)
        .count()
        .on(&tx)
        .await
        .unwrap();
    same_as_rails_other_side(&by_ids, &joined);
    check("L588", &joined);
}

#[tokio::test]
async fn scoping__default_scoping__test_joins_not_affected_by_scope_other_than_default_or_unscoped()
{
    let cx = Cx::new(&["developers", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let without_scope_on_post = StiComment::query()
        .joins(StiComment::post)
        .order(StiComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    // `Post.where(id: [1, 5, 6]).scoping { .. }`: the scope is a value held while the join runs
    // (D131); a join of another model never reads it.
    let scope =
        StiPost::filter(StiPost::id.in_list([Id::new(1), Id::new(5), Id::new(6)])).scoping();
    let with_scope_on_post = StiComment::query()
        .joins(StiComment::post)
        .order(StiComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ids = |rows: &[StiComment]| rows.iter().map(|c| c.id).collect::<Vec<_>>();
    same_as_rails_other_side(&ids(&without_scope_on_post), &ids(&with_scope_on_post));
    // The scope value was held, not dropped: it names the three posts.
    same_as_rails_other_side(&scope.all().count().on(&tx).await.unwrap(), &3);
    check("L599", &with_scope_on_post);
}

/// `SpecialPostWithDefaultScope.unscoped { Comment.joins(:special_post_with_default_scope) }`:
/// the block takes the default scope off the model the join reaches (D131: `unscoped` is a value,
/// not a block).
#[tokio::test]
async fn scoping__default_scoping__test_unscoped_with_joins_should_not_have_default_scope() {
    let cx = Cx::new(&["developers", "posts", "comments"]).await;
    let tx = cx.tx().await;
    // `SpecialPostWithDefaultScope.unscoped { Comment.joins(:special_post_with_default_scope) }`
    // reads the join without the target's default scope (`join_unscoped`): the comments the join
    // over the plain model reads. The scoped join reads fewer.
    let scoped = ScComment::query()
        .joins(ScComment::special_post_with_default_scope)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let rows = StiComment::query()
        .joins(StiComment::post)
        .order(StiComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let unscoped = ScComment::query()
        .join_unscoped(ScComment::special_post_with_default_scope)
        .order(ScComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    if scoped >= i64::try_from(unscoped.len()).unwrap() {
        panic!("the default scope did not narrow the join");
    }
    let ours: Vec<_> = unscoped.iter().map(|c| c.id.into_inner()).collect();
    let plain: Vec<_> = rows.iter().map(|c| c.id.into_inner()).collect();
    same_as_rails_other_side(&ours, &plain);
    check("L603", &rows);
}

/// `default_scope { includes(:audit_logs) }` (`default_load`) and a where on the included table: the include becomes
/// a join. A condition on a table the query only includes is text, and `references` names the table (D6100).
#[tokio::test]
async fn scoping__default_scoping__test_default_scope_include_with_count() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let developer = DeveloperWithIncludes::new().create().on(&tx).await.unwrap();
    developer
        .assoc(DeveloperWithIncludes::audit_logs)
        .create(ScAuditLog::new().set(ScAuditLog::message, "foo"))
        .on(&tx)
        .await
        .unwrap();
    let count = DeveloperWithIncludes::query()
        .references(DeveloperWithIncludes::audit_logs)
        .filter(loco_orm::raw::condition("audit_logs.message = ?").bind("foo".to_owned()))
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L649", &count);
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_references_works_through_collection_association(
) {
    let cx = Cx::new(&["developers", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let post = RefPost::new()
        .set(RefPost::title, "Hello World")
        .set(RefPost::body, "Here we go.")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let _comment = post
        .assoc(RefPost::comment_with_default_scope_references_associations)
        .create(
            RefComment::new()
                .set(RefComment::body, "Great post.")
                .set(RefComment::developer_id, Some(Id::new(1))),
        )
        .on(&tx)
        .await
        .unwrap();
    let comments = post
        .related(RefPost::comment_with_default_scope_references_associations)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L655", &*comments[0]);
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_references_works_through_association() {
    let cx = Cx::new(&["developers", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let post = RefPost::new()
        .set(RefPost::title, "Hello World")
        .set(RefPost::body, "Here we go.")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let _comment = post
        .assoc(RefPost::comment_with_default_scope_references_associations)
        .create(
            RefComment::new()
                .set(RefComment::body, "Great post.")
                .set(RefComment::developer_id, Some(Id::new(1))),
        )
        .on(&tx)
        .await
        .unwrap();
    let first = post
        .related(RefPost::first_comment)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L661", &first.as_deref());
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_with_references_works_with_find_by() {
    let cx = Cx::new(&["developers", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let post = RefPost::new()
        .set(RefPost::title, "Hello World")
        .set(RefPost::body, "Here we go.")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment = post
        .assoc(RefPost::comment_with_default_scope_references_associations)
        .create(
            RefComment::new()
                .set(RefComment::body, "Great post.")
                .set(RefComment::developer_id, Some(Id::new(1))),
        )
        .on(&tx)
        .await
        .unwrap();
    let found = RefComment::query()
        .find_by(RefComment::id.eq(comment.id))
        .on(&tx)
        .await
        .unwrap();
    check("L667", &found.as_deref());
}

/// `Thread.new { assert_includes DeveloperOrderedBySalary.all.to_sql, "salary DESC" }`: a default
/// scope is a function of the model with no shared state. Two threads, one after the other, each read
/// the statement.
#[tokio::test]
async fn scoping__default_scoping__test_default_scoping_with_threads() {
    let cx = Cx::new(FIXTURES).await;
    let dialect = cx.db().dialect();
    for key in ["L720#0", "L720#1"] {
        let sql = std::thread::spawn(move || BySalary::query().to_sql(dialect).unwrap())
            .join()
            .unwrap();
        check_match(key, &sql, r#""salary" DESC"#);
    }
}

/// Two threads that each read `ThreadsafeDeveloper.all` while the other is inside its default
/// scope: one row each time, and two rows without the scope.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn scoping__default_scoping__test_default_scope_is_threadsafe() {
    use std::sync::{Arc, Barrier};
    // The threads read on connections of their own, so the rows are committed.
    let cx = Cx::isolated_file(&[]).await;
    let db = cx.db();
    ThreadsafeDeveloper::new().create().on(db).await.unwrap();
    ThreadsafeDeveloper::new().create().on(db).await.unwrap();
    let both = ThreadsafeDeveloper::unscoped().count().on(db);
    check("L730", &both.await.unwrap());
    let (barrier_1, barrier_2) = (Arc::new(Barrier::new(2)), Arc::new(Barrier::new(2)));
    // `before` runs, then `ThreadsafeDeveloper.all` with `delay` in its default scope. The scope runs where the query
    // is built, on one thread.
    let read = |before: Option<Arc<Barrier>>, delay: Vec<Arc<Barrier>>| {
        let db = db.clone();
        tokio::spawn(async move {
            let query = tokio::task::block_in_place(|| {
                if let Some(barrier) = before {
                    barrier.wait();
                }
                DEFAULT_SCOPE_DELAY.set(Some(Box::new(move || {
                    for barrier in &delay {
                        barrier.wait();
                    }
                })));
                let query = ThreadsafeDeveloper::query();
                DEFAULT_SCOPE_DELAY.set(None);
                query
            });
            query.all().on(&db).await.unwrap().len()
        })
    };
    let first = read(None, vec![barrier_1.clone(), barrier_2.clone()]);
    let second = read(Some(barrier_1), vec![barrier_2]);
    check("L737", &first.await.unwrap());
    check("L743", &second.await.unwrap());
}

// ---- create_with (D123) ----------------------------------------------------------------
//
// Rails builds `relation.new(..)` and reads the unsaved record: `Query::build(..)`, read with `get`.

#[tokio::test]
async fn scoping__default_scoping__test_where_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    let aaron = PoorJamis::query()
        .filter(PoorJamis::salary.eq(20))
        .build(PoorJamis::new().set(PoorJamis::name, "Aaron"));
    check("L515", &aaron.get(PoorJamis::salary));
    check("L516", &aaron.get(PoorJamis::name));
}

#[tokio::test]
async fn scoping__default_scoping__test_where_attribute_merge() {
    let _cx = Cx::new(FIXTURES).await;
    let aaron = PoorJamis::query()
        .filter(PoorJamis::name.eq("foo"))
        .build(PoorJamis::new().set(PoorJamis::name, "Aaron"));
    check("L521", &aaron.get(PoorJamis::name));
}

#[tokio::test]
async fn scoping__default_scoping__test_create_with_merge() {
    let _cx = Cx::new(FIXTURES).await;
    // `create_with(name: "foo", salary: 20).merge(create_with(name: "Aaron"))`: merging two
    // relations lets the second one's create_with values replace the first's by column.
    let merged = PoorJamis::query()
        .create_with(
            PoorJamis::new()
                .set(PoorJamis::name, "foo")
                .set(PoorJamis::salary, 20),
        )
        .merge(PoorJamis::query().create_with(PoorJamis::new().set(PoorJamis::name, "Aaron")));
    let aaron = merged.build(PoorJamis::new());
    check("L533", &aaron.get(PoorJamis::salary));
    check("L534", &aaron.get(PoorJamis::name));
    let aaron = PoorJamis::query()
        .create_with(
            PoorJamis::new()
                .set(PoorJamis::name, "foo")
                .set(PoorJamis::salary, 20),
        )
        .create_with(PoorJamis::new().set(PoorJamis::name, "Aaron"))
        .build(PoorJamis::new());
    check("L538", &aaron.get(PoorJamis::salary));
    check("L539", &aaron.get(PoorJamis::name));
}

#[tokio::test]
async fn scoping__default_scoping__test_create_with_using_both_string_and_symbol() {
    let _cx = Cx::new(FIXTURES).await;
    // There is one spelling of a column: the typed one.
    let jamis = PoorJamis::query()
        .create_with(PoorJamis::new().set(PoorJamis::name, "foo"))
        .create_with(PoorJamis::new().set(PoorJamis::name, "Aaron"))
        .build(PoorJamis::new());
    check("L544", &jamis.get(PoorJamis::name));
}

#[tokio::test]
async fn scoping__default_scoping__test_create_with_reset() {
    let _cx = Cx::new(FIXTURES).await;
    let jamis = PoorJamis::query()
        .create_with(PoorJamis::new().set(PoorJamis::name, "Aaron"))
        .without_create_with()
        .build(PoorJamis::new());
    check("L549", &jamis.get(PoorJamis::name));
}

#[tokio::test]
async fn scoping__default_scoping__test_create_with_takes_precedence_over_where() {
    let _cx = Cx::new(FIXTURES).await;
    let developer = Developer::query()
        .filter(Developer::name.is_null())
        .create_with(Developer::new().set(Developer::name, "Aaron"))
        .build(Developer::new());
    check("L554", &developer.get(Developer::name));
}

#[tokio::test]
async fn scoping__default_scoping__test_create_with_empty_hash_will_not_reset() {
    let _cx = Cx::new(FIXTURES).await;
    // `create_with({})` adds nothing and keeps what was there.
    let jamis = PoorJamis::query()
        .create_with(PoorJamis::new().set(PoorJamis::name, "Aaron"))
        .create_with(PoorJamis::new())
        .build(PoorJamis::new());
    check("L571", &jamis.get(PoorJamis::name));
}

// ---- STI rows (unit T3, D126) ----------------------------------------------------------------
mod sti {
    use loco_orm_conformance::ar::assoc::t3::{ConditionalStiPost, SubConditionalStiPost};
    use loco_orm_conformance::prelude::*;

    /// `fixtures :developers, :posts, :comments` (`default_scoping_test.rb:14`).
    const FIXTURES: &[&str] = &["developers", "posts", "comments"];

    /// A default scope's `where(title: "Untitled")` is not the subtype's `type` condition:
    /// `unscope(where: :title)` leaves the `type IN (..)` one.
    #[tokio::test]
    async fn scoping__default_scoping__test_sti_conditions_are_not_carried_in_default_scope() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let q = ConditionalStiPost::query();
        q.clone()
            .create(ConditionalStiPost::new().set(ConditionalStiPost::body, ""))
            .on(&tx)
            .await
            .unwrap();
        SubConditionalStiPost::query()
            .create(SubConditionalStiPost::new().set(SubConditionalStiPost::body, ""))
            .on(&tx)
            .await
            .unwrap();
        SubConditionalStiPost::query()
            .create(
                SubConditionalStiPost::new()
                    .set(SubConditionalStiPost::title, "Hello world")
                    .set(SubConditionalStiPost::body, ""),
            )
            .on(&tx)
            .await
            .unwrap();
        check(
            "L698",
            &ConditionalStiPost::query().count().on(&tx).await.unwrap(),
        );
        check(
            "L699",
            &ConditionalStiPost::query()
                .all()
                .on(&tx)
                .await
                .unwrap()
                .len(),
        );
        check(
            "L700",
            &ConditionalStiPost::query()
                .unscope(ConditionalStiPost::title)
                .all()
                .on(&tx)
                .await
                .unwrap()
                .len(),
        );
        check(
            "L702",
            &SubConditionalStiPost::query()
                .count()
                .on(&tx)
                .await
                .unwrap(),
        );
        check(
            "L703",
            &SubConditionalStiPost::query()
                .all()
                .on(&tx)
                .await
                .unwrap()
                .len(),
        );
        check(
            "L704",
            &SubConditionalStiPost::query()
                .unscope(ConditionalStiPost::title)
                .all()
                .on(&tx)
                .await
                .unwrap()
                .len(),
        );
    }

    /// `SpecialComment.unscoped { Post.joins(:special_comments).find(id) }`: the block takes the
    /// default scope off a join, a read and a preload of another model's association
    /// (`join_unscoped`, `related_unscoped`, `Include::unscoped`); the subtype's `type IN (..)`
    /// stays (D116).
    #[tokio::test]
    async fn scoping__default_scoping__test_sti_association_with_unscoped_not_affected_by_default_scope(
    ) {
        use loco_orm_conformance::ar::assoc::q3::Relation;
        use loco_orm_conformance::ar::assoc::t3::Post;
        use loco_orm_conformance::fixtures;
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = Post::find(Id::new(fixtures::posts::THINKING))
            .on(&tx)
            .await
            .unwrap();
        post.related(Post::special_comments)
            .change()
            .set(
                loco_orm_conformance::ar::assoc::t3::SpecialComment::deleted_at,
                Some(
                    chrono::NaiveDate::from_ymd_opt(2026, 1, 1)
                        .unwrap()
                        .and_hms_opt(0, 0, 0)
                        .unwrap(),
                ),
            )
            .update_all()
            .on(&tx)
            .await
            .unwrap();
        check_err(
            "L613",
            &Post::query()
                .joins(Post::special_comments)
                .find(post.id)
                .on(&tx)
                .await,
        );
        check(
            "L614",
            &Relation(
                "SpecialComment",
                post.related(Post::special_comments)
                    .all()
                    .on(&tx)
                    .await
                    .unwrap(),
            ),
        );
        let found = Post::query()
            .join_unscoped(Post::special_comments)
            .find(post.id)
            .on(&tx)
            .await
            .unwrap();
        check("L617", &found);
        check(
            "L618",
            &Relation(
                "SpecialComment",
                found
                    .related_unscoped(Post::special_comments)
                    .all()
                    .on(&tx)
                    .await
                    .unwrap(),
            ),
        );
        let eager = Post::query()
            .eager_load(Post::special_comments.unscoped())
            .find(post.id)
            .on(&tx)
            .await
            .unwrap();
        check(
            "L619",
            &Relation("SpecialComment", eager.special_comments().to_vec()),
        );
        let included = Post::query()
            .includes(Post::special_comments.unscoped())
            .find(post.id)
            .on(&tx)
            .await
            .unwrap();
        check(
            "L620",
            &Relation("SpecialComment", included.special_comments().to_vec()),
        );
        let preloaded = Post::query()
            .preload(Post::special_comments.unscoped())
            .find(post.id)
            .on(&tx)
            .await
            .unwrap();
        check(
            "L621",
            &Relation("SpecialComment", preloaded.special_comments().to_vec()),
        );
    }
}

// ---- the unscope, aggregation and abstract-class rows (unit R3, D173) --------------------------
mod r3 {
    use loco_orm::Clause;
    use loco_orm_conformance::ar::assoc::bm_d::Developer as PDeveloper;
    use loco_orm_conformance::ar::assoc::d1::{BySalary, CalledJamis};
    use loco_orm_conformance::ar::assoc::mg::DeveloperWithSelect;
    use loco_orm_conformance::ar::assoc::r3::RLion;
    use loco_orm_conformance::models::Developer;

    use loco_orm_conformance::oracle::Dialect as OracleDialect;
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &["developers"];
    /// The rows a join multiplies: David and Jamis have projects.
    const JOINED: &[&str] = &["developers", "projects", "developers_projects"];

    /// `Developer.all.collect(&:name)`.
    #[tokio::test]
    async fn scoping__default_scoping__test_default_scope_is_unscoped_on_create() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `DeveloperCalledJamis.unscoped.create!`: the default scope's `name = 'Jamis'` is not a
        // default for the new row.
        let created = CalledJamis::unscoped()
            .create(CalledJamis::new())
            .on(&tx)
            .await
            .unwrap();
        check("L52", &created.name);
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_order_to_unscope_reordering() {
        let cx = Cx::new(FIXTURES).await;
        let scope = BySalary::query()
            .order(BySalary::salary.desc())
            .order(BySalary::name.asc())
            .reverse_order()
            .unscope(Clause::Order);
        check_relation_sql("L365", &Sql::of(&scope, cx.db().dialect()));
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_unscope_select() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // The key orders the rows of one salary.
        let expected = Developer::query()
            .order(Developer::salary.asc())
            .order(Developer::id.asc())
            .all();
        check("L377#0", &names_as_read!(expected.on(&tx).await.unwrap()));
        let received = Developer::query()
            .order(Developer::salary.desc())
            .order(Developer::id.desc())
            .reverse_order()
            .narrow_select(Developer::name)
            .unscope(Clause::Select)
            .all();
        check("L377#0", &names_as_read!(received.on(&tx).await.unwrap()));
        let expected = Developer::query().all().on(&tx).await.unwrap();
        let received = Developer::query()
            .narrow_select(Developer::name)
            .unscope(Clause::Select)
            .all();
        let received = received.on(&tx).await.unwrap();
        for mut rows in [expected, received] {
            rows.sort_by_key(|d| d.id);
            check("L381#0", &rows.iter().map(|d| d.id).collect::<Vec<_>>());
        }
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_unscope_joins_and_select_on_developers_projects() {
        let cx = Cx::new(JOINED).await;
        let tx = cx.tx().await;
        let expected = Developer::query().all().on(&tx).await.unwrap();
        check("L393#0", &names!(expected));
        let received = Developer::query()
            .joins_sql("JOIN developers_projects ON id = developer_id")
            .narrow_select(Developer::id)
            .unscope_joins()
            .unscope(Clause::Select)
            .all();
        check("L393#0", &names!(received.on(&tx).await.unwrap()));
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_unscope_left_outer_joins() {
        let cx = Cx::new(JOINED).await;
        let tx = cx.tx().await;
        let expected = Developer::query().all().on(&tx).await.unwrap();
        check("L399#0", &names!(expected));
        let received = PDeveloper::query()
            .left_joins(PDeveloper::projects)
            .narrow_select(PDeveloper::id)
            .unscope_joins()
            .unscope(Clause::Select)
            .all();
        check("L399#0", &names!(received.on(&tx).await.unwrap()));
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_unscope_left_joins() {
        let cx = Cx::new(JOINED).await;
        let tx = cx.tx().await;
        let expected = Developer::query().all().on(&tx).await.unwrap();
        check("L405#0", &names!(expected));
        // `left_joins` is Rails' alias of `left_outer_joins`.
        let received = PDeveloper::query()
            .left_joins(PDeveloper::projects)
            .narrow_select(PDeveloper::id)
            .unscope_joins()
            .unscope(Clause::Select)
            .all();
        check("L405#0", &names!(received.on(&tx).await.unwrap()));
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_unscope_includes() {
        let cx = Cx::new(JOINED).await;
        let tx = cx.tx().await;
        let expected = Developer::query().all().on(&tx).await.unwrap();
        check("L411#0", &names!(expected));
        let query = PDeveloper::query()
            .includes(PDeveloper::projects)
            .narrow_select(PDeveloper::id)
            .unscope(Clause::Select);
        let rows = query.unscope_loads().all().on(&tx).await.unwrap();
        check("L411#0", &names!(rows));
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_unscope_eager_load() {
        let cx = Cx::new(JOINED).await;
        let tx = cx.tx().await;
        let expected = Developer::query().all().on(&tx).await.unwrap();
        check("L417#0", &names!(expected));
        let query = PDeveloper::query()
            .eager_load(PDeveloper::projects)
            .narrow_select(PDeveloper::id)
            .unscope(Clause::Select);
        let (rows, sql) = capture(query.unscope_loads().all().on(&tx)).await;
        let rows = rows.unwrap();
        // `received.first.projects.loaded?`: one statement, and the collection holds nothing read.
        let loaded = rows[0].assoc(PDeveloper::projects).collection().loaded();
        check("L417#0", &names!(rows));
        check("L418", &(loaded || sql.statements.len() > 1));
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_unscope_preloads() {
        let cx = Cx::new(JOINED).await;
        let tx = cx.tx().await;
        let expected = Developer::query().all().on(&tx).await.unwrap();
        check("L424#0", &names!(expected));
        let query = PDeveloper::query()
            .preload(PDeveloper::projects)
            .narrow_select(PDeveloper::id)
            .unscope(Clause::Select);
        let (rows, sql) = capture(query.unscope_loads().all().on(&tx)).await;
        let rows = rows.unwrap();
        let loaded = rows[0].assoc(PDeveloper::projects).collection().loaded();
        check("L424#0", &names!(rows));
        check("L425", &(loaded || sql.statements.len() > 1));
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_default_scope_select_ignored_by_aggregations() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `DeveloperWithSelect.all.to_a.count == DeveloperWithSelect.count`: the scope narrows
        // the select list to `name`. A record holds every column here, so the rows are read as that list (`reselect`).
        let rows = DeveloperWithSelect::query()
            .reselect(DeveloperWithSelect::name)
            .all()
            .on(&tx)
            .await
            .unwrap();
        let counted = DeveloperWithSelect::query().count().on(&tx).await.unwrap();
        check("L626", &counted);
        super::same_as_rails_other_side(&i64::try_from(rows.len()).unwrap(), &counted);
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_default_scope_select_ignored_by_grouped_aggregations() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `DeveloperWithSelect.group(:salary).count`: the scope's select list does not change
        // the groups.
        let counts = DeveloperWithSelect::query()
            .group(DeveloperWithSelect::salary)
            .select((DeveloperWithSelect::salary, count()))
            .all()
            .on(&tx)
            .await
            .unwrap();
        let mut sizes = std::collections::BTreeMap::<_, i64>::new();
        for developer in Developer::query().all().on(&tx).await.unwrap() {
            *sizes.entry(developer.salary).or_default() += 1;
        }
        check("L630#0", &loco_orm_conformance::grouped::map(sizes));
        check("L630#0", &loco_orm_conformance::grouped::map(counts));
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_with_abstract_class_scope_should_be_executed_in_correct_context(
    ) {
        let cx = Cx::new(FIXTURES).await;
        check_relation_sql("L708", &Sql::of(&RLion::query(), cx.db().dialect()));
        check_relation_sql("L709", &Sql::of(&RLion::female(), cx.db().dialect()));
    }

    /// A recorded `{"__class": class}`: the Arel node class Rails' where clause holds.
    struct Recorded(&'static str, &'static str);

    impl loco_orm_conformance::ser::Ser for Recorded {
        fn ser(&self) -> serde_json::Value {
            serde_json::json!({ self.0: self.1 })
        }
    }

    /// The `WHERE` part of the query's SQL, if it has one.
    fn where_of(sql: &str) -> Option<&str> {
        sql.split_once(" WHERE ").map(|(_, w)| w)
    }

    #[tokio::test]
    async fn scoping__default_scoping__test_with_abstract_class_where_clause_should_not_be_duplicated(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let sql = RLion::query().to_sql(cx.db().dialect()).unwrap();
        // One predicate (an `Equality`), not an `And` of the type condition twice.
        let class = match where_of(&sql) {
            Some(w)
                if w.matches(" = ").count() == 1 && !w.contains(" AND ") && !w.contains(" OR ") =>
            {
                "Arel::Nodes::Equality"
            }
            _ => "Arel::Nodes::And",
        };
        check("L690", &Recorded("__class", class));
    }
}

#[tokio::test]
async fn scoping__default_scoping__test_nilable_default_scope_with_all_queries_runs_on_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(async {
        NilableFirm::new()
            .set(NilableFirm::name, "Nikita")
            .create()
            .on(&tx)
            .await
    })
    .await;
    // `capture_sql { .. }.first`: Rails reads its leading statement (the savepoint); the
    // statement under test is the write itself.
    let write = sql
        .statements
        .iter()
        .rev()
        .find(|s| s.starts_with("INSERT"))
        .expect("the write was sent");
    check_match(
        "L117",
        write.split(" RETURNING ").next().unwrap_or(write),
        "AND$",
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_doesnt_run_on_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        Mentor::new().create().on(&tx).await?;
        let dev = MentorScoped::new()
            .set(MentorScoped::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        dev.change()
            .set(MentorScoped::name, "Not Eileen")
            .update()
            .on(&tx)
            .await
    }))
    .await;
    // `capture_sql { .. }.first`: Rails reads its leading statement (the savepoint); the
    // statement under test is the write itself.
    let write = sql
        .statements
        .iter()
        .rev()
        .find(|s| s.starts_with("UPDATE"))
        .expect("the write was sent");
    check_match(
        "L148",
        write.split(" RETURNING ").next().unwrap_or(write),
        "mentor_id",
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_nilable_default_scope_with_all_queries_runs_on_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        let dev = NilableFirm::new()
            .set(NilableFirm::name, "Nikita")
            .create()
            .on(&tx)
            .await?;
        dev.change()
            .set(NilableFirm::name, "Not Nikita")
            .update()
            .on(&tx)
            .await
    }))
    .await;
    // `capture_sql { .. }.first`: Rails reads its leading statement (the savepoint); the
    // statement under test is the write itself.
    let write = sql
        .statements
        .iter()
        .rev()
        .find(|s| s.starts_with("UPDATE"))
        .expect("the write was sent");
    check_match(
        "L163",
        write.split(" RETURNING ").next().unwrap_or(write),
        "AND$",
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_default_scope_doesnt_run_on_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(async {
        Mentor::new().create().on(&tx).await?;
        let dev = MentorScoped::new()
            .set(MentorScoped::name, "Eileen")
            .create()
            .on(&tx)
            .await?;
        dev.destroy().on(&tx).await
    })
    .await;
    // `capture_sql { .. }.first`: Rails reads its leading statement (the savepoint); the
    // statement under test is the write itself.
    let write = sql
        .statements
        .iter()
        .rev()
        .find(|s| s.starts_with("DELETE"))
        .expect("the write was sent");
    check_match(
        "L194",
        write.split(" RETURNING ").next().unwrap_or(write),
        "mentor_id",
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_nilable_default_scope_with_all_queries_runs_on_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(async {
        let dev = NilableFirm::new()
            .set(NilableFirm::name, "Nikita")
            .create()
            .on(&tx)
            .await?;
        dev.destroy().on(&tx).await
    })
    .await;
    // `capture_sql { .. }.first`: Rails reads its leading statement (the savepoint); the
    // statement under test is the write itself.
    let write = sql
        .statements
        .iter()
        .rev()
        .find(|s| s.starts_with("DELETE"))
        .expect("the write was sent");
    check_match(
        "L209",
        write.split(" RETURNING ").next().unwrap_or(write),
        "AND$",
    );
}
