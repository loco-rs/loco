//! Unit AB (D200): the `autosave_association_test` and `belongs_to_associations_test`
//! remainders that a feature of this unit (a counter cache on a `#[polymorphic]`) or an earlier
//! one (`touch` on a `#[polymorphic]`, D189) made portable, and the two `should_not_load_the_
//! associated_model` rows that never had a function.
#![allow(non_snake_case)]
use loco_orm_conformance::ar::ab::*;
use loco_orm_conformance::ar::assoc::a5::{Account, Bird, Firm, Pirate, Ship};
use loco_orm_conformance::ar::assoc::k1::Toy;
use loco_orm_conformance::ar::hc::{Parrot as HcParrot, Pirate as HcPirate};
use loco_orm_conformance::ar::vi::{ViParrot, ViPirate};
use loco_orm_conformance::oracle::{check_relation_sql, use_class};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "accounts",
    "companies",
    "developers",
    "projects",
    "topics",
    "developers_projects",
    "computers",
    "authors",
    "author_addresses",
    "essays",
    "posts",
    "tags",
    "taggings",
    "comments",
    "sponsors",
    "members",
    "nodes",
    "cpk_books",
];

const CATCH: &str = "Don' botharrr talkin' like one, savvy?";

/// Rails counts the `SAVEPOINT` / `RELEASE` of a write's transaction; `capture` leaves it out.
const WRAP: usize = 2;

