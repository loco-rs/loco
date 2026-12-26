//! The `Deprecated*AssociationsTest` classes (unit Z1, D131): `belongs_to`, `has_many`, `has_one`,
//! `has_many :through`, `has_one :through` and `DeprecatedReflectionsTest`.
//!
//! `assert_deprecated_association` stubs `Associations::Deprecation.report`; here it is the hook of
//! `Db::on_deprecated_association` (mode `Notify`). A Rails association method maps to the typed
//! call that reaches the same association: `car.deprecated_tires` is `car.related(Car::deprecated_tires)`,
//! `tires=` is `assoc(..).replace`, `tire_ids` / `tire_ids=` are `assoc(..).ids` / `set_ids`,
//! `create_bulb` is `assoc(..).create`. `reload_<assoc>` / `reset_<assoc>` are `reload` / `reset` (D2007; no
//! association cache: a read is always a query), `<assoc>_changed?` (no association-level dirty
//! API: now `association_changed_on`, D2007); `build_<assoc>` is a `known_gap` (`deprecated-build`: `build` is a pure value, it has no
//! handle to report to); the `dependent` of a `belongs_to` is a `known_gap` (`belongs-to-dependent`).
use std::sync::{Arc, Mutex};

use loco_orm::{AssociationUse, DeprecatedAssociations, DeprecationMode, UseContext};
use loco_orm_conformance::ar::assoc::z1::*;
use loco_orm_conformance::oracle::{check_held, unchecked};
use loco_orm_conformance::prelude::*;

const CARS: &[&str] = &["cars"];
const AUTHORS: &[&str] = &["authors", "author_addresses"];

type Uses = Arc<Mutex<Vec<AssociationUse>>>;

fn watch(cx: &Cx) -> Uses {
    cx.db()
        .set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Notify));
    let uses = Uses::default();
    let sink = Arc::clone(&uses);
    cx.db()
        .on_deprecated_association(move |u, _| sink.lock().unwrap().push(*u));
    uses
}

fn drain(uses: &Uses) -> Vec<AssociationUse> {
    std::mem::take(&mut *uses.lock().unwrap())
}

fn deprecated(
    seen: &[AssociationUse],
    model: &str,
    association: &str,
    context: UseContext,
) -> bool {
    seen.iter()
        .any(|u| u.association == association && u.model == model && u.context == context)
}

/// `assert_instance_of DATS::Car, x`: the class of the model a [`loco_orm::Built`] is a shape of.
fn class_of<M: loco_orm::Model>(_built: &loco_orm::write::Built<M>) -> serde_json::Value {
    serde_json::json!({ "__class": format!("DATS::{}", M::NAME) })
}

fn reported(seen: &[AssociationUse], model: &str, association: &str) -> bool {
    seen.iter()
        .any(|u| u.association == association && u.model == model)
}

/// The Rails method name (`deprecated_tire_ids=`) as the typed kind of method.
fn method(name: &'static str) -> UseContext {
    use loco_orm::MethodKind::{Assign, Create, Ids, Read, SetIds};
    UseContext::Method(if name.ends_with("_ids=") {
        SetIds
    } else if name.ends_with("_ids") {
        Ids
    } else if name.ends_with('=') {
        Assign
    } else if name.starts_with("create_") {
        Create
    } else {
        Read
    })
}

const fn through(association: &'static str, model: &'static str) -> UseContext {
    UseContext::Through { association, model }
}

