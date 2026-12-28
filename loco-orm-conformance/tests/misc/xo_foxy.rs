//! `fixtures_test.rb` `FoxyFixturesTest` (unit XO, D3400): Rails' own `parrots`, `pirates`,
//! `treasures`, `ships`, `mateys` and `parrots_pirates` YAML (`tests/fixture_files/`) loaded
//! by loco-orm's `Fixtures` inside the test's transaction. The accessors `parrots(:george)` are
//! `Fixtures::get`.
use std::path::PathBuf;

use loco_orm::fixtures::{identify, Fixtures};
use loco_orm_conformance::ar::assoc::xo::{
    Breed, Computer, ComputersDeveloper, Developer, LiveParrot, Matey, Pirate, Ship, Treasure,
    TreasureLooterRecord, TreasureRow,
};
use loco_orm_conformance::oracle::{self, check_held, check_holds, Instants};
use loco_orm_conformance::prelude::*;

pub fn file(name: &str) -> PathBuf {
    oracle::root().join("tests/fixture_files").join(name)
}

/// `ERB`: `<%= ActiveRecord::FixtureSet.identify(:label) %>`.
fn erb(expr: &str) -> loco_orm::Result<String> {
    // `<%= ActiveRecord::FixtureSet.composite_identify(:label, Cpk::Order.primary_key)[:id] %>`
    if let Some(rest) = expr.strip_prefix("ActiveRecord::FixtureSet.composite_identify(:") {
        let label = rest.split(',').next().unwrap_or_default();
        return Ok(loco_orm::fixtures::composite_identify(label, 2)[1].to_string());
    }
    let label = expr
        .strip_prefix("ActiveRecord::FixtureSet.identify(:")
        .and_then(|s| s.strip_suffix(')'))
        .ok_or_else(|| loco_orm::Error::Configuration(format!("unexpected ERB: {expr}")))?;
    Ok(identify(label).to_string())
}

/// `fixtures :parrots, :parrots_pirates, :pirates, :treasures, :ships, :mateys`.
pub fn foxy() -> Fixtures {
    Fixtures::new()
        .with_template(erb)
        .table_file::<LiveParrot>(file("parrots.yml"))
        .unwrap()
        .enum_names(
            LiveParrot::breed,
            &[
                ("african", Breed::African),
                ("australian", Breed::Australian),
            ],
        )
        .refer(LiveParrot::killer)
        .habtm(LiveParrot::treasures)
        .table_file::<Pirate>(file("pirates.yml"))
        .unwrap()
        .refer(Pirate::parrot)
        .join_table(
            LiveParrot::pirates,
            &std::fs::read_to_string(file("parrots_pirates.yml")).unwrap(),
        )
        .unwrap()
        .table_file::<Treasure>(file("treasures.yml"))
        .unwrap()
        .refer_morph("looter", Treasure::looter)
        .table_file::<Ship>(file("ships.yml"))
        .unwrap()
        .refer(Ship::pirate)
        .table_file::<Matey>(file("mateys.yml"))
        .unwrap()
}

/// The class of a record (`assert_kind_of`).
fn class_of<M: Model>(_: &M) -> serde_json::Value {
    json!({ "__class": M::NAME })
}

macro_rules! setup {
    ($tx:ident, $fx:ident) => {
        let cx = Cx::new(&[]).await;
        let $tx = cx.tx().await;
        let $fx = foxy();
        $fx.load().on(&$tx).await.unwrap();
    };
}

#[tokio::test]
async fn fixtures__test_populates_timestamp_columns() {
    setup!(tx, fx);
    let george: LiveParrot = fx.get("george").on(&tx).await.unwrap();
    for at in [
        george.created_at,
        george.created_on,
        george.updated_at,
        george.updated_on,
    ] {
        check_instant_set("L1356", at);
    }
}

#[tokio::test]
async fn fixtures__test_does_not_populate_timestamp_columns_if_model_has_set_record_timestamps_to_false(
) {
    setup!(tx, fx);
    let pearl: Ship = fx.get("black_pearl").on(&tx).await.unwrap();
    for at in [
        pearl.created_at,
        pearl.created_on,
        pearl.updated_at,
        pearl.updated_on,
    ] {
        check("L1362", &at);
    }
}

