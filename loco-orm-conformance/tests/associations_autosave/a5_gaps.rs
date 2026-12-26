//! Rows of unit A5 (D164) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "the #[model] params struct derives PartialEq over all-Eq fields; test code"
)]
use crate::habtm::each_habtm_class;
use loco_orm::error::ErrorKind;
use loco_orm::messages::Messages;
use loco_orm_conformance::ar::assoc::a5;
use loco_orm_conformance::ar::au::{seed_next_id, take_ship_log, AuBird, AuParrot, AuPirate};
use loco_orm_conformance::ar::vi::{
    ViAccount, ViFamousPirate, ViFamousPirateContext, ViFamousShip, ViFirm, ViFirmContext,
    ViJobPerson, ViJobReference, ViParrot, ViPerson, ViPirate, ViReference,
};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::oracle::{check_passes, known_gap, use_class};
use loco_orm_conformance::prelude::*;

const CATCH: &str = "Don' botharrr talkin' like one, savvy?";
use loco_orm_conformance::ar::cr::{CrAuthor, CrBook, CrOrder, CrOrderAgreement};
use loco_orm_conformance::ser::Ser;

/// A Rails relation value: `{__relation, records}`.
fn rel_of<T: Ser>(class: &str, rows: &[T]) -> serde_json::Value {
    serde_json::json!({ "__relation": class, "records": rows.ser() })
}

