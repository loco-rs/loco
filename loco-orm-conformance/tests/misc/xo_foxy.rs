//! `fixtures_test.rb` `FoxyFixturesTest` (unit XO, D3400): Rails' own `parrots`, `pirates`,
//! `treasures`, `ships`, `mateys` and `parrots_pirates` YAML (`tests/fixture_files/`) loaded
//! by loco-orm's `Fixtures` inside the test's transaction. The accessors `parrots(:george)` are
//! `Fixtures::get`.
use std::path::PathBuf;

use loco_orm::fixtures::{identify, Fixtures};
use loco_orm_conformance::ar::assoc::xo::{
    Breed, Computer, ComputersDeveloper, Developer, LiveParrot, Matey, Pirate, Ship, Treasure,
    TreasureLooter, TreasureRow,
};
use loco_orm_conformance::oracle::{self, Instants};
use loco_orm_conformance::prelude::*;

fn file(name: &str) -> PathBuf {
    oracle::root().join("tests/fixture_files").join(name)
}

/// `ERB`: `<%= ActiveRecord::FixtureSet.identify(:label) %>`.
fn erb(expr: &str) -> loco_orm::Result<String> {
    let label = expr
        .strip_prefix("ActiveRecord::FixtureSet.identify(:")
        .and_then(|s| s.strip_suffix(')'))
        .ok_or_else(|| loco_orm::Error::Configuration(format!("unexpected ERB: {expr}")))?;
    Ok(identify(label).to_string())
}

/// `fixtures :parrots, :parrots_pirates, :pirates, :treasures, :ships, :mateys`.
fn foxy() -> Fixtures {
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

macro_rules! setup {
    ($tx:ident, $fx:ident) => {
        let cx = Cx::new(&[]).await;
        let $tx = cx.tx().await;
        let $fx = foxy();
        $fx.load(&$tx).await.unwrap();
    };
}

#[tokio::test]
async fn fixtures__test_populates_timestamp_columns() {
    setup!(tx, fx);
    let george: LiveParrot = fx.get("george", &tx).await.unwrap();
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
    let pearl: Ship = fx.get("black_pearl", &tx).await.unwrap();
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
    let george: LiveParrot = fx.get("george", &tx).await.unwrap();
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
    let blackbeard: Pirate = fx.get("blackbeard", &tx).await.unwrap();
    check_instant_set("L1379", blackbeard.created_on);
    check_instant_set("L1380", blackbeard.updated_on);
}

#[tokio::test]
async fn fixtures__test_generates_unique_ids() {
    setup!(tx, fx);
    let george: LiveParrot = fx.get("george", &tx).await.unwrap();
    let louis: LiveParrot = fx.get("louis", &tx).await.unwrap();
    check("L1389", &george.id);
    check("L1390", &louis.id);
}

#[tokio::test]
async fn fixtures__test_automatically_sets_primary_key() {
    setup!(tx, fx);
    let pearl: Ship = fx.get("black_pearl", &tx).await.unwrap();
    check("L1394", &pearl);
}

#[tokio::test]
async fn fixtures__test_resolves_belongs_to_symbols() {
    setup!(tx, fx);
    let blackbeard: Pirate = fx.get("blackbeard", &tx).await.unwrap();
    let parrot = blackbeard.related(Pirate::parrot).first(&tx).await.unwrap();
    check("L1402", &parrot);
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
        .table_file::<Computer>(file("computers.yml"))
        .unwrap();
    fx.load(&tx).await.unwrap();
    let workstation: Computer = fx.get("workstation", &tx).await.unwrap();
    let developer = Developer::find(Id::new(workstation.developer), &tx)
        .await
        .unwrap();
    check("L1406", &developer);
}

#[tokio::test]
async fn fixtures__test_supports_join_tables() {
    setup!(tx, fx);
    let blackbeard: Pirate = fx.get("blackbeard", &tx).await.unwrap();
    let george: LiveParrot = fx.get("george", &tx).await.unwrap();
    let louis: LiveParrot = fx.get("louis", &tx).await.unwrap();
    let parrots = blackbeard.related(Pirate::parrots).all(&tx).await.unwrap();
    check("L1410", &parrots.iter().any(|p| p.id == george.id));
    check("L1411", &parrots.iter().any(|p| p.id == louis.id));
    let pirates = george.related(LiveParrot::pirates).all(&tx).await.unwrap();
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
    fx.load(&tx).await.unwrap();
    let david: Developer = fx.get("david", &tx).await.unwrap();
    let laptop: Computer = fx.get("laptop", &tx).await.unwrap();
    check_instant_set("L1416", david.legacy_created_at);
    check_instant_set("L1417", Some(laptop.created_at.naive_utc()));
    let joined = ComputersDeveloper::query()
        .filter(ComputersDeveloper::developer_id.eq(david.id.into_inner()))
        .filter(ComputersDeveloper::computer_id.eq(laptop.id.into_inner()))
        .take(&tx)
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
    let parrot: LiveParrot = fx.get(parrot, tx).await.unwrap();
    let want = Id::<TreasureRow>::new(identify(treasure));
    let all = parrot.related(LiveParrot::treasures).all(tx).await.unwrap();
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
    let defaults = fx.get::<LiveParrot, _>("DEFAULTS", &tx).await;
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
    let frederick: LiveParrot = fx.get("frederick", &tx).await.unwrap();
    check("L1452", &frederick.name);
}

#[tokio::test]
async fn fixtures__test_supports_label_string_interpolation() {
    setup!(tx, fx);
    let mark: Pirate = fx.get("mark", &tx).await.unwrap();
    check("L1456", &mark.catchphrase);
}

#[tokio::test]
async fn fixtures__test_supports_label_interpolation_for_integer_label() {
    setup!(tx, fx);
    let one: Pirate = fx.get("1", &tx).await.unwrap();
    check("L1460", &one.catchphrase);
}

#[tokio::test]
async fn fixtures__test_supports_polymorphic_belongs_to() {
    setup!(tx, fx);
    let sapphire: Treasure = fx.get("sapphire", &tx).await.unwrap();
    let TreasureLooter::Pirate(id) = sapphire.looter else {
        panic!("the looter is a pirate")
    };
    check("L1464", &Pirate::find(id, &tx).await.unwrap());
    let ruby: Treasure = fx.get("ruby", &tx).await.unwrap();
    let TreasureLooter::LiveParrot(id) = ruby.looter else {
        panic!("the looter is a parrot")
    };
    check("L1465", &LiveParrot::find(id, &tx).await.unwrap());
}

#[tokio::test]
async fn fixtures__test_only_generates_a_pk_if_necessary() {
    setup!(tx, fx);
    // `m = Matey.take; m.pirate = pirates(:blackbeard); m.target = pirates(:redbeard)`: the
    // table has no primary key and the fixtures wrote none.
    let _matey = Matey::query().take(&tx).await.unwrap();
    let redbeard: Pirate = fx.get("redbeard", &tx).await.unwrap();
    check("L1469", &redbeard);
}
