//! `reflection_test.rb`: `DeprecatedReflectionsTest` (unit Z1, D131). `reflection.deprecated?` is
//! `RelationInfo::deprecated` of `RelationInfo::describe(Model::relation)`. A Rails `refute_predicate`
//! records the value of the *negation*, so a non-deprecated reflection checks `!info.deprecated`.
use loco_orm::load::RelationInfo;
use loco_orm_conformance::ar::assoc::z1::*;
use loco_orm_conformance::oracle::{check_passes, check_relation_sql};
use loco_orm_conformance::prelude::*;

#[allow(
    clippy::large_types_passed_by_value,
    reason = "call sites of the port pass the value by value; test code"
)]
fn not_deprecated(line: &str, info: RelationInfo) {
    check(line, &!info.deprecated);
}

#[allow(
    clippy::large_types_passed_by_value,
    reason = "call sites of the port pass the value by value; test code"
)]
fn deprecated(line: &str, info: RelationInfo) {
    check(line, &info.deprecated);
}

#[tokio::test]
async fn reflection__test_has_many() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Author::posts));
    deprecated("L803#0", RelationInfo::describe(Author::deprecated_posts));
}

#[tokio::test]
async fn reflection__test_has_one() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Author::post));
    deprecated("L803#0", RelationInfo::describe(Author::deprecated_post));
}

#[tokio::test]
async fn reflection__test_has_many_through() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Author::comments));
    not_deprecated("L799#1", RelationInfo::describe(Author::deprecated_through));
    not_deprecated("L799#2", RelationInfo::describe(Author::deprecated_source));
    deprecated(
        "L803#0",
        RelationInfo::describe(Author::deprecated_has_many_through),
    );
    deprecated("L803#1", RelationInfo::describe(Author::deprecated_all));
}

#[tokio::test]
async fn reflection__test_has_one_through() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Author::comment));
    not_deprecated(
        "L799#1",
        RelationInfo::describe(Author::deprecated_through1),
    );
    not_deprecated("L799#2", RelationInfo::describe(Author::deprecated_source1));
    deprecated(
        "L803#0",
        RelationInfo::describe(Author::deprecated_has_one_through),
    );
    deprecated("L803#1", RelationInfo::describe(Author::deprecated_all1));
}

#[tokio::test]
async fn reflection__test_belongs_to() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Bulb::car));
    deprecated("L803#0", RelationInfo::describe(Bulb::deprecated_car));
}

#[tokio::test]
async fn reflection__test_has_and_belongs_to_many() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Category::posts));
    deprecated("L803#0", RelationInfo::describe(Category::deprecated_posts));
}

#[tokio::test]
async fn reflection__test_human_name() {
    use loco_orm::messages::HumanName;
    use loco_orm_conformance::ar::va::Subscriber;
    use loco_orm_conformance::schema::p::PriceEstimate;
    let _cx = Cx::new(&[]).await;
    check("L49", &PriceEstimate::human_name());
    check("L50", &Subscriber::human_name());
}

#[tokio::test]
async fn reflection__test_human_name_for_column() {
    use loco_orm::messages::HumanColumn;
    use loco_orm_conformance::schema::t::Topic;
    let _cx = Cx::new(&[]).await;
    check("L97", &Topic::author_name.human_name());
}

// ---- unit HY (D242): the `Hotel` rows -----------------------------------------------------------

use loco_orm_conformance::ar::assoc::n1::{
    CakeDesigner, Chef, Department, DrinkDesigner, Employable, Hotel,
};