#[tokio::test]
async fn fixtures__test_populates_all_columns_with_the_same_time() {
    setup!(tx, fx);
    let george: LiveParrot = fx.get("george").on(&tx).await.unwrap();
    let mut last = None;
    for current in [
        george.created_at,
        george.created_on,
        george.updated_at,
        george.updated_on,
    ] {
        let current = current.unwrap();
        let before = *last.get_or_insert(current);
        check_instants("L1373", Instants::Equal, before, current);
        last = Some(current);
    }
}

#[tokio::test]
async fn fixtures__test_only_populates_columns_that_exist() {
    setup!(tx, fx);
    let blackbeard: Pirate = fx.get("blackbeard").on(&tx).await.unwrap();
    check_instant_set("L1379", blackbeard.created_on);
    check_instant_set("L1380", blackbeard.updated_on);
}

#[tokio::test]
async fn fixtures__test_generates_unique_ids() {
    setup!(tx, fx);
    let george: LiveParrot = fx.get("george").on(&tx).await.unwrap();
    let louis: LiveParrot = fx.get("louis").on(&tx).await.unwrap();
    check("L1389", &george.id);
    check("L1390", &louis.id);
}

#[tokio::test]
async fn fixtures__test_automatically_sets_primary_key() {
    setup!(tx, fx);
    let pearl: Ship = fx.get("black_pearl").on(&tx).await.unwrap();
    check("L1394", &pearl);
}

#[tokio::test]
async fn fixtures__test_resolves_belongs_to_symbols() {
    setup!(tx, fx);
    let blackbeard: Pirate = fx.get("blackbeard").on(&tx).await.unwrap();
    let parrot = blackbeard
        .related(Pirate::parrot)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1402", &parrot);
}

/// `Computer` with the `belongs_to :developer, foreign_key: "developer"` of Rails. A relation and a field cannot share a
/// name, so it is `owner`; `developer:` in the YAML is the column.
#[model(table_name = "computers")]
#[belongs_to(owner: Developer, foreign_key = developer)]
pub struct OwnedComputer {
    pub id: Id<OwnedComputer>,
    pub system: Option<String>,
    pub developer: Id<Developer>,
    #[column(name = "extendedWarranty")]
    pub extended_warranty: i64,
    pub timezone: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[tokio::test]
async fn fixtures__test_ignores_belongs_to_symbols_if_association_and_foreign_key_are_named_the_same(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_file::<Developer>(file("developers.yml"))
        .unwrap()
        .habtm(Developer::shared_computers)
        .table_file::<OwnedComputer>(file("computers.yml"))
        .unwrap()
        .refer(OwnedComputer::owner);
    fx.load().on(&tx).await.unwrap();
    let workstation: OwnedComputer = fx.get("workstation").on(&tx).await.unwrap();
    let developer = workstation.related(OwnedComputer::owner).first();
    let developer = developer.on(&tx).await.unwrap();
    check("L1406", &developer);
}

#[tokio::test]
async fn fixtures__test_supports_join_tables() {
    setup!(tx, fx);
    let blackbeard: Pirate = fx.get("blackbeard").on(&tx).await.unwrap();
    let george: LiveParrot = fx.get("george").on(&tx).await.unwrap();
    let louis: LiveParrot = fx.get("louis").on(&tx).await.unwrap();
    let parrots = blackbeard
        .related(Pirate::parrots)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1410", &parrots.iter().any(|p| p.id == george.id));
    check("L1411", &parrots.iter().any(|p| p.id == louis.id));
    let pirates = george
        .related(LiveParrot::pirates)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1412", &pirates.iter().any(|p| p.id == blackbeard.id));
}

#[tokio::test]
async fn fixtures__test_supports_timestamps_in_join_tables() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_file::<Developer>(file("developers.yml"))
        .unwrap()
        .habtm(Developer::shared_computers)
        .table_file::<Computer>(file("computers.yml"))
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let david: Developer = fx.get("david").on(&tx).await.unwrap();
    let laptop: Computer = fx.get("laptop").on(&tx).await.unwrap();
    check_instant_set("L1416", david.legacy_created_at);
    check_instant_set("L1417", Some(laptop.created_at.naive_utc()));
    let joined = ComputersDeveloper::query()
        .filter(ComputersDeveloper::developer_id.eq(david.id.into_inner()))
        .filter(ComputersDeveloper::computer_id.eq(laptop.id.into_inner()))
        .take()
        .on(&tx)
        .await
        .unwrap();
    check_instant_set("L1424", joined.map(|j| j.created_at.naive_utc()));
}