/// `DATS::Car.first`.
async fn first_car(tx: &impl Executor) -> Car {
    Car::query()
        .order(Car::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap()
}

/// `@car.create_bulb!(name: ..)` of the `has_one` and `belongs_to` setups.
async fn create_bulb(tx: &Transaction<'_>, car: &Car, name: &str) -> Bulb {
    car.assoc(Car::bulb)
        .create(Bulb::new().set(Bulb::name, name.to_owned()))
        .on(tx)
        .await
        .unwrap()
}

// ---- belongs_to ---------------------------------------------------------------------------

async fn bulb_setup(cx: &Cx) -> (Transaction<'_>, Car, Bulb) {
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let bulb = create_bulb(&tx, &car, "for belongs_to deprecated test suite").await;
    (tx, car, bulb)
}

#[tokio::test]
async fn associations__belongs_to_associations__test_association() {
    let cx = Cx::new(CARS).await;
    let (tx, _car, bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    bulb.related(Bulb::car).first().on(&tx).await.unwrap();
    check("L1987", &reported(&drain(&uses), "Bulb", "car"));
    let found = bulb
        .related(Bulb::deprecated_car)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1991",
        &deprecated(
            &drain(&uses),
            "Bulb",
            "deprecated_car",
            method("deprecated_car"),
        ),
    );
    check("L1992", &found);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_association_2() {
    let cx = Cx::new(CARS).await;
    let (tx, _car, bulb) = bulb_setup(&cx).await;
    let car = Car::new().create().on(&tx).await.unwrap();
    let uses = watch(&cx);
    bulb.assoc(Bulb::car).set(&car).on(&tx).await.unwrap();
    check("L1999", &reported(&drain(&uses), "Bulb", "car"));
    let bulb = bulb
        .assoc(Bulb::deprecated_car)
        .set(&car)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2003",
        &deprecated(
            &drain(&uses),
            "Bulb",
            "deprecated_car",
            method("deprecated_car="),
        ),
    );
    // `assert_same car, @bulb.deprecated_car`: a read answers a new value of the same row.
    let found = bulb
        .related(Bulb::deprecated_car)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("the assigned car");
    check_held(
        "L2006",
        &["assert_same"],
        found == car.reload().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_build_association() {
    let cx = Cx::new(CARS).await;
    let (tx, _car, bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    let _ = bulb.assoc(Bulb::car).build_on(Car::new(), &tx).unwrap();
    check("L2037", &reported(&drain(&uses), "Bulb", "car"));
    let built: loco_orm::write::Built<Car> = bulb
        .assoc(Bulb::deprecated_car)
        .build_on(Car::new(), &tx)
        .unwrap();
    check(
        "L2041",
        &deprecated(
            &drain(&uses),
            "Bulb",
            "deprecated_car",
            UseContext::Method(loco_orm::MethodKind::Build),
        ),
    );
    drop(built);
    unchecked(
        "L2042",
        &["assert_instance_of"],
        "the relation's type makes `build` answer a `Car`",
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create_association() {
    let cx = Cx::new(CARS).await;
    let (tx, _car, bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    bulb.assoc(Bulb::car)
        .create(Car::new())
        .on(&tx)
        .await
        .unwrap();
    check("L2047", &reported(&drain(&uses), "Bulb", "car"));
    let (_, created) = bulb
        .assoc(Bulb::deprecated_car)
        .create(Car::new())
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2051",
        &deprecated(
            &drain(&uses),
            "Bulb",
            "deprecated_car",
            method("create_deprecated_car"),
        ),
    );
    check("L2052", &(*created.id.get() > 0));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_create_association_2() {
    let cx = Cx::new(CARS).await;
    let (tx, _car, bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    bulb.assoc(Bulb::car)
        .create(Car::new())
        .on(&tx)
        .await
        .unwrap();
    check("L2057", &reported(&drain(&uses), "Bulb", "car"));
    let (_, created) = bulb
        .assoc(Bulb::deprecated_car)
        .create(Car::new())
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2061",
        &deprecated(
            &drain(&uses),
            "Bulb",
            "deprecated_car",
            method("create_deprecated_car"),
        ),
    );
    check("L2062", &(*created.id.get() > 0));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_touch_notifies_on_creation_not_deprecated() {
    let cx = Cx::new(CARS).await;
    let (tx, car, _bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    create_bulb(&tx, &car, "for belongs_to deprecated test suite").await;
    check("L2101", &reported(&drain(&uses), "Bulb", "car"));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_touch_notifies_on_creation_deprecated() {
    let cx = Cx::new(CARS).await;
    let (tx, car, _bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    create_bulb(&tx, &car, "for belongs_to deprecated test suite").await;
    check(
        "L2107",
        &deprecated(&drain(&uses), "Bulb", "deprecated_car", UseContext::Touch),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_touch_notifies_on_update() {
    let cx = Cx::new(CARS).await;
    let (tx, _car, bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    let edited = bulb
        .change()
        .set(Bulb::name, "edited".to_owned())
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L2113", &reported(&drain(&uses), "Bulb", "car"));
    let updated = edited
        .change()
        .set(Bulb::name, "again".to_owned())
        .update()
        .on(&tx)
        .await;
    check(
        "L2118",
        &deprecated(&drain(&uses), "Bulb", "deprecated_car", UseContext::Touch),
    );
    check("L2117", &updated.is_ok());
}

// ---- has_many -----------------------------------------------------------------------------

/// Rows as the records of the `DATS` classes.
fn dats<M: loco_orm_conformance::ser::Ser>(rows: &[M]) -> serde_json::Value {
    let mut rows = rows.ser();
    for row in rows.as_array_mut().into_iter().flatten() {
        let class = row["__record"].as_str().unwrap_or_default();
        row["__record"] =
            serde_json::json!(format!("DATS::{}", class.trim_start_matches("DATS::")));
    }
    rows
}

#[tokio::test]
async fn associations__has_many_associations__test_association() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let uses = watch(&cx);
    car.related(Car::tires).all().on(&tx).await.unwrap();
    check("L3331", &reported(&drain(&uses), "Car", "tires"));
    let tires = car
        .related(Car::deprecated_tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L3335",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_tires",
            method("deprecated_tires"),
        ),
    );
    check(
        "L3336",
        &serde_json::json!({"__relation": "DATS::Tire", "records": dats(&tires)}),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_association_2() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let uses = watch(&cx);
    let mut tires = car
        .assoc(Car::tires)
        .replace_with(&[], [Tire::new()])
        .on(&tx)
        .await
        .unwrap();
    check("L3343", &reported(&drain(&uses), "Car", "tires"));
    let tire = tires.pop().unwrap();
    car.assoc(Car::deprecated_tires)
        .replace(std::slice::from_ref(&tire))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L3347",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_tires",
            method("deprecated_tires="),
        ),
    );
    let tires = car.related(Car::deprecated_tires).all().on(&tx).await;
    check(
        "L3350",
        &serde_json::json!({"__relation": "DATS::Tire", "records": dats(&tires.unwrap())}),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_singular_association_ids() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let uses = watch(&cx);
    car.assoc(Car::tires).ids().on(&tx).await.unwrap();
    check("L3354", &reported(&drain(&uses), "Car", "tires"));
    let ids = car
        .assoc(Car::deprecated_tires)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L3358",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_tires",
            method("deprecated_tire_ids"),
        ),
    );
    check("L3359", &ids.iter().map(|id| *id.get()).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__has_many_associations__test_singular_association_ids_2() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let tire = car
        .assoc(Car::tires)
        .create(Tire::new())
        .on(&tx)
        .await
        .unwrap();
    let uses = watch(&cx);
    car.assoc(Car::tires)
        .set_ids([tire.id])
        .on(&tx)
        .await
        .unwrap();
    check("L3366", &reported(&drain(&uses), "Car", "tires"));
    car.assoc(Car::deprecated_tires)
        .set_ids([tire.id])
        .on(&tx)
        .await
        .unwrap();
    check(
        "L3370",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_tires",
            method("deprecated_tire_ids="),
        ),
    );
    let ids = car.assoc(Car::deprecated_tires).ids().on(&tx).await;
    let ids: Vec<i64> = ids.unwrap().iter().map(|id| *id.get()).collect();
    check("L3373", &ids);
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_not_deprecated() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let uses = watch(&cx);
    let id = car.id;
    car.destroy().on(&tx).await.unwrap();
    check("L3377", &reported(&drain(&uses), "Car", "tires"));
    check("L3380", &Car::find(id).on(&tx).await.is_err());
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_deprecated() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let uses = watch(&cx);
    let id = car.id;
    car.destroy().on(&tx).await.unwrap();
    check(
        "L3384",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_tires",
            UseContext::Dependent,
        ),
    );
    check("L3387", &Car::find(id).on(&tx).await.is_err());
}

// ---- has_one ------------------------------------------------------------------------------

#[tokio::test]
async fn associations__has_one_associations__test_association() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    create_bulb(&tx, &car, "for has_one deprecated test suite").await;
    let uses = watch(&cx);
    car.related(Car::bulb).first().on(&tx).await.unwrap();
    check("L1076", &reported(&drain(&uses), "Car", "bulb"));
    let found = car
        .related(Car::deprecated_bulb)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1081", &found);
    check(
        "L1080",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_bulb",
            method("deprecated_bulb"),
        ),
    );
}

#[tokio::test]
async fn associations__has_one_associations__test_association_2() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let bulb = Bulb::new().create().on(&tx).await.unwrap();
    let uses = watch(&cx);
    car.assoc(Car::bulb).set(&bulb).on(&tx).await.unwrap();
    check("L1088", &reported(&drain(&uses), "Car", "bulb"));
    car.assoc(Car::deprecated_bulb)
        .set(&bulb)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1092",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_bulb",
            method("deprecated_bulb="),
        ),
    );
    let held = car
        .related(Car::deprecated_bulb)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1095", &held);
}

#[tokio::test]
async fn associations__has_one_associations__test_build_association() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let uses = watch(&cx);
    let _ = car.assoc(Car::bulb).build_on(Bulb::new(), &tx).unwrap();
    check("L1130", &reported(&drain(&uses), "Car", "bulb"));
    let built: loco_orm::write::Built<Bulb> = car
        .assoc(Car::deprecated_bulb)
        .build_on(Bulb::new(), &tx)
        .unwrap();
    check(
        "L1134",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_bulb",
            UseContext::Method(loco_orm::MethodKind::Build),
        ),
    );
    check("L1135", &class_of(&built));
}

#[tokio::test]
async fn associations__has_one_associations__test_create_association_2() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let uses = watch(&cx);
    car.assoc(Car::bulb)
        .create(Bulb::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1140", &reported(&drain(&uses), "Car", "bulb"));
    let created = car
        .assoc(Car::deprecated_bulb)
        .create(Bulb::new())
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1144",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_bulb",
            method("create_deprecated_bulb"),
        ),
    );
    check("L1145", &(*created.id.get() > 0));
}