#[tokio::test]
async fn autosave_association__test_composite_primary_key_autosave() {
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    // `Cpk::Order.create!(id: [1, 2], book: Cpk::Book.new(title: "Book", id: [3, 4]))`: the child
    // takes the owner's whole key, `(shop_id, order_id)`, and the counter cache counts it.
    let order = Graph::create(CrOrder::new().set(CrOrder::shop_id, 1).set(CrOrder::id, 2))
        .has_one(
            CrOrder::book,
            CrBook::new()
                .set(CrBook::author_id, Id::new(3))
                .set(CrBook::id, 4)
                .set(CrBook::title, "Book"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let order = order.reload().on(&tx).await.unwrap();
    check("L570", &order);
}

#[tokio::test]
async fn autosave_association__test_errors_details_with_error_on_base_should_be_indexed_when_passed_as_array(
) {
    let _cx = Cx::new(&[]).await;
    // `person.references = [reference_valid, reference_invalid]`, `index_errors: true`
    let valid = || ViReference::new().set(ViReference::favorite, true);
    let invalid = || ViReference::new().set(ViReference::favorite, false);
    check("L682", &valid().validate().is_ok());
    check("L683", &invalid().validate().is_err());
    let graph = Graph::create(ViPerson::new().set(ViPerson::first_name, "Person"))
        .has_many(ViPerson::references, valid())
        .has_many(ViPerson::references, invalid())
        .index_errors();
    let outcome = graph.validate();
    check("L684", &outcome.is_err());
    let errors = outcome.unwrap_err();
    let on_base = || {
        errors
            .details()
            .filter(|(name, _, _)| *name == "references[1].base")
    };
    check(
        "L685",
        &on_base()
            .map(|(_, _, message)| serde_json::json!({ ":error": message }))
            .collect::<Vec<_>>(),
    );
    check("L686", &on_base().map(|(_, _, message)| message).next());
    check("L687", &errors.full_messages());
}

#[tokio::test]
async fn autosave_association__test_indexed_errors_should_be_properly_translated() {
    let _cx = Cx::new(&[]).await;
    // `activerecord.errors.models."person/references".format: "%{message}"`
    let messages = Messages::new().relation_format(ViJobPerson::references, "%{message}");
    let valid = || {
        ViJobReference::new()
            .set(ViJobReference::favorite, true)
            .set(ViJobReference::job_id, 1)
    };
    let invalid = || ViJobReference::new().set(ViJobReference::favorite, false);
    check("L729", &valid().validate().is_ok());
    check("L730", &invalid().validate().is_err());
    let outcome = Graph::create(ViJobPerson::new().set(ViJobPerson::first_name, "Person"))
        .has_many(ViJobPerson::references, valid())
        .has_many(ViJobPerson::references, invalid())
        .index_errors()
        .validate();
    check("L731", &outcome.is_err());
    check(
        "L732",
        &messages.full_messages_in(ViJobPerson::references, &outcome.unwrap_err()),
    );
}

#[tokio::test]
async fn autosave_association__test_indexed_errors_on_base_attribute_should_be_properly_translated()
{
    let _cx = Cx::new(&[]).await;
    // `activerecord.attributes.person.reference: "Super reference"` and
    // `activerecord.attributes.reference.base: ""`
    let messages = Messages::new()
        .relation_name(ViJobPerson::reference, "Super reference")
        .nested_attribute_name(ViJobPerson::reference, "base", "");
    // `validates :reference, presence: true`: nothing attached
    let bare = || Graph::create(ViJobPerson::new().set(ViJobPerson::first_name, "Person"));
    let blank = bare().validate_presence_of(ViJobPerson::reference);
    check("L774", &blank.is_err());
    check(
        "L775",
        &messages.full_messages_in(ViJobPerson::reference, &blank.unwrap_err()),
    );
    // `p.reference = reference.new(favorite: false)`
    let invalid = ViJobReference::new().set(ViJobReference::favorite, false);
    check("L780", &invalid.validate().is_err());
    let graph = bare().has_one(ViJobPerson::reference, invalid);
    let outcome = graph.validate();
    check("L781", &outcome.is_err());
    check(
        "L782",
        &messages.full_messages_in(ViJobPerson::reference, &outcome.unwrap_err()),
    );
}

#[tokio::test]
async fn autosave_association__test_assign_ids_with_belongs_to_cpk_model() {
    let cx = Cx::new(&["cpk_order_agreements", "cpk_orders"]).await;
    let tx = cx.tx().await;
    // `cpk_orders(:cpk_groceries_order_1)`, `cpk_order_agreements(:order_agreement_one / _two)`
    let order = CrOrder::find((979_687_674, 885_633_525))
        .on(&tx)
        .await
        .unwrap();
    let agreements = [
        Id::<CrOrderAgreement>::new(272_881_403),
        Id::new(1_004_919_405),
    ];
    // L987 `assert_empty order.order_agreements` records the relation's SQL text.
    let (rows, sql) = capture(order.related(CrOrder::order_agreements).all().on(&tx)).await;
    check_relation_sql("L987", &sql);
    if !rows.unwrap().is_empty() {
        panic!("the order already has agreements");
    }
    // `order.order_agreement_ids = order_agreements; order.save; order.reload`
    order
        .assoc(CrOrder::order_agreements)
        .set_ids(agreements)
        .on(&tx)
        .await
        .unwrap();
    let order = order.reload().on(&tx).await.unwrap();
    let held = order
        .related(CrOrder::order_agreements)
        .order(CrOrderAgreement::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L993", &held.iter().map(|a| a.id).collect::<Vec<_>>());
    check("L994", &held.len());
    check("L995", &rel_of("Cpk::OrderAgreement", &held));
}

#[tokio::test]
async fn autosave_association__test_assign_ids_with_cpk_for_two_models() {
    let cx = Cx::new(&["cpk_books", "cpk_orders"]).await;
    let tx = cx.tx().await;
    // `cpk_books(:cpk_great_author_first_book / _second_book)`, `cpk_orders(:cpk_groceries_order_1)`
    let order = CrOrder::find((979_687_674, 885_633_525))
        .on(&tx)
        .await
        .unwrap();
    let book_ids = [
        (Id::<CrAuthor>::new(550_090_038), 342_015_473),
        (Id::new(550_090_038), 385_957_113),
    ];
    // L1002 `assert_empty order.books`: the loaded relation holds no record.
    let before = order
        .related(CrOrder::books)
        .order(CrBook::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1002",
        &rel_of(
            "Cpk::Book",
            &before.iter().map(|b| &**b).collect::<Vec<&CrBook>>(),
        ),
    );
    order
        .assoc(CrOrder::books)
        .set_ids(book_ids)
        .on(&tx)
        .await
        .unwrap();
    let order = order.reload().on(&tx).await.unwrap();
    let held = order
        .related(CrOrder::books)
        .order(CrBook::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1008",
        &held.iter().map(|b| (b.author_id, b.id)).collect::<Vec<_>>(),
    );
    check("L1009", &held.len());
    check(
        "L1010",
        &rel_of(
            "Cpk::Book",
            &held.iter().map(|b| &**b).collect::<Vec<&CrBook>>(),
        ),
    );
    check(
        "L1011",
        &rel_of(
            "Cpk::Book",
            &held.iter().map(|b| &**b).collect::<Vec<&CrBook>>(),
        ),
    );
}

#[tokio::test]
async fn autosave_association__test_has_one_cpk_has_one_autosave_with_id() {
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    // `OrderWithPrimaryKeyAssociatedBook.create!(book: book, shop_id: 2)`: `has_one :book,
    // foreign_key: :order_id` reads the owner's `id` column; the order's `id` is generated.
    let book = CrBook::new()
        .set(CrBook::author_id, Id::new(1))
        .set(CrBook::id, 3)
        .set(CrBook::shop_id, Some(2))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let order = Graph::create(CrOrder::new().set(CrOrder::shop_id, 2))
        .has_one(CrOrder::book_by_id, Graph::of(&book))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let book = book.reload().on(&tx).await.unwrap();
    let owner = book
        .related(CrBook::order)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1018", &vec![i64::from(owner.shop_id), owner.id]);
    check("L1018#0", &vec![i64::from(order.shop_id), order.id]);
}

#[tokio::test]
async fn autosave_association__test_assign_ids_for_through_a_belongs_to() {
    use loco_orm_conformance::ar::assoc::c2::CCompany;
    use loco_orm_conformance::ar::assoc::h1::Developer as HDeveloper;
    let cx = Cx::new(&["companies", "developers"]).await;
    let tx = cx.tx().await;
    // `firm.developer_ids = [poor_jamis.id, david.id]` on a new firm, through `has_many :contracts`.
    let jamis = HDeveloper::find(2).on(&tx).await.unwrap();
    let david = HDeveloper::find(1).on(&tx).await.unwrap();
    let firm = Graph::create(
        CCompany::new()
            .set(CCompany::type_, "Firm")
            .set(CCompany::name, "Apple"),
    )
    .through(CCompany::developers, Graph::of(&jamis))
    .through(CCompany::developers, Graph::of(&david))
    .save()
    .on(&tx)
    .await
    .unwrap();
    check(
        "L1026",
        &firm
            .related(CCompany::developers)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    // `firm.developers` has no order of its own; the port reads it by id so every run sees one order.
    let developers = firm
        .related(CCompany::developers)
        .order(HDeveloper::id)
        .all()
        .on(&tx)
        .await;
    check("L1027", &crate::common::relation("Developer", &developers));
}

#[tokio::test]
async fn autosave_association__test_autosave_cpk_association_should_destroy_parent_association_when_marked_for_destruction(
) {
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    // `Cpk::Order.create!(id: [3, 4], book: Cpk::Book.new(title: "Book", id: [1, 2]))` stores the
    // book with the order's whole key; `book.order.mark_for_destruction` is `Destroy(order)`.
    let order = Graph::create(CrOrder::new().set(CrOrder::shop_id, 3).set(CrOrder::id, 4))
        .has_one(
            CrOrder::book,
            CrBook::new()
                .set(CrBook::author_id, Id::new(1))
                .set(CrBook::id, 2)
                .set(CrBook::title, "Book"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let book = CrBook::find((Id::new(1), 2)).on(&tx).await.unwrap();
    let saved = Graph::of(&book)
        .belongs_to(CrBook::order, Destroy(order))
        .save()
        .on(&tx)
        .await;
    check("L1296", &saved.is_ok());
    let book = CrBook::find((Id::new(1), 2)).on(&tx).await.unwrap();
    check(
        "L1297",
        &book
            .related(CrBook::order)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(|_| 1_i64),
    );
    check(
        "L1298",
        &CrOrder::find((3, 4)).on(&tx).await.ok().map(|_| 1_i64),
    );
}

#[tokio::test]
async fn autosave_association__test_should_run_add_callback_callback_type_s_for_has_many() {
    // `Pirate.new(..).birds_with_method_callbacks.build(name:)`: both callbacks run at the attach
    // on the new owner, where the bird has no id (`<new>`), before anything is written (D209).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    take_ship_log();
    Graph::create(AuPirate::new().set(AuPirate::catchphrase, "Arr"))
        .has_many(
            AuPirate::birds_with_method_callbacks,
            AuBird::new().set(AuBird::name, "Crowe the One-Eyed"),
        )
        .save()
        .on(&tx)
        .await
        .expect("saved");
    check("L1460", &take_ship_log());
}

#[tokio::test]
async fn autosave_association__test_should_run_remove_callback_callback_type_s_for_has_many() {
    // `pirate.birds_with_method_callbacks.each(&:mark_for_destruction); pirate.save`: the autosave
    // destroys the marked bird between `before_remove` and `after_remove` (D209).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // The recorder's `birds` sequence stood at 2 on SQLite and at 1 on PostgreSQL.
    let next = if Dialect::current() == Dialect::Sqlite {
        2
    } else {
        1
    };
    seed_next_id(&tx, "birds", next).await;
    let pirate = AuPirate::new()
        .set(AuPirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .expect("ok");
    let bird = pirate
        .assoc(AuPirate::birds_with_method_callbacks)
        .create(AuBird::new().set(AuBird::name, "Crowe the One-Eyed"))
        .on(&tx)
        .await
        .expect("ok");
    take_ship_log();
    Graph::of(&pirate)
        .has_many(AuPirate::birds_with_method_callbacks, Destroy(bird))
        .save()
        .on(&tx)
        .await
        .expect("ok");
    check("L1478", &take_ship_log());
}

#[tokio::test]
async fn autosave_association__test_should_run_add_callback_callback_type_s_for_habtm() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    take_ship_log();
    Graph::create(AuPirate::new().set(AuPirate::catchphrase, "Arr"))
        .habtm(
            AuPirate::parrots_with_method_callbacks,
            AuParrot::new().set(AuParrot::name, "Crowe the One-Eyed"),
        )
        .save()
        .on(&tx)
        .await
        .expect("saved");
    check("L1644", &take_ship_log());
}

#[tokio::test]
async fn autosave_association__test_should_run_remove_callback_callback_type_s_for_habtm() {
    // The marked parrot leaves the join table; the parrot row stays.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = AuPirate::new()
        .set(AuPirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .expect("ok");
    let parrot = pirate
        .assoc(AuPirate::parrots_with_method_callbacks)
        .create(AuParrot::new().set(AuParrot::name, "Crowe the One-Eyed"))
        .on(&tx)
        .await
        .expect("ok");
    take_ship_log();
    Graph::of(&pirate)
        .habtm(AuPirate::parrots_with_method_callbacks, Destroy(parrot))
        .save()
        .on(&tx)
        .await
        .expect("ok");
    check("L1662", &take_ship_log());
}

#[tokio::test]
async fn autosave_association__test_should_default_invalid_error_from_i18n() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `store_translations :en, activerecord: { errors: { models: { parrot: { blank: .. } } } }`,
    // `@pirate.autosaved_parrots.build(name: "")`
    macro_rules! translated {
        ($Child:ty, $rel:expr, $graph:expr) => {{
            let m = Messages::new().model_message::<$Child>(&ErrorKind::Blank, "cannot be blank");
            let invalid = $graph.validate();
            check("L2074", &invalid.is_err());
            let errors = m.translate_in($rel, &invalid.unwrap_err());
            check(
                "L2075",
                &errors
                    .on_assoc($rel, <$Child>::name)
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            );
            check("L2076", &errors.full_messages());
            check(
                "L2077",
                &errors
                    .on_relation($rel)
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            );
        }};
    }
    use_class("AssociationOnAHasManyAssociation");
    let pirate = a5::Pirate::new()
        .set(a5::Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    translated!(
        a5::Bird,
        a5::Pirate::birds,
        Graph::of(&pirate).has_many(a5::Pirate::birds, a5::Bird::new().set(a5::Bird::name, ""))
    );
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, _) = <$Pirate>::with_parrots(&tx).await;
            translated!(
                $Parrot,
                $rel,
                Graph::of(&pirate).habtm($rel, <$Parrot>::new().set(<$Parrot>::name, ""))
            );
        }};
    }
    each_habtm_class!(habtm);
}

#[tokio::test]
async fn autosave_association__test_validations_still_fire_on_unchanged_association_with_custom_validation_context(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `FamousPirate.create!(catchphrase:)`, `pirate.famous_ships.create!`
    let pirate = ViFamousPirate::new()
        .set(ViFamousPirate::catchphrase, "Avast Ye!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship = ViFamousShip::new()
        .set(ViFamousShip::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let held = [ship];
    let ships = || ViFamousPirate::famous_ships.holding(&held);
    check("L2279", &pirate.valid_with(ships()).is_ok());
    check(
        "L2280",
        &pirate
            .valid_in_with(ViFamousPirateContext::Conference, ships())
            .is_ok(),
    );
}

#[tokio::test]
async fn autosave_association__test_validations_still_fire_on_unchanged_association_with_custom_validation_context_2(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Firm.create!(name: "Something", account: Account.new(credit_limit: 50))`
    let firm = ViFirm::new()
        .set(ViFirm::name, "Something")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let account = ViAccount::new()
        .set(ViAccount::firm_id, *firm.id.get())
        .set(ViAccount::credit_limit, 50)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let held = [account];
    let accounts = || ViFirm::account.holding(&held);
    check("L2326", &firm.valid_with(accounts()).is_ok());
    check(
        "L2327",
        &firm
            .valid_in_with(ViFirmContext::BankLoan, accounts())
            .is_ok(),
    );
}

#[tokio::test]
async fn autosave_association__test_should_not_raise_error() {
    use loco_orm_conformance::ar::assoc::ag::{AgAttachment, AgTranslation};
    use loco_orm_conformance::schema::a::Author;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let translation = AgTranslation::new()
        .set(AgTranslation::locale, "fr")
        .set(AgTranslation::key_, "bread")
        .set(AgTranslation::value, "Baguette")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let author = Author::new()
        .set(Author::name, "Dorian Marié")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `translation.build_attachment(record: author); translation.save!`
    let saved = Graph::of(&translation)
        .belongs_to(
            AgTranslation::attachment,
            Graph::create(AgAttachment::new())
                .belongs_to_morph(AgAttachment::record, Graph::of(&author)),
        )
        .save()
        .on(&tx)
        .await;
    check("L2441", &saved.is_ok());
}

// ---- nested deletion that breaks the owner's rule (autosave_association_test.rb:2447) -------------
//
// `Ship` validates "at least two parts that are not marked for destruction": `size(min = 2)` over
// the resulting children of the stored ship, the table's rows and the nested ones together.

/// `Part`: a row of `ship_parts`.
#[model(table_name = "ship_parts", params)]
pub struct NdPart {
    pub id: Id<NdPart>,
    pub name: Option<String>,
    pub ship_id: Option<Id<NdShip>>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
loco_orm_conformance::ser_model!(NdPart);

/// `Ship` of the test: `has_many :parts` with nested attributes and the two-parts rule.
#[model(table_name = "ships", params)]
#[has_many(parts: NdPart, foreign_key = ship_id, nested(allow_destroy), size(min = 2))]
pub struct NdShip {
    pub id: Id<NdShip>,
    pub name: Option<String>,
    pub pirate_id: Option<Id<NdPirate>>,
}

/// `Pirate` of the test: `has_many :ships` with nested attributes.
#[model(table_name = "pirates")]
#[has_many(ships: NdShip, foreign_key = pirate_id, nested(allow_destroy), autosave)]
pub struct NdPirate {
    pub id: Id<NdPirate>,
}

#[tokio::test]
async fn autosave_association__test_should_be_invalid_when_nested_attributes_deletion_breaks_validation(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // The recorder's sequences are not reset between tests: the ship was the 39th (sqlite), the
    // first (postgres) of its table, the part the first of its own.
    let next_ship = if Dialect::current() == Dialect::Postgres {
        1
    } else {
        39
    };
    seed_next_id(&tx, "ships", next_ship).await;
    seed_next_id(&tx, "ship_parts", 1).await;
    let pirate = NdPirate::new().create().on(&tx).await.unwrap();
    let ship = NdShip::new()
        .set(NdShip::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let part = NdPart::new()
        .set(NdPart::ship_id, ship.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    NdPart::new()
        .set(NdPart::ship_id, ship.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let params = || -> NdPartParams {
        serde_json::from_str(&format!(r#"{{"id": {}, "_destroy": true}}"#, part.id.get())).unwrap()
    };
    let saved = Graph::of(&pirate)
        .has_many(
            NdPirate::ships,
            Graph::of(&ship).nested(NdShip::parts, params()),
        )
        .save()
        .on(&tx)
        .await;
    check("L2493", &saved.is_ok());
    let Err(loco_orm::error::Error::Validation(errors)) = saved else {
        panic!("deleting a part must break the ship's rule");
    };
    // `part.reload` still finds the row.
    check("L2494", &NdPart::find(part.id).on(&tx).await.unwrap());
    // `errors.add(:parts, "must have at least two parts")`: the rule's text, in a catalog.
    let short = loco_orm::error::ErrorKind::TooShort { count: 2 };
    let m = Messages::new().relation_message(NdShip::parts, &short, "must have at least two parts");
    let nested = m.translate_in(NdPirate::ships, &errors);
    check(
        "L2497",
        &nested
            .details()
            .filter(|(name, ..)| *name == "ships.parts")
            .map(|(.., text)| text.to_owned())
            .collect::<Vec<_>>(),
    );
    let saved = Graph::of(&ship)
        .nested(NdShip::parts, params())
        .save()
        .on(&tx)
        .await;
    let Err(loco_orm::error::Error::Validation(errors)) = saved else {
        panic!("deleting a part must break the ship's rule");
    };
    check(
        "L2498",
        &m.translate::<NdShip>(&errors)
            .on_relation(NdShip::parts)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn autosave_association__test_recognizes_inverse_polymorphic_association_changes_with_same_foreign_key(
) {
    if known_gap(Dialect::Sqlite, "graph-links-stored-child")
        || known_gap(Dialect::Postgres, "graph-links-stored-child")
    {
        return;
    }
    use loco_orm_conformance::ar::assoc::hs::{HsCakeDesigner, HsChef, HsDrinkDesigner};
    let cx = Cx::new(&["chefs", "cake_designers", "drink_designers"]).await;
    let tx = cx.tx().await;
    // `designer.chef = chef; designer.save!`, from the `has_one`. Only the type changes hands where
    // both designers have the same id.
    macro_rules! takes {
        ($Designer:ty, $designer:expr, $chef:expr) => {{
            let chef = HsChef::find($chef).on(&tx).await.unwrap();
            Graph::of(&$designer)
                .has_one(<$Designer>::chef, Graph::of(&chef))
                .save()
                .on(&tx)
                .await
                .unwrap();
        }};
    }
    macro_rules! has_chef {
        ($Designer:ty, $designer:expr) => {
            $designer
                .related(<$Designer>::chef)
                .first()
                .on(&tx)
                .await
                .unwrap()
                .is_some()
        };
    }
    for (chef, cake, drink, taken, free) in
        [(2, 2, 3, "L1855", "L1856"), (1, 1, 1, "L1859", "L1860")]
    {
        let cake = HsCakeDesigner::find(cake).on(&tx).await.unwrap();
        let drink = HsDrinkDesigner::find(drink).on(&tx).await.unwrap();
        takes!(HsCakeDesigner, cake, chef);
        // `swap_chefs`: the drink designer takes the chef, then the cake designer saves its own.
        takes!(HsDrinkDesigner, drink, chef);
        if !has_chef!(HsDrinkDesigner, drink) || has_chef!(HsCakeDesigner, cake) {
            panic!("the drink designer did not take the chef");
        }
        takes!(HsCakeDesigner, cake, chef);
        check(taken, &has_chef!(HsCakeDesigner, cake));
        check(free, &!has_chef!(HsDrinkDesigner, drink));
    }
}

// ---- a record that is its own child (autosave_association_test.rb:882) -----------------------------

/// `Reader` of the test: `has_many :children` and `belongs_to :parent`, both autosaved, and a rule
/// that every record needs `catch_phrase == "funny"`.
#[model(table_name = "readers", validate = should_be_funny)]
#[has_many(children: FunnyReader, foreign_key = person_id, autosave)]
#[belongs_to(parent: FunnyReader, foreign_key = person_id, autosave)]
pub struct FunnyReader {
    pub id: Id<FunnyReader>,
    pub post_id: i32,
    pub person_id: Id<FunnyReader>,
    #[transient]
    pub catch_phrase: Option<String>,
}

fn should_be_funny(v: &Validator<FunnyReader>) {
    if v.get(FunnyReader::catch_phrase).as_deref() != Some("funny") {
        v.base("not funny");
    }
}

#[tokio::test]
async fn autosave_association__test_circular_autosave_does_not_validate_children() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `c.children << c`: the graph's own record is attached as its child.
    let itself = loco_orm::Sibling::new();
    let reader = Graph::create(
        FunnyReader::new()
            .set(FunnyReader::catch_phrase, "boring")
            .set(FunnyReader::post_id, 0)
            .set(FunnyReader::person_id, Id::new(0)),
    )
    .saved_into(&itself)
    .has_many(FunnyReader::children, itself.clone());
    let valid = reader.validate();
    let saved = reader.save().on(&tx).await;
    let rows = FunnyReader::query().count().on(&tx).await.unwrap();
    check_passes(
        "L907",
        saved.is_err() && itself.get().is_none() && rows == 0,
    );
    check_passes("L908", valid.is_err());
}