/// `parrots(:p).treasures.include?(treasures(:t))`.
async fn parrot_has_treasure(
    tx: &impl loco_orm::exec::Primary,
    fx: &Fixtures,
    parrot: &str,
    treasure: &str,
) -> bool {
    let parrot: LiveParrot = fx.get(parrot).on(tx).await.unwrap();
    let want = Id::<TreasureRow>::new(identify(treasure));
    let all = parrot
        .related(LiveParrot::treasures)
        .all()
        .on(tx)
        .await
        .unwrap();
    all.iter().any(|t| t.id == want)
}

#[tokio::test]
async fn fixtures__test_supports_inline_habtm() {
    setup!(tx, fx);
    check(
        "L1428",
        &parrot_has_treasure(&tx, &fx, "george", "diamond").await,
    );
    check(
        "L1429",
        &parrot_has_treasure(&tx, &fx, "george", "sapphire").await,
    );
    check(
        "L1430",
        &parrot_has_treasure(&tx, &fx, "george", "ruby").await,
    );
}

#[tokio::test]
async fn fixtures__test_supports_inline_habtm_with_specified_id() {
    setup!(tx, fx);
    check(
        "L1434",
        &parrot_has_treasure(&tx, &fx, "polly", "ruby").await,
    );
    check(
        "L1435",
        &parrot_has_treasure(&tx, &fx, "polly", "sapphire").await,
    );
    check(
        "L1436",
        &parrot_has_treasure(&tx, &fx, "polly", "diamond").await,
    );
}

#[tokio::test]
async fn fixtures__test_supports_yaml_arrays() {
    setup!(tx, fx);
    check(
        "L1440",
        &parrot_has_treasure(&tx, &fx, "louis", "diamond").await,
    );
    check(
        "L1441",
        &parrot_has_treasure(&tx, &fx, "louis", "sapphire").await,
    );
}

#[tokio::test]
async fn fixtures__test_strips_defaults_key() {
    setup!(tx, fx);
    let defaults = fx.get::<LiveParrot>("DEFAULTS").on(&tx).await;
    check_err("L1445", &defaults);
    for treasure in ["sapphire", "ruby"] {
        check(
            "L1448",
            &parrot_has_treasure(&tx, &fx, "davey", treasure).await,
        );
    }
}

#[tokio::test]
async fn fixtures__test_supports_label_interpolation() {
    setup!(tx, fx);
    let frederick: LiveParrot = fx.get("frederick").on(&tx).await.unwrap();
    check("L1452", &frederick.name);
}

#[tokio::test]
async fn fixtures__test_supports_label_string_interpolation() {
    setup!(tx, fx);
    let mark: Pirate = fx.get("mark").on(&tx).await.unwrap();
    check("L1456", &mark.catchphrase);
}

#[tokio::test]
async fn fixtures__test_supports_label_interpolation_for_integer_label() {
    setup!(tx, fx);
    let one: Pirate = fx.get("1").on(&tx).await.unwrap();
    check("L1460", &one.catchphrase);
}