#[tokio::test]
async fn associations__has_one_associations__test_create_association_3() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let uses = watch(&cx);
    car.assoc(Car::bulb)
        .create(Bulb::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1150", &reported(&drain(&uses), "Car", "bulb"));
    car.assoc(Car::deprecated_bulb)
        .create(Bulb::new())
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1154",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_bulb",
            method("create_deprecated_bulb"),
        ),
    );
    let found = car
        .related(Car::deprecated_bulb)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1157", &found.is_some());
}

#[tokio::test]
async fn associations__has_one_associations__test_parent_destroy_not_deprecated() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    create_bulb(&tx, &car, "for has_one deprecated test suite").await;
    let uses = watch(&cx);
    let id = car.id;
    car.destroy().on(&tx).await.unwrap();
    check("L1163", &reported(&drain(&uses), "Car", "bulb"));
    check("L1166", &Car::find(id).on(&tx).await.is_err());
}

#[tokio::test]
async fn associations__has_one_associations__test_parent_destroy_deprecated() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    let bulb = create_bulb(&tx, &car, "for has_one deprecated test suite").await;
    let uses = watch(&cx);
    let (car_id, bulb_id) = (car.id, bulb.id);
    car.destroy().on(&tx).await.unwrap();
    check(
        "L1173",
        &deprecated(
            &drain(&uses),
            "Car",
            "deprecated_bulb",
            UseContext::Dependent,
        ),
    );
    check("L1176", &Car::find(car_id).on(&tx).await.is_err());
    check("L1177", &Bulb::find(bulb_id).on(&tx).await.is_err());
}

