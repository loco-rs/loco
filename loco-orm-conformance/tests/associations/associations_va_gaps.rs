//! Unit VA (D221): validation rows of the associations area that wait on a framework feature.
//! Each is a stub with its slug in `GAPS-PP.md`.

use loco_orm::Graph;
use loco_orm_conformance::ar::ab::{Guitar, TuningPeg};
use loco_orm_conformance::ar::vi::{nil_peg, validation_of, ViGuitar, ViPeg, ViPegParams};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn associations__nested_error__test_index_in_association_order() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `guitar.tuning_pegs.create!(pitch: 1)` twice, then `peg2.pitch = nil`
    let guitar = Guitar::new().create(&tx).await.unwrap();
    let peg1 = TuningPeg::new()
        .guitar_id(guitar.id)
        .pitch(1.0)
        .create(&tx)
        .await
        .unwrap();
    let peg2 = TuningPeg::new()
        .guitar_id(guitar.id)
        .pitch(2.0)
        .create(&tx)
        .await
        .unwrap();
    let graph = Graph::update(guitar.clone().change())
        .has_many(Guitar::tuning_pegs, Graph::update(peg1.change()))
        .has_many(
            Guitar::tuning_pegs,
            Graph::update(peg2.change().pitch(None::<f64>)),
        )
        .index_errors();
    let errors = graph.validate().unwrap_err();
    let error = errors.nested(Guitar::tuning_pegs, &guitar).next().unwrap();
    check("L17", &serde_json::json!({ "__class": error.class_name() }));
    check("L18", &error.inner_error());
    check("L19", &Sym::new(error.attribute()));
    check("L20", &Sym::new(error.kind().code()));
    check("L21", &error.message());
    check("L22", error.base());
}

#[tokio::test]
async fn associations__nested_error__test_index_in_nested_attributes_order() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `guitar.update(tuning_pegs_attributes: [{ id: peg2.id, pitch: nil }])`
    let guitar = ViGuitar::new().create(&tx).await.unwrap();
    ViPeg::new()
        .guitar_id(guitar.id)
        .pitch(1.0)
        .create(&tx)
        .await
        .unwrap();
    let peg2 = ViPeg::new()
        .guitar_id(guitar.id)
        .pitch(2.0)
        .create(&tx)
        .await
        .unwrap();
    let saved = Graph::of(&guitar)
        .nested(ViGuitar::tuning_pegs, vec![nil_peg().id(peg2.id)])
        .save(&tx)
        .await;
    let errors = validation_of(saved.unwrap_err());
    let error = errors
        .nested(ViGuitar::tuning_pegs, &guitar)
        .next()
        .unwrap();
    check("L51", &serde_json::json!({ "__class": error.class_name() }));
    check("L52", &error.inner_error());
    check("L53", &Sym::new(error.attribute()));
    check("L54", &Sym::new(error.kind().code()));
    check("L55", &error.message());
    check("L56", error.base());
}

#[tokio::test]
async fn associations__nested_error__test_index_unaffected_by_reject_if() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `{ pitch: 1 }` is rejected (odd), `{ pitch: nil }` is not: the index counts the entries
    let guitar = ViGuitar::new().create(&tx).await.unwrap();
    let saved = Graph::of(&guitar)
        .nested(
            ViGuitar::tuning_pegs,
            vec![ViPegParams::new().pitch(1.0), nil_peg()],
        )
        .save(&tx)
        .await;
    let errors = validation_of(saved.unwrap_err());
    let error = errors
        .nested(ViGuitar::tuning_pegs, &guitar)
        .next()
        .unwrap();
    check("L71", &serde_json::json!({ "__class": error.class_name() }));
    check("L72", &Sym::new(error.attribute()));
    check("L73", &Sym::new(error.kind().code()));
    check("L74", &error.message());
    check("L75", error.base());
}

#[tokio::test]
async fn associations__nested_error__test_no_index_when_singular_association() {
    use loco_orm_conformance::ar::vi::{ViNestedOwner, ViNestedPet};
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    // `Owner.new(pet_attributes: { name: nil })` is never saved: `owner.valid?`
    let owner = ViNestedOwner::new();
    let graph = Graph::create(ViNestedOwner::new()).has_one(ViNestedOwner::pet, ViNestedPet::new());
    let errors = graph.validate().unwrap_err();
    let error = errors.nested(ViNestedOwner::pet, &owner).next().unwrap();
    check(
        "L106",
        &serde_json::json!({ "__class": error.class_name() }),
    );
    check("L107", &error.inner_error());
    check("L108", &Sym::new(error.attribute()));
    check("L109", &Sym::new(error.kind().code()));
    check("L110", &error.message());
    // an unsaved owner holds nothing for any column: the attributes of the draft are all nil
    let held = loco_orm::__private::PartialRow::<ViNestedOwner>::__partial(owner);
    let held: Vec<&str> = held.iter().map(|(name, _)| *name).collect();
    let attribute = |name: &str| {
        // nothing is held for an unsaved owner, so every attribute reads nil
        if held.contains(&name) {
            serde_json::json!("set")
        } else {
            serde_json::Value::Null
        }
    };
    check(
        "L111",
        &serde_json::json!({
            "__record": "Owner",
            "attributes": {
                "owner_id": attribute("owner_id"), "name": attribute("name"),
                "updated_at": attribute("updated_at"), "happy_at": attribute("happy_at"),
                "essay_id": attribute("essay_id"),
            }
        }),
    );
}

#[tokio::test]
async fn associations__has_one_associations__test_restrict_with_error_with_locale() {
    use loco_orm::messages::Messages;
    use loco_orm_conformance::ar::assoc::ag::AgRestrictedErrorOne as Firm;
    use loco_orm_conformance::ar::assoc::e3::EAccount;
    use loco_orm_conformance::ar::assoc::AsRails;
    let cx = Cx::new(&["accounts", "companies"]).await;
    let tx = cx.tx().await;
    // `activerecord.attributes.restricted_with_error_firm.account: "firm account"`
    let messages = Messages::new().relation_name(Firm::account, "firm account");
    let firm = Firm::new().name("restrict").create(&tx).await.unwrap();
    let account = firm
        .assoc(Firm::account)
        .create(EAccount::new().credit_limit(10), &tx)
        .await
        .unwrap();
    check("L298", &Some(AsRails(&account)));
    let destroyed = firm.clone().delete(&tx).await;
    let errors = messages.translate::<Firm>(
        destroyed
            .as_ref()
            .err()
            .and_then(Error::validation)
            .unwrap(),
    );
    check("L302/0:assert", &!errors.full_messages().is_empty());
    check("L303", &errors.full_messages().first());
    check(
        "L304",
        &Firm::query()
            .filter(Firm::name.eq("restrict"))
            .exists(&tx)
            .await
            .unwrap(),
    );
    check(
        "L305",
        &firm.related(Firm::account).exists(&tx).await.unwrap(),
    );
}