#[tokio::test]
async fn fixtures__test_supports_polymorphic_belongs_to() {
    setup!(tx, fx);
    // `treasures(:sapphire).looter`: the association, whose class the stored type names.
    let looted = |label: &str| {
        let id = Id::new(loco_orm::fixtures::identify(label));
        Treasure::query().includes(Treasure::looter).find(id)
    };
    let sapphire = looted("sapphire").on(&tx).await.unwrap();
    let TreasureLooterRecord::Pirate(pirate) = sapphire.looter() else {
        panic!("the looter is a pirate")
    };
    check("L1464", pirate);
    let ruby = looted("ruby").on(&tx).await.unwrap();
    let TreasureLooterRecord::LiveParrot(parrot) = ruby.looter() else {
        panic!("the looter is a parrot")
    };
    check("L1465", parrot);
}

#[tokio::test]
async fn fixtures__test_only_generates_a_pk_if_necessary() {
    setup!(tx, fx);
    // The table has no primary key and the fixtures wrote none; `m.pirate =` and `m.target =` set the
    // foreign keys of the record in hand.
    let mut m = Matey::query().take().on(&tx).await.required().unwrap();
    let blackbeard: Pirate = fx.get("blackbeard").on(&tx).await.unwrap();
    m.pirate_id = Some(blackbeard.id.into_inner());
    let redbeard: Pirate = fx.get("redbeard").on(&tx).await.unwrap();
    m.target_id = Some(redbeard.id.into_inner());
    // The value of the block is what its last assignment took.
    let target = Pirate::find(Id::new(m.target_id.unwrap())).on(&tx).await;
    check("L1469", &target);
}

// ---- fixtures_test.rb lines 926 to 1670 ---------------------------------------------------

use loco_orm::fixtures::all_table_names;
use loco_orm_conformance::ar::assoc::xo::{Author, Book, Doubloon, Essay, Language, RandomlyNamed};
use loco_orm_conformance::models::{FkObjectToPointTo, FkPointingToNonExistentObject, Post};
use serde_json::json;

#[tokio::test]
async fn fixtures__test_does_not_raise_if_no_fk_violations() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `fixtures :fk_object_to_point_to` (row `first`, id 1), then the file the test writes.
    let loaded = Fixtures::new()
        .table::<FkObjectToPointTo>("first:\n  id: 1\n")
        .unwrap()
        .table::<FkPointingToNonExistentObject>("first:\n  fk_object_to_point_to_id: 1\n")
        .unwrap()
        .load()
        .on(&tx)
        .await;
    check_holds("L934", loaded.is_ok());
}

#[tokio::test]
async fn fixtures__test_model_class_in_fixture_file_is_respected() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_file::<Post>(file("other_posts.yml"))
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let post: Post = fx.get("second_welcome").on(&tx).await.unwrap();
    check("L1005", &class_of(&post));
}

#[tokio::test]
async fn fixtures__test_table_name_is_defined_in_the_model() {
    let _cx = Cx::new(&[]).await;
    let fx = Fixtures::new()
        .table_file::<RandomlyNamed>(file("admin/randomly_named_a9.yml"))
        .unwrap();
    check("L1542", &fx.table_name::<RandomlyNamed>());
    check("L1543", &<RandomlyNamed as loco_orm::model::Model>::TABLE);
}

fn other_books() -> Fixtures {
    Fixtures::new()
        .table_file::<Book>(file("other_books.yml"))
        .unwrap()
        .enum_names(
            Book::status,
            &[
                (
                    "proposed",
                    loco_orm_conformance::int_enums::BookStatus::Proposed,
                ),
                (
                    "written",
                    loco_orm_conformance::int_enums::BookStatus::Written,
                ),
                (
                    "published",
                    loco_orm_conformance::int_enums::BookStatus::Published,
                ),
            ],
        )
        .enum_names(
            Book::language,
            &[
                ("english", Language::English),
                ("spanish", Language::Spanish),
                ("french", Language::French),
            ],
        )
}