// ---- has_many :through, has_one :through ---------------------------------------------------

async fn first_author(tx: &impl Executor) -> Author {
    Author::query()
        .order(Author::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn associations__has_many_through_associations__test_the_has_many_itself_is_deprecated() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::comments)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1761", &reported(&drain(&uses), "Author", "comments"));
    author
        .related(Author::deprecated_has_many_through)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1765",
        &deprecated(
            &drain(&uses),
            "Author",
            "deprecated_has_many_through",
            method("deprecated_has_many_through"),
        ),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_the_through_association_is_deprecated() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::deprecated_through)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1771",
        &deprecated(
            &drain(&uses),
            "Author",
            "deprecated_posts",
            through("deprecated_through", "Author"),
        ),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_the_source_association_is_deprecated() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::deprecated_source)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1777",
        &deprecated(
            &drain(&uses),
            "Post",
            "deprecated_comments",
            through("deprecated_source", "Author"),
        ),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_all_deprecated() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::deprecated_all)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L1783",
        &deprecated(&seen, "Author", "deprecated_all", method("deprecated_all")),
    );
    check(
        "L1787",
        &deprecated(
            &seen,
            "Author",
            "deprecated_posts",
            through("deprecated_all", "Author"),
        ),
    );
    check(
        "L1791",
        &deprecated(
            &seen,
            "Post",
            "deprecated_comments",
            through("deprecated_all", "Author"),
        ),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_deprecated_nested_association() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::deprecated_nested)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1797",
        &deprecated(
            &drain(&uses),
            "Author",
            "deprecated_author_favorites",
            through("deprecated_nested", "Author"),
        ),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_the_has_one_itself_is_deprecated() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::comment)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L493", &reported(&drain(&uses), "Author", "comment"));
    author
        .related(Author::deprecated_has_one_through)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L497",
        &deprecated(
            &drain(&uses),
            "Author",
            "deprecated_has_one_through",
            method("deprecated_has_one_through"),
        ),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_the_through_association_is_deprecated() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::deprecated_through1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L503",
        &deprecated(
            &drain(&uses),
            "Author",
            "deprecated_post",
            through("deprecated_through1", "Author"),
        ),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_the_source_association_is_deprecated() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::deprecated_source1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L509",
        &deprecated(
            &drain(&uses),
            "Post",
            "deprecated_comment",
            through("deprecated_source1", "Author"),
        ),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_all_deprecated() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::deprecated_all1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L515",
        &deprecated(
            &seen,
            "Author",
            "deprecated_all1",
            method("deprecated_all1"),
        ),
    );
    check(
        "L519",
        &deprecated(
            &seen,
            "Author",
            "deprecated_post",
            through("deprecated_all1", "Author"),
        ),
    );
    check(
        "L523",
        &deprecated(
            &seen,
            "Post",
            "deprecated_comment",
            through("deprecated_all1", "Author"),
        ),
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_deprecated_nested_association() {
    let cx = Cx::new(AUTHORS).await;
    let tx = cx.tx().await;
    let author = first_author(&tx).await;
    let uses = watch(&cx);
    author
        .related(Author::deprecated_nested1)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L529",
        &deprecated(
            &drain(&uses),
            "Author",
            "deprecated_author_favorite",
            through("deprecated_nested1", "Author"),
        ),
    );
}

