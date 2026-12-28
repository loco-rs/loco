//! Unit VA (D221): validation rows of the associations area that wait on a framework feature.
//! The nested-error rows are ported (BE, D507).

use loco_orm::Graph;
use loco_orm_conformance::ar::ab::{Guitar, TuningPeg};
use loco_orm_conformance::ar::vi::{nil_peg, validation_of, ViGuitar, ViPeg, ViPegParams};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use loco_orm_conformance::ser_foreign::inner_error;

#[tokio::test]
async fn associations__nested_error__test_index_in_association_order() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `guitar.tuning_pegs.create!(pitch: 1)` twice, then `peg2.pitch = nil`
    let guitar = Guitar::new().create().on(&tx).await.unwrap();
    let peg1 = TuningPeg::new()
        .set(TuningPeg::guitar_id, guitar.id)
        .set(TuningPeg::pitch, 1.0)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let peg2 = TuningPeg::new()
        .set(TuningPeg::guitar_id, guitar.id)
        .set(TuningPeg::pitch, 2.0)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let graph = Graph::update(guitar.clone().change())
        .has_many(Guitar::tuning_pegs, Graph::update(peg1.clone().change()))
        .has_many(
            Guitar::tuning_pegs,
            Graph::update(peg2.change().set(TuningPeg::pitch, None::<f64>)),
        )
        .index_errors();
    // The pegs as assigned: the error's index says which one it is about.
    let pegs = [
        peg1,
        TuningPeg {
            pitch: None,
            ..peg2
        },
    ];
    let errors = graph.validate().unwrap_err();
    let error = errors.nested(Guitar::tuning_pegs, &guitar).next().unwrap();
    check("L17", &serde_json::json!({ "__class": error.class_name() }));
    let failing = &pegs[error.index().unwrap()];
    check("L18", &inner_error(&error.inner_error(), &failing.ser()));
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
    let guitar = ViGuitar::new().create().on(&tx).await.unwrap();
    ViPeg::new()
        .set(ViPeg::guitar_id, guitar.id)
        .set(ViPeg::pitch, 1.0)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let peg2 = ViPeg::new()
        .set(ViPeg::guitar_id, guitar.id)
        .set(ViPeg::pitch, 2.0)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let saved = Graph::of(&guitar)
        .nested(ViGuitar::tuning_pegs, vec![nil_peg().id(peg2.id)])
        .save()
        .on(&tx)
        .await;
    let errors = validation_of(saved.unwrap_err());
    let error = errors
        .nested(ViGuitar::tuning_pegs, &guitar)
        .next()
        .unwrap();
    check("L51", &serde_json::json!({ "__class": error.class_name() }));
    let failing = ViPeg {
        pitch: None,
        ..peg2
    };
    check("L52", &inner_error(&error.inner_error(), &failing.ser()));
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
    let guitar = ViGuitar::new().create().on(&tx).await.unwrap();
    let saved = Graph::of(&guitar)
        .nested(
            ViGuitar::tuning_pegs,
            vec![ViPegParams::new().pitch(1.0), nil_peg()],
        )
        .save()
        .on(&tx)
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

/// `Owner` of `AssociationsNestedErrorWithSingularAssociationTest`: `has_one :pet`,
/// `accepts_nested_attributes_for :pet`.
#[model(table_name = "owners")]
#[has_one(pet: SingularPet, foreign_key = owner_id, autosave)]
pub struct SingularOwner {
    #[primary_key]
    pub owner_id: Id<SingularOwner>,
    pub name: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<chrono::NaiveDateTime>,
    pub happy_at: Option<chrono::NaiveDateTime>,
    pub essay_id: Option<String>,
}
loco_orm_conformance::ser_model!(SingularOwner);

/// Its `Pet`: `validates_presence_of :name`.
#[model(table_name = "pets")]
pub struct SingularPet {
    #[primary_key]
    pub pet_id: Id<SingularPet>,
    #[validate(presence)]
    pub name: Option<String>,
    pub owner_id: Option<Id<SingularOwner>>,
    #[column(name = "integer")]
    pub integer_: Option<i32>,
    #[timestamp(created)]
    pub created_at: chrono::NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: chrono::NaiveDateTime,
}
loco_orm_conformance::ser_model!(SingularPet);

#[tokio::test]
async fn associations__nested_error__test_no_index_when_singular_association() {
    let cx = Cx::new(&["owners", "pets"]).await;
    let tx = cx.tx().await;
    // `Owner.new(pet_attributes: { name: nil })` with `index_nested_attribute_errors = true`: a
    // singular association is never indexed. `error.base` is the record the caller hands in, a value of the model, so
    // it is a stored owner whose key is taken off for the comparison; the unsaved pet is written out (D6256).
    let owner = SingularOwner::new().create().on(&tx).await.unwrap();
    let graph = Graph::create(SingularOwner::new())
        .has_one(
            SingularOwner::pet,
            SingularPet::new().set(SingularPet::name, None::<String>),
        )
        .index_errors();
    let errors = graph.validate().unwrap_err();
    let error = errors.nested(SingularOwner::pet, &owner).next().unwrap();
    check(
        "L106",
        &serde_json::json!({ "__class": error.class_name() }),
    );
    // The pet is unsaved: no attribute has a value.
    let pet = serde_json::json!({
        "__record": "Pet",
        "attributes": {
            "pet_id": null, "name": null, "owner_id": null, "integer": null, "created_at": null, "updated_at": null
        }
    });
    check("L107", &inner_error(&error.inner_error(), &pet));
    check("L108", &Sym::new(error.attribute()));
    check("L109", &Sym::new(error.kind().code()));
    check("L110", &error.message());
    let mut base = error.base().ser();
    base["attributes"]["owner_id"] = serde_json::Value::Null;
    check("L111", &base);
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
    let firm = Firm::new()
        .set(Firm::name, "restrict")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let account = firm
        .assoc(Firm::account)
        .create(EAccount::new().set(EAccount::credit_limit, 10))
        .on(&tx)
        .await
        .unwrap();
    check("L298", &Some(AsRails(&account)));
    let destroyed = firm.clone().destroy().on(&tx).await;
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
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L305",
        &firm.related(Firm::account).exists().on(&tx).await.unwrap(),
    );
}