#[tokio::test]
async fn fixtures__test_ignores_books_fixtures() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = other_books();
    fx.load().on(&tx).await.unwrap();
    for (key, label) in [
        ("L1555", "published"),
        ("L1556", "published_paperback"),
        ("L1557", "published_ebook"),
    ] {
        check_err(key, &fx.get::<Book>(label).on(&tx).await.map(|_| ()));
    }
    check("L1559", &Book::query().count().on(&tx).await.unwrap());
    let awdr: Book = fx.get("awdr").on(&tx).await.unwrap();
    check("L1560", &awdr.name);
    check("L1561", &awdr.status);
    check("L1562", &awdr.format);
    check("L1563", &awdr.language);
    let rfr: Book = fx.get("rfr").on(&tx).await.unwrap();
    check("L1565", &rfr.name);
    check("L1566", &rfr.format);
    check("L1567", &rfr.status);
}

#[tokio::test]
async fn fixtures__test_ignores_parrots_fixtures() {
    setup!(tx, fx);
    check_err(
        "L1571",
        &fx.get::<LiveParrot>("DEFAULT").on(&tx).await.map(|_| ()),
    );
    check_err(
        "L1572",
        &fx.get::<LiveParrot>("DEAD_PARROT")
            .on(&tx)
            .await
            .map(|_| ()),
    );
    let polly: LiveParrot = fx.get("polly").on(&tx).await.unwrap();
    check("L1574", &polly.parrot_sti_class);
}

#[tokio::test]
async fn fixtures__test_creates_fixtures_with_belongs_to_associations_defined_in_abstract_base_classes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = foxy()
        .table_file::<Doubloon>(file("doubloons.yml"))
        .unwrap()
        .refer(Doubloon::pirate);
    fx.load().on(&tx).await.unwrap();
    let doubloon: Doubloon = fx.get("blackbeards_doubloon").on(&tx).await.unwrap();
    check("L1595", &doubloon);
    let pirate = doubloon
        .related(Doubloon::pirate)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1596", &pirate);
}

#[tokio::test]
async fn fixtures__test_generates_the_correct_value() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_file::<Author>(file("primary_key_error/primary_key_error.yml"))
        .unwrap()
        .refer(Author::owned_essay);
    let loaded = fx.load().on(&tx).await.map(|_| ());
    check_err("L1658", &loaded);
    let message = match loaded {
        Err(loco_orm::Error::Configuration(m)) => m,
        other => format!("{other:?}"),
    };
    check("L1662", &message);
}

#[tokio::test]
async fn fixtures__test_raises_an_error_when_all_fixtures_loaded() {
    let _cx = Cx::new(&[]).await;
    let all = all_table_names("NilFixturePathTest::TestCase", &[], None);
    check_err("L1629", &all);
    let message = match all {
        Err(loco_orm::Error::Configuration(m)) => m,
        other => format!("{other:?}"),
    };
    check("L1636", &message);
}

#[tokio::test]
async fn fixtures__test_ignores_file_fixtures() {
    let _cx = Cx::new(&[]).await;
    let all = file("all");
    let names = all_table_names(
        "FileFixtureConflictTest",
        std::slice::from_ref(&all),
        Some(&all.join("admin")),
    )
    .unwrap();
    check("L1652", &names);
}

// ---- CompositePkFixturesTest (lines 1778 to 1835) ---------------------------------------

use loco_orm_conformance::ar::assoc::xo::cpk::{
    Author as CpkAuthor, Book as CpkBook, Order as CpkOrder, OrderAgreement, Review,
};

/// `fixtures :cpk_orders, :cpk_books, :cpk_authors, :cpk_reviews, :cpk_order_agreements`.
fn cpk() -> Fixtures {
    Fixtures::new()
        .with_template(erb)
        .table_file::<CpkOrder>(file("cpk_orders.yml"))
        .unwrap()
        .table_file::<CpkAuthor>(file("cpk_authors.yml"))
        .unwrap()
        .table_file::<CpkBook>(file("cpk_books.yml"))
        .unwrap()
        .refer(CpkBook::author)
        .refer(CpkBook::order)
        .table_file::<Review>(file("cpk_reviews.yml"))
        .unwrap()
        .refer(Review::book)
        .table_file::<OrderAgreement>(file("cpk_order_agreements.yml"))
        .unwrap()
}

macro_rules! cpk_setup {
    ($tx:ident, $fx:ident) => {
        let cx = Cx::new(&[]).await;
        let $tx = cx.tx().await;
        let $fx = cpk();
        $fx.load().on(&$tx).await.unwrap();
    };
}

