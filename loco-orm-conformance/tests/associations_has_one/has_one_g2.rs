//! `associations/has_one_associations_test.rb`, unit G2 (D188): the remainder of the
//! `has_one` writers, `belongs_to ... dependent` and the polymorphic `touch` row.
//!
//! In-memory association state (a record held after a failed assignment, `pirate.ship.name =
//! nil` before the assignment, `Author.new(id:)`) has no counterpart in Loco (SPEC §12 rows
//! 6-8): those rows are `na`; the rows with a stored effect are ported on it.
use loco_orm_conformance::ar::assoc::e3::{EAccount, EFirm};
use loco_orm_conformance::ar::assoc::g2::*;
use loco_orm_conformance::ar::assoc::AsRails;
use loco_orm_conformance::ar::aw::{AwAccount, AwFirm};
use loco_orm_conformance::oracle::{check_held, check_relation_sql, check_sql_tail, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use loco_orm_conformance::sql::capture_counted;

const FIXTURES: &[&str] = &[
    "accounts",
    "companies",
    "developers",
    "pirates",
    "ships",
    "parrots",
    "drink_designers",
    "chefs",
];

/// Rails counts the `SAVEPOINT` / `RELEASE` of a write's transaction; `capture` leaves it out.
const WRAP: usize = 2;

/// `record.attributes.size`: the columns a record carries.
fn attributes<T: Ser>(record: &T) -> usize {
    record.ser()["attributes"]
        .as_object()
        .map_or(0, serde_json::Map::len)
}

#[tokio::test]
async fn associations__has_one_associations__test_with_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `account_with_select`: `-> { select("id, firm_id") }` of the whole `Account`.
    let firm = EFirm::find(1).on(&tx).await.unwrap();
    let account = firm
        .related(EFirm::account)
        .select_partial((EAccount::id, EAccount::firm_id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L70", &account.attribute_names().len());
    // A preload has no select list of its own: the relation reaches a model of the two columns.
    let loaded = SelFirm::query()
        .includes(SelFirm::account_with_select)
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    check("L71", &attributes(loaded.account_with_select().unwrap()));
}

#[tokio::test]
async fn associations__has_one_associations__test_nullification_on_destroyed_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = Developer::new()
        .set(Developer::name, "Someone")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship = Ship::new()
        .set(Ship::name, "Planet Caravan")
        .set(Ship::developer_id, developer.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    ship.clone().destroy().on(&tx).await.unwrap();
    let ship_left = Ship::query()
        .filter(Ship::id.eq(ship.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    let developer_left = Developer::query()
        .filter(Developer::id.eq(developer.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    // `assert_not_predicate x, :persisted?` records the bool asserted.
    check("L171", &!ship_left);
    check("L172", &!developer_left);
}

#[tokio::test]
async fn associations__has_one_associations__test_save_still_works_after_accessing_nil_has_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `jp.dummy_account.nil?` on a new record, then the save.
    let jp = G2Firm::new().set(G2Firm::name, "Jaded Pixel");
    let account = jp
        .clone()
        .related(G2Firm::account)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let saved = jp.create().on(&tx).await.unwrap();
    // `jp.save!` answers true: the row is there.
    let present = G2Firm::query()
        .filter(G2Firm::id.eq(saved.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L530", &(account.is_none() && present));
}

#[tokio::test]
async fn associations__has_one_associations__test_create_association_with_bang_failing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = G2Firm::new()
        .set(G2Firm::name, "GlobalMegaCorp")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let account = firm.assoc(G2Firm::account);
    let failed = account.create(Account::new()).on(&tx).await;
    check_err("L395", &failed);
    unchecked(
        "L399",
        &["refute_nil"],
        "an association holds no record that was not saved (D453)",
    );
    // `account.credit_limit = 5; account.save` is a create with the limit.
    let account = account
        .create(Account::new().set(Account::credit_limit, 5))
        .on(&tx)
        .await
        .unwrap();
    check("L402#0", &AsRails(&account));
    let firm = firm.reload().on(&tx).await.unwrap();
    let account = firm.related(G2Firm::account).first().on(&tx).await;
    check("L402#0", &account.unwrap().as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_creation_failure_replaces_existing_without_dependent_option(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::find(loco_orm_conformance::fixtures::pirates::BLACKBEARD)
        .on(&tx)
        .await
        .unwrap();
    let orig = pirate
        .related(Pirate::ship)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L590", &orig);
    // The record `create_ship` answers, as the pirate holds it.
    let new_ship = pirate
        .assoc(Pirate::ship)
        .build(Ship::new())
        .new_record(&tx)
        .await
        .unwrap();
    let created = pirate.assoc(Pirate::ship).create(Ship::new()).on(&tx).await;
    check_held(
        "L592",
        &["refute_equal"],
        created.as_ref().map_or(true, |s| s.id != orig.id),
    );
    check("L593", &new_ship);
    // `new_ship.new_record?`: no row was stored for the pirate.
    let stored = pirate.related(Pirate::ship).exists().on(&tx).await.unwrap();
    check("L594", &!stored);
    // `assert_predicate new_ship, :invalid?`: the create failed validation.
    check(
        "L595",
        &created
            .as_ref()
            .err()
            .is_some_and(|e| matches!(e, loco_orm::Error::Validation(_))),
    );
    let reloaded = Ship::find(orig.id).on(&tx).await.unwrap();
    check("L596", &reloaded.pirate_id);
    // `assert_not orig_ship.changed?` "check it was saved": the stored row lost the key, nothing else.
    let released = Ship {
        pirate_id: None,
        ..orig.clone()
    };
    check("L597", &(reloaded != released));
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_double_belongs_to_destroys_both_from_either_end(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    async fn destroyed(tx: &Transaction<'_>, room: &Room, a: &User, b: &User) -> [bool; 3] {
        let room = Room::query()
            .filter(Room::id.eq(room.id))
            .exists()
            .on(tx)
            .await
            .unwrap();
        let a = User::query()
            .filter(User::id.eq(a.id))
            .exists()
            .on(tx)
            .await
            .unwrap();
        let b = User::query()
            .filter(User::id.eq(b.id))
            .exists()
            .on(tx)
            .await
            .unwrap();
        [!room, !a, !b]
    }
    let landlord = User::new().create().on(&tx).await.unwrap();
    let tenant = User::new().create().on(&tx).await.unwrap();
    let room = Room::new()
        .set(Room::landlord_id, landlord.id)
        .set(Room::tenant_id, tenant.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    landlord.clone().destroy().on(&tx).await.unwrap();
    let [r, l, t] = destroyed(&tx, &room, &landlord, &tenant).await;
    check("L866", &r);
    check("L867", &l);
    check("L868", &t);
    let landlord = User::new().create().on(&tx).await.unwrap();
    let tenant = User::new().create().on(&tx).await.unwrap();
    let room = Room::new()
        .set(Room::landlord_id, landlord.id)
        .set(Room::tenant_id, tenant.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    tenant.clone().destroy().on(&tx).await.unwrap();
    let [r, t, l] = destroyed(&tx, &room, &tenant, &landlord).await;
    check("L876", &r);
    check("L877", &t);
    check("L878", &l);
}

// ---- rows with no counterpart (the manifest rows are `na`) and recorded gaps -------------------

#[tokio::test]
async fn associations__has_one_associations__test_nullify_on_polymorphic_association() {
    use loco_orm_conformance::ar::assoc::ah::{AhNullChef, AhNullDesigner};
    use loco_orm_conformance::ar::assoc::n1::Department;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let department = Department::new().create().on(&tx).await.unwrap();
    let designer = AhNullDesigner::new().create().on(&tx).await.unwrap();
    // `department.chefs.create!(employable: designer)`.
    let chef = AhNullChef::new()
        .set(AhNullChef::employable, designer.id)
        .set(AhNullChef::department_id, department.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L141", &chef.ser()["attributes"]["employable_id"]);
    check("L142", &chef.ser()["attributes"]["employable_type"]);
    // `designer.destroy!`: `dependent: :nullify` clears the chef's pair.
    designer.destroy().on(&tx).await.unwrap();
    let chef = chef.reload().on(&tx).await.unwrap();
    check("L147", &chef.ser()["attributes"]["employable_id"]);
    check("L148", &chef.ser()["attributes"]["employable_type"]);
}

#[tokio::test]
async fn associations__has_one_associations__test_replacing_a_polymorphic_has_one_nullifies_the_type_column(
) {
    use loco_orm_conformance::ar::assoc::ah::{AhStaleChild, AhStaleOwner};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let owner = AhStaleOwner::new().create().on(&tx).await.unwrap();
    let child = AhStaleChild::new().create().on(&tx).await.unwrap();
    // `owner.stale_type_child = child`.
    owner
        .assoc(AhStaleOwner::stale_type_child)
        .set(&child)
        .on(&tx)
        .await
        .unwrap();
    let stored = child.reload().on(&tx).await.unwrap();
    check(
        "L157",
        &stored.ser()["attributes"]["poly_human_without_inverse_id"],
    );
    check(
        "L158",
        &stored.ser()["attributes"]["poly_human_without_inverse_type"],
    );
    // `owner.stale_type_child = nil`.
    owner
        .assoc(AhStaleOwner::stale_type_child)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    let cleared = child.reload().on(&tx).await.unwrap();
    check(
        "L163",
        &cleared.ser()["attributes"]["poly_human_without_inverse_id"],
    );
    check(
        "L164",
        &cleared.ser()["attributes"]["poly_human_without_inverse_type"],
    );
}

#[tokio::test]
async fn associations__has_one_associations__test_with_polymorphic_has_one_with_custom_columns_name(
) {
    use loco_orm_conformance::ar::hc;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = hc::ImagePost::new()
        .set(hc::ImagePost::title, "foo")
        .set(hc::ImagePost::body, "bar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let image = hc::Image::new().create().on(&tx).await.unwrap();
    let image = post
        .assoc(hc::ImagePost::main_image)
        .set(&image)
        .on(&tx)
        .await
        .unwrap();
    let post = hc::ImagePost::find(post.id).on(&tx).await.unwrap();
    check(
        "L793",
        &post
            .related(hc::ImagePost::main_image)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(crate::common::model_of),
    );
    let image = hc::Image::query()
        .includes(hc::Image::imageable)
        .preload_onto(vec![image])
        .on(&tx)
        .await
        .unwrap()
        .remove(0);
    // `image.imageable` of the image as the assignment left it, not read again. The loaded reference answers the post (a missing one is the value `null`, a mismatch).
    match image.imageable() {
        Some(hc::img::ImageableRecord::Post(post)) => check("L794", post),
        None => check("L794", &Option::<i64>::None),
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_association_attributes_are_available_to_after_initialize(
) {
    use loco_orm_conformance::ar::assoc::cb::{CbBulb, CbCar, BULB_CAR_ID};
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = CbCar::new()
        .set(CbCar::name, "honda")
        .create()
        .on(&tx)
        .await
        .unwrap();
    car.assoc(CbCar::bulb)
        .create(CbBulb::new().set(CbBulb::name, "defaulty"))
        .on(&tx)
        .await
        .unwrap();
    let seen = BULB_CAR_ID.lock().unwrap().take();
    check("L713", &seen);
}

#[tokio::test]
async fn associations__has_one_associations__test_association_enum_works_properly() {
    use loco_orm_conformance::int_enums::BookStatus;
    let cx = Cx::new(&["authors", "author_addresses", "books"]).await;
    let tx = cx.tx().await;
    let author = SpecialAuthor::new()
        .set(SpecialAuthor::name, "Test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = SpecialBook::new()
        .set(SpecialBook::status, BookStatus::Published)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = author
        .assoc(SpecialAuthor::book)
        .set(&book)
        .on(&tx)
        .await
        .unwrap();
    check("L904", &book.status);
    // `assert_not_equal 0, SpecialAuthor.joins(:book).where(books: { status: "published" }).count`:
    // the recorded count (2) is incidental to the fixtures, the assertion is that it is not 0.
    let published = SpecialAuthor::query()
        .joins(SpecialAuthor::book)
        .filter(SpecialBook::status.eq(BookStatus::Published))
        .count()
        .on(&tx)
        .await
        .unwrap();
    check_held("L905", &["refute_equal"], published != 0);
}

#[tokio::test]
async fn associations__has_one_associations__test_association_enum_works_properly_with_nested_join()
{
    let cx = Cx::new(FIXTURES).await;
    // `joins(book: :subscription).where.not(books: { subscriptions: { subscriber_id: nil } })`
    // builds a relation and runs nothing: the SQL it renders is the value Rails recorded.
    let relation = SpecialAuthor::query()
        .joins(SpecialAuthor::book)
        .joins(SpecialBook::subscription)
        .filter(SpecialSubscription::subscriber_id.is_not_null());
    check_relation_sql("L914", &Sql::of(&relation, cx.db().dialect()));
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `company = companies(:first_firm)`, `account = Account.find(1)`, `company.account` (loaded);
    // `company.account = account` over the held target sends nothing (L721).
    let company = AwFirm::find(1).on(&tx).await.unwrap();
    let account = AwAccount::find(1).on(&tx).await.unwrap();
    let held = company
        .related(AwFirm::account)
        .take()
        .on(&tx)
        .await
        .unwrap();
    let ((), sql) = Box::pin(capture(async {
        company
            .assoc(AwFirm::account)
            .set_over(held.as_ref(), &account)
            .on(&tx)
            .await
            .unwrap();
    }))
    .await;
    // The three reads above are the setup of the Rails test; `accounts` keeps a 63/64-character
    // column loco-orm does not map, so a Rails star over it cannot be expanded and the reads are
    // not compared statement by statement (the recorded value is `assert_no_queries`).
    check("L721", &sql.statements.len());
    // `company.account = nil` destroys the account (its `before_destroy` reads the firm: the
    // `SELECT companies` of the window), then `= nil` again sends nothing (L724).
    let ((), sql) = Box::pin(capture(async {
        company
            .assoc(AwFirm::account)
            .clear_over(held.as_ref())
            .on(&tx)
            .await
            .unwrap();
        company
            .assoc(AwFirm::account)
            .clear_over(None)
            .on(&tx)
            .await
            .unwrap();
    }))
    .await;
    check_sql_tail("L724", &sql);
    // `account = Account.find(2)`; `company.account = account` with no target held: the
    // `UPDATE` of the account inside its transaction, `assert_queries_count(3)` (L726).
    let account = AwAccount::find(2).on(&tx).await.unwrap();
    let (_, sql) = Box::pin(capture(async {
        company
            .assoc(AwFirm::account)
            .set_over(None, &account)
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L726", &(sql.statements.len() + WRAP));
    // `Firm.new.account = account` (L728): an unsaved owner has no relation to write through
    // (SPEC §12 rows 6-8); its counterpart is the graph that attaches an account to a new firm,
    // which sends nothing until it is saved.
    let (_graph, sql) =
        capture(async { Graph::create(AwFirm::new()).has_one(AwFirm::account, AwAccount::new()) })
            .await;
    check("L728", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_assignment_triggers_save_on_change_on_replacing_object(
) {
    // On the pool: the assignment opens its own transaction, and Rails counts its two statements.
    let cx = Cx::isolated(FIXTURES).await;
    let tx = cx.db().clone();
    let pirate = Pirate::new()
        .set(
            Pirate::catchphrase,
            "Don' botharrr talkin' like one, savvy?",
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let old = pirate
        .assoc(Pirate::ship)
        .create(Ship::new().set(Ship::name, "old name"))
        .on(&tx)
        .await
        .unwrap();
    let new_ship = Ship::new()
        .set(Ship::name, "new name")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `pirate.ship = new_ship` with the old ship held: the old one is nullified, the new one saved.
    let (stored, sql, control) = Box::pin(capture_counted(async {
        pirate
            .assoc(Pirate::ship)
            .set_over(Some(&old), &new_ship)
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check(
        "L752/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check("L757", &Ship::find(stored.id).on(&tx).await.unwrap().name);
}