// ---- has_and_belongs_to_many --------------------------------------------------------------

const CATEGORIES: &[&str] = &["categories"];

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_2() {
    let cx = Cx::new(CATEGORIES).await;
    let tx = cx.tx().await;
    let category = Category::query()
        .order(Category::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let post = Post::new()
        .set(Post::title, "Title".to_owned())
        .set(Post::body, "Body".to_owned())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let uses = watch(&cx);
    category
        .assoc(Category::posts)
        .replace(std::slice::from_ref(&post))
        .on(&tx)
        .await
        .unwrap();
    check("L1024", &reported(&drain(&uses), "Category", "posts"));
    category
        .assoc(Category::deprecated_posts)
        .replace(std::slice::from_ref(&post))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1028",
        &deprecated(
            &drain(&uses),
            "Category",
            "deprecated_posts",
            method("deprecated_posts="),
        ),
    );
    // `assert_equal [post], @category.deprecated_posts`: the id is the sequence's, so the rows are compared here.
    let posts = category
        .related(Category::deprecated_posts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ids: Vec<_> = posts.iter().map(|post| post.id).collect();
    check_held("L1031", &["assert_equal"], ids == [post.id]);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_singular_association_ids_2() {
    let cx = Cx::new(CATEGORIES).await;
    let tx = cx.tx().await;
    let category = Category::query()
        .order(Category::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let post = Post::new()
        .set(Post::title, "Title".to_owned())
        .set(Post::body, "Body".to_owned())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let uses = watch(&cx);
    category
        .assoc(Category::posts)
        .set_ids([post.id])
        .on(&tx)
        .await
        .unwrap();
    check("L1047", &reported(&drain(&uses), "Category", "posts"));
    category
        .assoc(Category::deprecated_posts)
        .set_ids([post.id])
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1051",
        &deprecated(
            &drain(&uses),
            "Category",
            "deprecated_posts",
            method("deprecated_post_ids="),
        ),
    );
    // `assert_equal [post.id], @category.deprecated_post_ids`: the id is the sequence's.
    let ids = category
        .assoc(Category::deprecated_posts)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check_held("L1054", &["assert_equal"], ids == [post.id]);
}

// ---- nested attributes (`nested_attributes_test.rb`, unit XI, D2807) -----------------------------------------

mod nested {
    use super::*;
    use loco_orm::MethodKind;
    use loco_orm_conformance::ar::assoc::xi::{NBulbParams, NCar, NTireParams};

    fn assigned(seen: &[AssociationUse], association: &str) -> bool {
        seen.iter().any(|u| {
            u.association == association
                && u.model == "NCar"
                && u.context == UseContext::Method(MethodKind::NestedAttributes)
        })
    }

    /// `@car.tires_attributes = [{}]` then `@car.deprecated_tires_attributes = [{}]` (`:1261`).
    #[tokio::test]
    async fn nested_attributes__test_has_many() {
        let cx = Cx::new(CARS).await;
        let tx = cx.tx().await;
        let car = NCar::query()
            .order(NCar::id)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let uses = watch(&cx);
        let params: NestedMany<NTireParams> = serde_json::from_str("[{}]").unwrap();
        Graph::of(&car)
            .nested(NCar::tires, params.clone())
            .save()
            .on(&tx)
            .await
            .unwrap();
        check_held("L1262", &["refute"], !assigned(&drain(&uses), "tires"));
        Graph::of(&car)
            .nested(NCar::deprecated_tires, params)
            .save()
            .on(&tx)
            .await
            .unwrap();
        check_held(
            "L1266",
            &["assert"],
            assigned(&drain(&uses), "deprecated_tires"),
        );
        let tires = car
            .related(NCar::deprecated_tires)
            .all()
            .on(&tx)
            .await
            .unwrap();
        check_held("L1270", &["assert"], !tires.is_empty());
    }

    /// `@car.bulb_attributes = {..}` then `@car.deprecated_bulb_attributes = {..}` (`:1273`).
    #[tokio::test]
    async fn nested_attributes__test_has_one() {
        let cx = Cx::new(CARS).await;
        let tx = cx.tx().await;
        let car = NCar::query()
            .order(NCar::id)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let uses = watch(&cx);
        let params: NBulbParams =
            serde_json::from_str(r#"{"name": "name for deprecated nested attributes"}"#).unwrap();
        Graph::of(&car)
            .nested(NCar::bulb, params.clone())
            .save()
            .on(&tx)
            .await
            .unwrap();
        check_held("L1274", &["refute"], !assigned(&drain(&uses), "bulb"));
        Graph::of(&car)
            .nested(NCar::deprecated_bulb, params)
            .save()
            .on(&tx)
            .await
            .unwrap();
        check_held(
            "L1278",
            &["assert"],
            assigned(&drain(&uses), "deprecated_bulb"),
        );
        let bulb = car
            .related(NCar::deprecated_bulb)
            .first()
            .on(&tx)
            .await
            .unwrap();
        check_held(
            "L1282",
            &["assert"],
            bulb.and_then(|b| b.name).as_deref() == Some("name for deprecated nested attributes"),
        );
    }
}

// ---- reload_<association> / reset_<association> (unit XA, D2007) -----------------------------------
// There is no association cache to drop, so `reset_x` only reports the deprecated use and the next
// read is a query; `reload_x` reads again. What Rails' tests observe (the use reported with its
// context, and the edited name read back) is the same.

const fn reload_ctx() -> UseContext {
    UseContext::Method(loco_orm::MethodKind::Reload)
}

const fn reset_ctx() -> UseContext {
    UseContext::Method(loco_orm::MethodKind::Reset)
}

#[tokio::test]
async fn associations__belongs_to_associations__test_reload_association() {
    let cx = Cx::new(CARS).await;
    let (tx, _car, bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    bulb.assoc(Bulb::car).reload().on(&tx).await.unwrap();
    check("L2010", &reported(&drain(&uses), "Bulb", "car"));
    let cached = bulb
        .related(Bulb::deprecated_car)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let new_name = format!("{} edited", cached.name.clone().unwrap_or_default());
    loco_orm::raw::execute(&format!("UPDATE cars SET name = '{new_name}'"))
        .run()
        .on(&tx)
        .await
        .unwrap();
    drain(&uses);
    let reloaded = bulb
        .assoc(Bulb::deprecated_car)
        .reload()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L2016",
        &deprecated(&drain(&uses), "Bulb", "deprecated_car", reload_ctx()),
    );
    check("L2017", &reloaded.name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_reset_association() {
    let cx = Cx::new(CARS).await;
    let (tx, _car, bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    bulb.assoc(Bulb::car).reset(&tx).unwrap();
    check("L2022", &reported(&drain(&uses), "Bulb", "car"));
    let cached = bulb
        .related(Bulb::deprecated_car)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let new_name = format!("{} edited", cached.name.clone().unwrap_or_default());
    loco_orm::raw::execute(&format!("UPDATE cars SET name = '{new_name}'"))
        .run()
        .on(&tx)
        .await
        .unwrap();
    drain(&uses);
    bulb.assoc(Bulb::deprecated_car).reset(&tx).unwrap();
    check(
        "L2029",
        &deprecated(&drain(&uses), "Bulb", "deprecated_car", reset_ctx()),
    );
    let after = bulb
        .related(Bulb::deprecated_car)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L2033", &after.name);
}

#[tokio::test]
async fn associations__has_one_associations__test_reload_association_2() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    create_bulb(&tx, &car, "for has_one deprecated test suite").await;
    let uses = watch(&cx);
    car.assoc(Car::bulb).reload().on(&tx).await.unwrap();
    check("L1101", &reported(&drain(&uses), "Car", "bulb"));
    let cached = car
        .related(Car::deprecated_bulb)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let new_name = format!("{} edited", cached.name.clone().unwrap_or_default());
    loco_orm::raw::execute(&format!("UPDATE bulbs SET name = '{new_name}'"))
        .run()
        .on(&tx)
        .await
        .unwrap();
    drain(&uses);
    let reloaded = car
        .assoc(Car::deprecated_bulb)
        .reload()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1108",
        &deprecated(&drain(&uses), "Car", "deprecated_bulb", reload_ctx()),
    );
    check("L1109", &reloaded.name);
}

#[tokio::test]
async fn associations__has_one_associations__test_reset_association_2() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    create_bulb(&tx, &car, "for has_one deprecated test suite").await;
    let uses = watch(&cx);
    car.assoc(Car::bulb).reset(&tx).unwrap();
    check("L1116", &reported(&drain(&uses), "Car", "bulb"));
    let cached = car
        .related(Car::deprecated_bulb)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let new_name = format!("{} edited", cached.name.clone().unwrap_or_default());
    loco_orm::raw::execute(&format!("UPDATE bulbs SET name = '{new_name}'"))
        .run()
        .on(&tx)
        .await
        .unwrap();
    drain(&uses);
    car.assoc(Car::deprecated_bulb).reset(&tx).unwrap();
    check(
        "L1123",
        &deprecated(&drain(&uses), "Car", "deprecated_bulb", reset_ctx()),
    );
    let after = car
        .related(Car::deprecated_bulb)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1126", &after.name);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_association_changed() {
    let cx = Cx::new(CARS).await;
    let (tx, _car, bulb) = bulb_setup(&cx).await;
    let uses = watch(&cx);
    bulb.change()
        .association_changed_on(Bulb::car, &tx)
        .unwrap();
    check("L2067", &reported(&drain(&uses), "Bulb", "car"));
    let changed = bulb
        .change()
        .association_changed_on(Bulb::deprecated_car, &tx)
        .unwrap();
    check(
        "L2071",
        &deprecated(
            &drain(&uses),
            "Bulb",
            "deprecated_car",
            UseContext::Method(loco_orm::MethodKind::Changed),
        ),
    );
    check("L2072", &!changed);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_association_previously_changed() {
    let cx = Cx::new(CARS).await;
    let tx = cx.tx().await;
    let car = first_car(&tx).await;
    // `@car.create_bulb!(..)`: the save that gives the bulb its car.
    let saved = Graph::create(
        Bulb::new()
            .set(
                Bulb::name,
                "for belongs_to deprecated test suite".to_owned(),
            )
            .set(Bulb::car_id, car.id),
    )
    .save_saved()
    .on(&tx)
    .await
    .unwrap();
    let uses = watch(&cx);
    saved
        .association_previously_changed_on(Bulb::car, &tx)
        .unwrap();
    check("L2077", &reported(&drain(&uses), "Bulb", "car"));
    let previously = saved
        .association_previously_changed_on(Bulb::deprecated_car, &tx)
        .unwrap();
    check(
        "L2081",
        &deprecated(
            &drain(&uses),
            "Bulb",
            "deprecated_car",
            UseContext::Method(loco_orm::MethodKind::PreviouslyChanged),
        ),
    );
    check("L2082", &previously);
}

/// `@category.posts` reports nothing; `@category.deprecated_posts` reports "the method
/// `deprecated_posts` was invoked" (D3614; the habtm read, as `has_many`'s `<association>` above).
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association() {
    let cx = Cx::new(CATEGORIES).await;
    let tx = cx.tx().await;
    let category = Category::query()
        .order(Category::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let uses = watch(&cx);
    let posts = category
        .related(Category::posts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1012", &reported(&drain(&uses), "Category", "posts"));
    let deprecated_posts = category
        .related(Category::deprecated_posts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1016",
        &deprecated(
            &drain(&uses),
            "Category",
            "deprecated_posts",
            method("deprecated_posts"),
        ),
    );
    let ids = |posts: &[Post]| {
        let mut ids: Vec<_> = posts.iter().map(|post| post.id).collect();
        ids.sort_unstable();
        ids
    };
    check_held(
        "L1017",
        &["assert_equal"],
        ids(&posts) == ids(&deprecated_posts),
    );
}

/// `@category.post_ids` reports nothing; `deprecated_post_ids` reports its method (D3614).
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_singular_association_ids() {
    let cx = Cx::new(CATEGORIES).await;
    let tx = cx.tx().await;
    let category = Category::query()
        .order(Category::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let uses = watch(&cx);
    let ids = category.assoc(Category::posts).ids().on(&tx).await.unwrap();
    check("L1035", &reported(&drain(&uses), "Category", "posts"));
    let deprecated_ids = category
        .assoc(Category::deprecated_posts)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1039",
        &deprecated(
            &drain(&uses),
            "Category",
            "deprecated_posts",
            method("deprecated_post_ids"),
        ),
    );
    loco_orm_conformance::oracle::check_passes("L1040#0", ids == deprecated_ids);
    check("L1040#0", &deprecated_ids);
}