#[tokio::test]
async fn reflection__test_scope_chain_does_not_interfere_with_hmt_with_polymorphic_case() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let hotel = Hotel::new().create().on(&tx).await.unwrap();
    let department = Department::new()
        .set(Department::hotel_id, hotel.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `department.chefs.create!(employable: CakeDesigner.create!)`, then a `DrinkDesigner`.
    let cake = CakeDesigner::new().create().on(&tx).await.unwrap();
    let drink = DrinkDesigner::new().create().on(&tx).await.unwrap();
    for employable in [Employable::from(cake.id), Employable::from(drink.id)] {
        Chef::new()
            .set(Chef::employable, employable)
            .set(Chef::department_id, department.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let cakes = || hotel.related(Hotel::cake_designers);
    check("L379", &cakes().size().on(&tx).await);
    check("L380", &cakes().count().on(&tx).await);
    let drinks = || hotel.related(Hotel::drink_designers);
    check("L381", &drinks().size().on(&tx).await);
    check("L382", &drinks().count().on(&tx).await);
    let chefs = || hotel.related(Hotel::chefs);
    check("L383", &chefs().size().on(&tx).await);
    check("L384", &chefs().count().on(&tx).await);
}

#[tokio::test]
async fn reflection__test_scope_chain_of_polymorphic_association_does_not_leak_into_other_hmt_associations(
) {
    use loco_orm_conformance::ar::assoc::n1::Recipe;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let hotel = Hotel::new().create().on(&tx).await.unwrap();
    let department = Department::new()
        .set(Department::hotel_id, hotel.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let drink = DrinkDesigner::new().create().on(&tx).await.unwrap();
    let chef = Chef::new()
        .set(Chef::employable, Employable::from(drink.id))
        .set(Chef::department_id, department.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    Recipe::new()
        .set(Recipe::chef_id, chef.id)
        .set(Recipe::hotel_id, hotel.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (_, expected) = capture(hotel.related(Hotel::recipes).all().on(&tx)).await;
    // The polymorphic `employable` scope of `drink_designers` is read first; the `recipes`
    // chain must not carry its `employable_type` condition.
    let hotel = hotel.reload().on(&tx).await.unwrap();
    hotel
        .related(Hotel::drink_designers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(hotel.related(Hotel::recipes).all().on(&tx)).await;
    if sql.statements != expected.statements {
        panic!("{:?} became {:?}", expected.statements, sql.statements);
    }
    // Rails compares two `capture_sql` lists; the recorded list is the SQL of the loaded `recipes`.
    check_relation_sql("L431", &sql);
}

#[tokio::test]
async fn reflection__test_includes_accepts_symbols() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let hotel = Hotel::new().create().on(&tx).await.unwrap();
    let department = Department::new()
        .set(Department::hotel_id, hotel.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    Chef::new()
        .set(
            Chef::employable,
            Employable::from(CakeDesigner::new().create().on(&tx).await.unwrap().id),
        )
        .set(Chef::department_id, department.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert_equal department.chefs, Hotel.includes([departments: :chefs]).first.chefs`
    let (first, sql) = capture(
        Hotel::query()
            .includes(Hotel::departments.includes(Department::chefs))
            .first()
            .on(&tx),
    )
    .await;
    let included = first.unwrap().unwrap();
    let direct = department
        .related(Department::chefs)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let through = included.related(Hotel::chefs).all().on(&tx).await.unwrap();
    // Rails recorded the SQL of the unread `chefs`, not the rows, so the port compares the two lists itself.
    // The include reads the departments and their chefs, one statement each.
    check(
        "L613",
        &(sql.statements.len() == 3 && !direct.is_empty() && direct.ser() == through.ser()),
    );
}

// ---- unit DT (D235): query constraints ------------------------------------------------------------

/// `Sharded::Comment`: `belongs_to :blog` without a key. The key of `belongs_to :blog_post` is written out: a composite
/// target does not name its columns to the model that points at it.
#[model(table_name = "sharded_comments", primary_key = (blog_id, id))]
#[belongs_to(blog: loco_orm_conformance::ar::dt::DtShBlog)]
#[belongs_to(blog_post: loco_orm_conformance::ar::cr::ShBlogPost, foreign_key = (blog_id, blog_post_id))]
pub struct ShardedComment {
    pub blog_id: i32,
    pub id: i64,
    pub blog_post_id: Option<i64>,
}

/// `Sharded::Comment.reflect_on_association(:blog).foreign_key` is the column, the composite
/// `:blog_post` the columns in key order (`RelationInfo::foreign_key_columns`).
#[tokio::test]
async fn reflection__test_belongs_to_reflection_with_query_constraints_infers_correct_foreign_key()
{
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let blog = RelationInfo::foreign_key_columns(ShardedComment::blog);
    let blog_post = RelationInfo::foreign_key_columns(ShardedComment::blog_post);
    // One column, not a key of several.
    let only = match blog.as_slice() {
        [column] => Some(column.name()),
        _ => None,
    };
    check("L696", &only);
    check(
        "L697",
        &blog_post.iter().map(|c| c.name()).collect::<Vec<_>>(),
    );
}

// ---- unit DT (D235): has_many through a polymorphic source ----------------------------------------------

#[tokio::test]
async fn reflection__test_scope_chain_does_not_interfere_with_hmt_with_polymorphic_case_and_subclass_source(
) {
    use loco_orm_conformance::ar::dt::{DtHotel, DtMocktail};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let hotel = DtHotel::new().create().on(&tx).await.unwrap();
    let designer = DtMocktail::new().create().on(&tx).await.unwrap();
    hotel
        .assoc(DtHotel::mocktail_designers)
        .push(&designer)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L391",
        &hotel
            .related(DtHotel::mocktail_designers)
            .size()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L392",
        &hotel
            .related(DtHotel::mocktail_designers)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L393",
        &hotel
            .assoc(DtHotel::chef_lists)
            .size()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L394",
        &hotel
            .related(DtHotel::chef_lists)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    hotel
        .assoc(DtHotel::mocktail_designers)
        .replace(&[])
        .on(&tx)
        .await
        .unwrap();
    check(
        "L398",
        &hotel
            .related(DtHotel::mocktail_designers)
            .size()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L399",
        &hotel
            .related(DtHotel::mocktail_designers)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L400",
        &hotel
            .assoc(DtHotel::chef_lists)
            .size()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L401",
        &hotel
            .related(DtHotel::chef_lists)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn reflection__test_scope_chain_does_not_interfere_with_hmt_with_polymorphic_and_subclass_source_2(
) {
    use crate::common::relation;
    use loco_orm_conformance::ar::dt::{DtAuthor, DtHardback};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = DtAuthor::new()
        .set(DtAuthor::name, "John Doe")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let hardback = DtHardback::new().create().on(&tx).await.unwrap();
    author
        .assoc(DtAuthor::best_hardbacks)
        .push(&hardback)
        .on(&tx)
        .await
        .unwrap();
    let held = author
        .related(DtAuthor::best_hardbacks)
        .order(DtHardback::id)
        .all()
        .on(&tx)
        .await;
    check("L409", &relation("BestHardback", &held));
    let author = author.reload().on(&tx).await.unwrap();
    let held = author
        .related(DtAuthor::best_hardbacks)
        .order(DtHardback::id)
        .all()
        .on(&tx)
        .await;
    check("L410", &relation("BestHardback", &held));
    author
        .assoc(DtAuthor::best_hardbacks)
        .replace(&[])
        .on(&tx)
        .await
        .unwrap();
    let held = author
        .related(DtAuthor::best_hardbacks)
        .order(DtHardback::id)
        .all()
        .on(&tx)
        .await;
    check("L414", &relation("BestHardback", &held));
    let author = author.reload().on(&tx).await.unwrap();
    let (rows, sql) = capture(author.related(DtAuthor::best_hardbacks).all().on(&tx)).await;
    check_relation_sql("L415", &sql);
    check_passes("L415#0", rows.unwrap().is_empty());
}

// ---- unit HY (D260): the option rules of a reflection ---------------------------------------------

use loco_orm_conformance::ar::assoc::hy::refl::{Firm, Pirate};

/// `reflection.validate?` of a described relation.
const fn validates(info: &RelationInfo) -> bool {
    info.validates
}

/// A list of reflections as the recorder writes one (`{"__reflection": kind, "name", "active_record"}`).
struct Described(Vec<RelationInfo>);

impl loco_orm_conformance::ser::Ser for Described {
    fn ser(&self) -> serde_json::Value {
        serde_json::Value::Array(
            self.0
                .iter()
                .map(|r| {
                    serde_json::json!({"__reflection": r.kind, "name": r.name, "active_record": r.model})
                })
                .collect(),
        )
    }
}

#[tokio::test]
async fn reflection__test_default_association_validation() {
    let _cx = Cx::new(&[]).await;
    // `Reflection.create(:has_many, :clients, nil, {}, Firm)`: a collection validates; a single
    // association does not.
    check("L496", &validates(&RelationInfo::describe(Firm::clients)));
    check("L498", &!validates(&RelationInfo::describe(Firm::client)));
    check("L499", &!validates(&RelationInfo::describe(Firm::owner)));
}

#[tokio::test]
async fn reflection__test_always_validate_association_if_explicit() {
    let _cx = Cx::new(&[]).await;
    // `{ validate: true }`.
    check(
        "L503",
        &validates(&RelationInfo::describe(Firm::client_validate)),
    );
    check(
        "L504",
        &validates(&RelationInfo::describe(Firm::owner_validate)),
    );
    check(
        "L505",
        &validates(&RelationInfo::describe(Firm::clients_validate)),
    );
}

#[tokio::test]
async fn reflection__test_validate_association_if_autosave() {
    let _cx = Cx::new(&[]).await;
    // `{ autosave: true }`.
    check(
        "L509",
        &validates(&RelationInfo::describe(Firm::client_autosave)),
    );
    check(
        "L510",
        &validates(&RelationInfo::describe(Firm::owner_autosave)),
    );
    check(
        "L511",
        &validates(&RelationInfo::describe(Firm::clients_autosave)),
    );
}

#[tokio::test]
async fn reflection__test_never_validate_association_if_explicit() {
    let _cx = Cx::new(&[]).await;
    // `{ autosave: true, validate: false }`.
    check(
        "L515",
        &!validates(&RelationInfo::describe(Firm::client_never)),
    );
    check(
        "L516",
        &!validates(&RelationInfo::describe(Firm::owner_never)),
    );
    check(
        "L517",
        &!validates(&RelationInfo::describe(Firm::clients_never)),
    );
}

#[tokio::test]
async fn reflection__test_reflect_on_all_autosave_associations() {
    let _cx = Cx::new(&[]).await;
    let all = Pirate::relation_infos();
    let received: Vec<RelationInfo> = all
        .iter()
        .filter(|r| r.autosave == Some(true))
        .copied()
        .collect();
    // `assert_not_empty received`, `assert_not_equal reflect_on_all_associations.length,
    // received.length` (the recorded value is the autosave count), `assert_equal expected, received`.
    check("L269", &Described(received.clone()));
    check("L270", &received.len());
    if all.len() == received.len() {
        panic!("every association autosaves");
    }
    check("L271", &Described(received));
}