#[tokio::test]
async fn fixtures__test_generates_composite_primary_key_for_partially_filled_fixtures() {
    cpk_setup!(tx, fx);
    let book: CpkBook = fx
        .get_composite("cpk_great_author_first_book")
        .on(&tx)
        .await
        .unwrap();
    check("L1794", &vec![book.author_id, book.id]);
    check("L1795", &book.author_id);
    check("L1796", &book.id);
}

#[tokio::test]
async fn fixtures__test_generates_composite_primary_key_ids() {
    cpk_setup!(tx, fx);
    let order: CpkOrder = fx
        .get_composite("cpk_groceries_order_1")
        .on(&tx)
        .await
        .unwrap();
    check("L1800", &vec![order.shop_id, order.id]);
    let book: CpkBook = fx
        .get_composite("cpk_great_author_first_book")
        .on(&tx)
        .await
        .unwrap();
    check("L1803", &book.author_id);
    check("L1803", &book.id);
}

#[tokio::test]
async fn fixtures__test_generates_composite_primary_key_with_unique_components() {
    cpk_setup!(tx, fx);
    let order: CpkOrder = fx
        .get_composite("cpk_groceries_order_1")
        .on(&tx)
        .await
        .unwrap();
    let mut parts = vec![order.shop_id, order.id];
    parts.sort_unstable();
    parts.dedup();
    check("L1808", &parts.len());
}

#[tokio::test]
async fn fixtures__test_resolves_associations_using_composite_primary_keys() {
    cpk_setup!(tx, fx);
    let review: Review = fx.get("first_book_review").on(&tx).await.unwrap();
    check(
        "L1815",
        &vec![review.author_id.unwrap(), review.number.unwrap()],
    );
    let book = review.related(Review::book).first().on(&tx).await.unwrap();
    check("L1816", &book);
}

#[tokio::test]
async fn fixtures__test_resolves_associations_using_composite_primary_keys_with_partially_filled_values(
) {
    cpk_setup!(tx, fx);
    let review: Review = fx
        .get("second_book_review_for_book_with_partial_pk_defined")
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1823",
        &vec![review.author_id.unwrap(), review.number.unwrap()],
    );
    let book = review.related(Review::book).first().on(&tx).await.unwrap();
    check("L1824", &book);
}

#[tokio::test]
async fn fixtures__test_association_with_custom_primary_key() {
    cpk_setup!(tx, fx);
    let agreement: OrderAgreement = fx.get("order_agreement_three").on(&tx).await.unwrap();
    check("L1833", &agreement.order_id.unwrap());
    let order = agreement
        .related(OrderAgreement::order)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1834", &order);
}

#[tokio::test]
async fn fixtures__test_resolves_enums() {
    use loco_orm_conformance::ar::assoc::xo::{Difficulty, FontSize, Visibility};
    use loco_orm_conformance::int_enums::{BookStatus, LastRead};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let statuses = [
        ("proposed", BookStatus::Proposed),
        ("written", BookStatus::Written),
        ("published", BookStatus::Published),
    ];
    let fx = Fixtures::new()
        .table_file::<Book>(file("books.yml"))
        .unwrap()
        .enum_names(Book::status, &statuses)
        .enum_names_nullable(
            Book::last_read,
            &[
                ("unread", Some(LastRead::Unread)),
                ("reading", Some(LastRead::Reading)),
                ("read", Some(LastRead::Read)),
                ("forgotten", None),
            ],
        )
        .enum_names(
            Book::language,
            &[
                ("english", Language::English),
                ("spanish", Language::Spanish),
                ("french", Language::French),
            ],
        )
        .enum_names(
            Book::author_visibility,
            &[
                ("visible", Visibility::Visible),
                ("invisible", Visibility::Invisible),
            ],
        )
        .enum_names(
            Book::illustrator_visibility,
            &[
                ("visible", Visibility::Visible),
                ("invisible", Visibility::Invisible),
            ],
        )
        .enum_names(
            Book::font_size,
            &[
                ("small", FontSize::Small),
                ("medium", FontSize::Medium),
                ("large", FontSize::Large),
            ],
        )
        .enum_names(
            Book::difficulty,
            &[
                ("easy", Difficulty::Easy),
                ("medium", Difficulty::Medium),
                ("hard", Difficulty::Hard),
            ],
        )
        .enum_names_bool(
            Book::boolean_status,
            &[("enabled", true), ("disabled", false)],
        );
    fx.load().on(&tx).await.unwrap();
    let awdr: Book = fx.get("awdr").on(&tx).await.unwrap();
    let rfr: Book = fx.get("rfr").on(&tx).await.unwrap();
    let ddd: Book = fx.get("ddd").on(&tx).await.unwrap();
    check("L1499", &(awdr.status == Some(BookStatus::Published)));
    check("L1500", &(awdr.last_read == Some(LastRead::Read)));
    check("L1501", &(rfr.status == Some(BookStatus::Proposed)));
    check("L1502", &(ddd.status == Some(BookStatus::Published)));
}