#[tokio::test]
async fn autosave_association__test_should_not_load_the_associated_model_4() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    Ship::new()
        .set(Ship::name, "Nights Dirty Lightning")
        .set(Ship::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `@pirate.catchphrase = "Arr"; @pirate.save!` under `assert_queries_count(3)`: the save is
    // one `UPDATE` in its own transaction; the has_one ship is not read.
    let (saved, sql) = capture(
        Graph::update(pirate.clone().change().set(Pirate::catchphrase, "Arr"))
            .save()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L1797", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn autosave_association__test_should_not_load_the_associated_model_5() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship = Ship::new()
        .set(Ship::name, "Nights Dirty Lightning")
        .set(Ship::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `@ship.name = "The Vile Serpent"; @ship.save!` under `assert_queries_count(3)`: one
    // `UPDATE`; the belongs_to pirate is not read.
    let (saved, sql) = capture(
        Graph::update(ship.clone().change().set(Ship::name, "The Vile Serpent"))
            .save()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L1999", &(sql.statements.len() + WRAP));
}

async fn tags_of(
    post: Id<CountedTaggedPost>,
    comment: Id<CountedTaggedComment>,
    tx: &Transaction<'_>,
) -> (Option<i32>, Option<i32>) {
    (
        CountedTaggedPost::find(post)
            .on(tx)
            .await
            .unwrap()
            .tags_count,
        CountedTaggedComment::find(comment)
            .on(tx)
            .await
            .unwrap()
            .tags_count,
    )
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_counter_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tagging = CountingTagging::find(1).on(&tx).await.unwrap();
    let post = CountedTaggedPost::find(1).on(&tx).await.unwrap();
    let comment = CountedTaggedComment::find(1).on(&tx).await.unwrap();
    check("L1393", &comment.id);
    // `tagging.taggable = comment; tagging.save!`: the post counts one fewer, the comment one
    // more (`post.reload.tags_count` / `comment.reload.tags_count` after the write).
    let moved = tagging
        .change()
        .set(
            CountingTagging::taggable,
            CountingTaggingTaggable::CountedTaggedComment(comment.id),
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    let (post_tags, comment_tags) = tags_of(post.id, comment.id, &tx).await;
    check("L1395/1:assert_equal", &comment_tags);
    check("L1395/4:assert_equal", &post_tags);
    // `tagging.taggable_type = "Post"; tagging.taggable_id = post.id; tagging.save!`: back.
    moved
        .change()
        .set(
            CountingTagging::taggable,
            CountingTaggingTaggable::CountedTaggedPost(post.id),
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    let (post_tags, comment_tags) = tags_of(post.id, comment.id, &tx).await;
    check("L1402/1:assert_equal", &post_tags);
    check("L1402/4:assert_equal", &comment_tags);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_destroying_polymorphic_child_with_unloaded_parent_and_touch_is_possible_with_has_many_inversing(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // An explicit key leaves the table's PostgreSQL sequence where it was (a sequence is not
    // rolled back with the transaction, and `test_polymorphic_with_custom_primary_key` reads the
    // first value of the same one).
    let toy = Toy::new()
        .set(Toy::toy_id, Id::new(900))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let sponsor = SponsorWithTouchInverse::new()
        .set(SponsorWithTouchInverse::sponsorable, toy.toy_id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = SponsorWithTouchInverse::query()
        .count()
        .on(&tx)
        .await
        .unwrap() as i64;
    // `SponsorWithTouchInverse.find(sponsor.id).destroy`: the touch of the parent never loaded.
    SponsorWithTouchInverse::find(sponsor.id)
        .on(&tx)
        .await
        .unwrap()
        .destroy()
        .on(&tx)
        .await
        .unwrap();
    let after = SponsorWithTouchInverse::query()
        .count()
        .on(&tx)
        .await
        .unwrap() as i64;
    check("L1616", &(after - before));
    check("L1616/1:assert_equal", &after);
}

#[tokio::test]
async fn autosave_association__test_not_resaved_when_unchanged() {
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let firm = Firm::query()
        .filter(Firm::type_.eq("Firm"))
        .order(Firm::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let account = Account::query()
        .order(Account::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `firm.name += "-changed"; firm.save!` with the account loaded: one `UPDATE` of the firm,
    // the loaded account is unchanged and is not written.
    let renamed = format!("{}-changed", firm.name.clone().unwrap());
    let (saved, sql) = capture(
        Graph::update(firm.clone().change().set(Firm::name, renamed))
            .has_one(Firm::account, Graph::of(&account))
            .save()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L276", &(sql.statements.len() + WRAP));
    // `firm.account = Account.first; firm.save!`: the account already belongs to the firm and
    // nothing changed, so nothing is sent (no transaction either).
    let (saved, sql) = capture(
        Graph::of(&firm)
            .has_one(Firm::account, Graph::of(&account))
            .save()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L280", &sql.statements.len());
    // `firm = Firm.first.dup; firm.account = Account.first; firm.save!`: the new firm is
    // inserted and the existing account moves to it.
    let copy = || {
        Firm::new()
            .set(Firm::type_, "Firm")
            .set(Firm::name, firm.name.clone().unwrap())
    };
    let (saved, sql) = capture(
        Graph::create(copy())
            .has_one(Firm::account, Graph::of(&account))
            .save()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L284", &(sql.statements.len() + WRAP));
    // `Account.first.dup`: a new firm and a new account.
    let (saved, sql) = capture(
        Graph::create(copy())
            .has_one(
                Firm::account,
                Account::new().set(Account::credit_limit, account.credit_limit.unwrap()),
            )
            .save()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L288", &(sql.statements.len() + WRAP));
}

#[tokio::test]
async fn autosave_association__test_should_save_new_record_that_has_same_value_as_existing_record_marked_for_destruction_on_field_that_has_unique_index(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Bird.lease_connection.add_index :birds, :name, unique: true`
    loco_orm::raw::execute("CREATE UNIQUE INDEX index_birds_on_name ON birds (name)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut birds = Vec::new();
    for i in 0..3 {
        birds.push(
            pirate
                .assoc(Pirate::birds)
                .create(Bird::new().set(Bird::name, format!("unique_birds_{i}")))
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    // `birds[0].mark_for_destruction; birds.build(name: birds[0].name); save!`: the destroy runs
    // before the insert that reuses its name.
    Graph::of(&pirate)
        .has_many(Pirate::birds, Destroy(birds[0].clone()))
        .has_many(
            Pirate::birds,
            Bird::new().set(Bird::name, birds[0].name.clone().unwrap()),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1442",
        &pirate
            .related(Pirate::birds)
            .order(Bird::id)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_primary_key_joins_on_correct_column(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Client.joins(:firm_with_primary_key).to_sql`: the join reads the firm under Rails' own
    // alias, on the firm's `name` and not on its `id`.
    let (rows, sql) = capture(
        AbClient::query()
            .join_alias::<FirmWithPrimaryKeysCompanies, _, _>(AbClient::firm_with_primary_key)
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    check_relation_sql("L115", &sql);
    check_relation_sql("L116", &sql);
}

#[tokio::test]
async fn associations__join_model__test_belongs_to_polymorphic_with_counter_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CountedTaggedPost::find(1).on(&tx).await.unwrap();
    check("L333", &post.tags_count);
    // `posts(:welcome).taggings.create(tag: tags(:general))`
    let tagging = post
        .assoc(CountedTaggedPost::taggings)
        .create(CountingTagging::new().set(CountingTagging::tag_id, Id::<AbTag>::new(1)))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L335",
        &CountedTaggedPost::find(post.id)
            .on(&tx)
            .await
            .unwrap()
            .tags_count,
    );
    tagging.destroy().on(&tx).await.unwrap();
    check(
        "L337",
        &CountedTaggedPost::find(post.id)
            .on(&tx)
            .await
            .unwrap()
            .tags_count,
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CountedTaggedPost::find(1).on(&tx).await.unwrap();
    // `post.tags.create!(name: "doomed")`
    let tag = post
        .assoc(CountedTaggedPost::tags)
        .create(AbTag::new().set(AbTag::name, "doomed"))
        .on(&tx)
        .await
        .unwrap();
    let before = CountedTaggedPost::find(post.id)
        .on(&tx)
        .await
        .unwrap()
        .tags_count;
    // `posts(:welcome).tags.delete(tag)`
    post.assoc(CountedTaggedPost::tags)
        .delete(&tag)
        .on(&tx)
        .await
        .unwrap();
    let after = CountedTaggedPost::find(post.id)
        .on(&tx)
        .await
        .unwrap()
        .tags_count;
    check("L612", &(after.unwrap() - before.unwrap()));
    check("L612/1:assert_equal", &after);
}

macro_rules! guitar_with_pegs {
    () => {
        Graph::create(Guitar::new())
            .has_many(
                Guitar::tuning_pegs,
                TuningPeg::new().set(TuningPeg::pitch, 440.0),
            )
            .has_many(Guitar::tuning_pegs, TuningPeg::new())
            .index_errors()
    };
}

/// The kinds a peg without a pitch is invalid for, and whether the peg with one is valid.
fn peg_kinds(
    graph: Result<(), loco_orm::error::ValidationErrors>,
) -> Option<Vec<loco_orm::error::ErrorKind>> {
    graph
        .err()
        .map(|e| e.kinds_on(TuningPeg::pitch).cloned().collect())
}

#[tokio::test]
async fn autosave_association__test_errors_should_be_indexed_when_passed_as_array() {
    // `check` needs a test in progress; `Graph::validate` takes no database.
    let _cx = Cx::new(&[]).await;
    let not_a_number = loco_orm::error::ErrorKind::NotANumber { value: None };
    // `tuning_peg_invalid.valid?` is false for `not_a_number`; the valid one passes.
    check(
        "L604",
        &(peg_kinds(Graph::create(TuningPeg::new()).validate()) == Some(vec![not_a_number])),
    );
    check(
        "L605",
        &(peg_kinds(Graph::create(TuningPeg::new().set(TuningPeg::pitch, 440.0)).validate())
            .is_none()),
    );
    let errors = guitar_with_pegs!().validate().unwrap_err();
    check(
        "L606",
        &(errors
            .kinds_on_assoc_at(Guitar::tuning_pegs, 1, TuningPeg::pitch)
            .count()
            == 1),
    );
    check(
        "L607",
        &errors
            .on_assoc_at(Guitar::tuning_pegs, 1, TuningPeg::pitch)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
    check(
        "L608",
        &errors
            .on_assoc(Guitar::tuning_pegs, TuningPeg::pitch)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
}

/// `errors.details`: Rails adds the rejected value (`nil` for a missing number), which the
/// error carries.
fn details_with_value<'a>(
    kinds: impl Iterator<Item = &'a loco_orm::error::ErrorKind>,
) -> serde_json::Value {
    serde_json::Value::Array(
        kinds
            .map(|k| match k {
                loco_orm::error::ErrorKind::NotANumber { value } => {
                    serde_json::json!({ ":error": { "__sym": k.code() }, ":value": value })
                }
                other => serde_json::json!({ ":error": { "__sym": other.code() } }),
            })
            .collect(),
    )
}

#[tokio::test]
async fn autosave_association__test_errors_details_should_be_indexed_when_passed_as_array() {
    // `check` needs a test in progress; `Graph::validate` takes no database.
    let _cx = Cx::new(&[]).await;
    let not_a_number = loco_orm::error::ErrorKind::NotANumber { value: None };
    check(
        "L651",
        &(peg_kinds(Graph::create(TuningPeg::new()).validate()) == Some(vec![not_a_number])),
    );
    check(
        "L652",
        &(peg_kinds(Graph::create(TuningPeg::new().set(TuningPeg::pitch, 440.0)).validate())
            .is_none()),
    );
    let errors = guitar_with_pegs!().validate().unwrap_err();
    check(
        "L653",
        &(errors
            .kinds_on_assoc_at(Guitar::tuning_pegs, 1, TuningPeg::pitch)
            .count()
            == 1),
    );
    check(
        "L654",
        &details_with_value(errors.kinds_on_assoc_at(Guitar::tuning_pegs, 1, TuningPeg::pitch)),
    );
    check(
        "L655",
        &details_with_value(errors.kinds_on_assoc(Guitar::tuning_pegs, TuningPeg::pitch)),
    );
}

/// `assert_queries_count(3) { @pirate.catchphrase = "Arr"; @pirate.save! }` and then, with the
/// collection loaded, `assert_queries_count(5)` for the catchphrase and both children: the
/// unloaded collection is not read, and each changed row is one `UPDATE`.
#[tokio::test]
async fn autosave_association__test_should_not_load_the_associated_models_if_they_were_not_loaded_yet(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut birds = Vec::new();
    for name in ["Posideons Killer", "Killer bandita Dionne"] {
        birds.push(
            pirate
                .assoc(Pirate::birds)
                .create(Bird::new().set(Bird::name, name))
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    let (saved, sql) = capture(
        Graph::update(pirate.clone().change().set(Pirate::catchphrase, "Arr"))
            .save()
            .on(&tx),
    )
    .await;
    let pirate = saved.unwrap();
    check("L2164", &(sql.statements.len() + WRAP));
    let (saved, sql) = capture(
        Graph::update(pirate.change().set(Pirate::catchphrase, "Yarr"))
            .has_many(
                Pirate::birds,
                Graph::update(birds[0].clone().change().set(Bird::name, "Grace OMalley")),
            )
            .has_many(
                Pirate::birds,
                Graph::update(
                    birds[1]
                        .clone()
                        .change()
                        .set(Bird::name, "Privateers Greed"),
                ),
            )
            .save()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L2168", &(sql.statements.len() + WRAP));

    // The same module test runs again for a habtm (`:autosaved_parrots`) and a habtm with nested
    // attributes (`:parrots`): Rails records both classes on these lines (D205), so the trace
    // is switched to each class in turn. The children are linked through `parrots_pirates`.
    macro_rules! habtm_variant {
        ($class:literal, $Pirate:ty, $Parrot:ty, $rel:expr) => {{
            use_class($class);
            let pirate = <$Pirate>::new()
                .set(<$Pirate>::catchphrase, CATCH)
                .create()
                .on(&tx)
                .await
                .unwrap();
            for name in ["Posideons Killer", "Killer bandita Dionne"] {
                Graph::of(&pirate)
                    .habtm($rel, <$Parrot>::new().set(<$Parrot>::name, name))
                    .save()
                    .on(&tx)
                    .await
                    .unwrap();
            }
            let parrots = pirate
                .related($rel)
                .order(<$Parrot>::id)
                .all()
                .on(&tx)
                .await
                .unwrap();
            let (saved, sql) = capture(
                Graph::update(pirate.clone().change().set(<$Pirate>::catchphrase, "Arr"))
                    .save()
                    .on(&tx),
            )
            .await;
            let pirate = saved.unwrap();
            check("L2164", &(sql.statements.len() + WRAP));
            let (saved, sql) = capture(
                Graph::update(pirate.change().set(<$Pirate>::catchphrase, "Yarr"))
                    .habtm_loaded(
                        $rel,
                        Graph::update(
                            parrots[0]
                                .clone()
                                .change()
                                .set(<$Parrot>::name, "Grace OMalley"),
                        ),
                    )
                    .habtm_loaded(
                        $rel,
                        Graph::update(
                            parrots[1]
                                .clone()
                                .change()
                                .set(<$Parrot>::name, "Privateers Greed"),
                        ),
                    )
                    .save()
                    .on(&tx),
            )
            .await;
            saved.unwrap();
            check("L2168", &(sql.statements.len() + WRAP));
        }};
    }
    habtm_variant!(
        "TestAutosaveAssociationOnAHasAndBelongsToManyAssociation",
        ViPirate,
        ViParrot,
        ViPirate::autosaved_parrots
    );
    habtm_variant!(
        "WithAcceptsNestedAttributes",
        HcPirate,
        HcParrot,
        HcPirate::parrots
    );
}
