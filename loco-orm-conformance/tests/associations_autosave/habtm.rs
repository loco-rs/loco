//! The two `has_and_belongs_to_many` classes that include `AutosaveAssociationOnACollectionAssociationTests`
//! next to `birds`: `:autosaved_parrots` (`autosave: true`) and `:parrots` (nested attributes, which turn
//! `autosave` on). A shared test runs its body once more for each, against the answers of that class.
use loco_orm_conformance::prelude::*;

/// `save(**) { super; raise "Oh noes!" }` on one parrot.
pub const OH_NOES: &str = "Oh noes!";
/// `cancel_save_from_callback = true` on one parrot.
pub const CANCEL: &str = "cancel the save";

macro_rules! pair {
    ($Pirate:ident, $Parrot:ident, $rel:ident, #[$habtm:meta]) => {
        #[model(table_name = "pirates", params)]
        #[$habtm]
        pub struct $Pirate {
            pub id: Id<$Pirate>,
            #[validate(presence)]
            pub catchphrase: Option<String>,
        }
        loco_orm_conformance::ser_model!($Pirate);

        #[model(table_name = "parrots", callbacks, params)]
        pub struct $Parrot {
            pub id: Id<$Parrot>,
            #[validate(presence)]
            pub name: Option<String>,
        }
        loco_orm_conformance::ser_model!($Parrot);

        impl Callbacks for $Parrot {
            fn callbacks(chain: &mut Chain<Self>) {
                chain.before_save(|draft| {
                    if draft.get(Self::name).as_deref() == Some(CANCEL) {
                        return Err(Error::aborted::<Self>(Op::Create));
                    }
                    Ok(())
                });
            }

            #[allow(
                clippy::unused_async_trait_impl,
                reason = "the Callbacks trait fixes the async signature; test code"
            )]
            async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
                if self.name.as_deref() == Some(OH_NOES) {
                    return Err(Error::Configuration(OH_NOES.to_owned()));
                }
                Ok(())
            }
        }

        impl $Pirate {
            /// `Pirate.create(catchphrase: ..)` with its two parrots.
            pub async fn with_parrots(tx: &Transaction<'_>) -> (Self, Vec<$Parrot>) {
                let pirate = Self::new()
                    .set(Self::catchphrase, "Don' botharrr talkin' like one, savvy?")
                    .create()
                    .on(tx)
                    .await
                    .unwrap();
                for name in ["Posideons Killer", "Killer bandita Dionne"] {
                    Graph::of(&pirate)
                        .habtm(Self::$rel, $Parrot::new().set($Parrot::name, name))
                        .save()
                        .on(tx)
                        .await
                        .unwrap();
                }
                let parrots = pirate.stored(tx).await.1;
                (pirate, parrots)
            }

            /// The catchphrase and the parrots as the database holds them.
            pub async fn stored(&self, tx: &Transaction<'_>) -> (String, Vec<$Parrot>) {
                let parrots = self.related(Self::$rel).order($Parrot::id);
                (
                    Self::find(self.id)
                        .on(tx)
                        .await
                        .unwrap()
                        .catchphrase
                        .unwrap(),
                    parrots.all().on(tx).await.unwrap(),
                )
            }
        }
    };
}

pair!(
    AutosavedPirate,
    AutosavedParrot,
    autosaved_parrots,
    #[has_and_belongs_to_many(autosaved_parrots: AutosavedParrot, join_table = "parrots_pirates", foreign_key = "pirate_id", association_foreign_key = "parrot_id", autosave)]
);
pair!(
    NestedPirate,
    NestedParrot,
    parrots,
    #[has_and_belongs_to_many(parrots: NestedParrot, join_table = "parrots_pirates", foreign_key = "pirate_id", association_foreign_key = "parrot_id", nested(allow_destroy))]
);

/// Run `$body!(Pirate, Parrot, relation)` for each class, against the answers recorded for it.
macro_rules! each_habtm_class {
    ($body:ident) => {
        loco_orm_conformance::oracle::use_class(
            "TestAutosaveAssociationOnAHasAndBelongsToManyAssociation",
        );
        $body!(
            crate::habtm::AutosavedPirate,
            crate::habtm::AutosavedParrot,
            crate::habtm::AutosavedPirate::autosaved_parrots
        );
        loco_orm_conformance::oracle::use_class("WithAcceptsNestedAttributes");
        $body!(
            crate::habtm::NestedPirate,
            crate::habtm::NestedParrot,
            crate::habtm::NestedPirate::parrots
        );
    };
}
pub(crate) use each_habtm_class;

/// `pirate` with both of its loaded parrots renamed.
macro_rules! renamed_parrots {
    ($pirate:expr, $parrots:expr, $Parrot:ty, $rel:expr, $names:expr) => {
        Graph::of($pirate)
            .habtm_loaded(
                $rel,
                Graph::update($parrots[0].clone().change().set(<$Parrot>::name, $names[0])),
            )
            .habtm_loaded(
                $rel,
                Graph::update($parrots[1].clone().change().set(<$Parrot>::name, $names[1])),
            )
    };
}
pub(crate) use renamed_parrots;