// ---- XI (D2807): the `na(R05)` rows that read a fixture by label ----------------------------------------------

/// `pirates(:redbeard)` keeps the `created_on` / `updated_on` its YAML gives (`:1383`).
#[tokio::test]
async fn fixtures__test_preserves_existing_fixture_data() {
    setup!(tx, fx);
    let redbeard: Pirate = fx.get("redbeard").on(&tx).await.unwrap();
    check("L1384", &redbeard.created_on.map(|t| t.date()));
    check("L1385", &redbeard.updated_on.map(|t| t.date()));
}

/// `ships(:interceptor).id` is the `id: 2` the YAML gives (`:1397`).
#[tokio::test]
async fn fixtures__test_preserves_existing_primary_key() {
    setup!(tx, fx);
    let interceptor: Ship = fx.get("interceptor").on(&tx).await.unwrap();
    check("L1398", &interceptor.id);
}

/// The class column of `parrots`.
#[db_enum]
pub enum ParrotKind {
    #[stored("LiveParrot")]
    Live,
    #[stored("DeadParrot")]
    Dead,
}

/// `Parrot`: the base class the `parrots` set loads; it declares no enum.
#[model(table_name = "parrots", sti(column = parrot_sti_class))]
pub struct AnyParrot {
    pub id: Id<AnyParrot>,
    pub name: Option<String>,
    pub breed: Option<i32>,
    pub parrot_sti_class: Option<ParrotKind>,
    pub killer_id: Option<i64>,
}

/// `LiveParrot < Parrot` with its own `enum :breed`.
#[model(table_name = "parrots", sti(column = parrot_sti_class, kinds = [ParrotKind::Live], within = [AnyParrot]))]
pub struct LiveKind {
    pub id: Id<LiveKind>,
    pub breed: Option<Breed>,
    pub parrot_sti_class: ParrotKind,
}

/// The `breed` enum of `parrots(:george)`, `(:louis)` and `(:frederick)` is resolved from its name (`:1487`): the set
/// is the base class's, the enum the subclass's.
#[tokio::test]
async fn fixtures__test_resolves_enums_in_sti_subclasses() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<AnyParrot>(
            &std::fs::read_to_string(file("parrots.yml"))
                .unwrap()
                .lines()
                // The lists of the other sets (`treasures:`, `killer:`) are other tests' subject.
                .filter(|l| !l.contains("treasures:") && !l.contains("killer:"))
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap()
        .enum_names(
            LiveKind::breed,
            &[
                ("african", Breed::African),
                ("australian", Breed::Australian),
            ],
        );
    fx.load().on(&tx).await.unwrap();
    for (line, label, breed) in [
        ("L1488", "george", Breed::Australian),
        ("L1489", "louis", Breed::African),
        ("L1490", "frederick", Breed::African),
    ] {
        let parrot: LiveKind = fx.get(label).on(&tx).await.unwrap();
        check_held(line, &["assert_predicate"], parrot.breed == Some(breed));
    }
}
