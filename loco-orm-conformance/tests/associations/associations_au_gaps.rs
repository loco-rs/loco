//! Rows of unit AU (D209) triaged to a known gap (associations); see GAPS-PP.
#![allow(non_snake_case)]
use crate::common::{gap, relation};
use loco_orm::raw;
use loco_orm_conformance::ar::assoc::f1;
use loco_orm_conformance::ar::assoc::h1::select_all;
use loco_orm_conformance::ar::assoc::t1::Club;
use loco_orm_conformance::ar::au::{
    take_cb_log, AuAccount, AuAuthor, AuLoadedFirm, CbAuthor, CbParrot, CbPirate, CbPost,
    CbTreasure, InvalidOwner, TouchPet,
};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__belongs_to_associations__test_save_of_record_with_loaded_belongs_to() {
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    // `Account.find(id).save!` and `Account.includes(:firm).find(id).save!`: both read the record
    // (the second with its firm loaded) and write it back.
    async fn saves(tx: &Transaction<'_>) -> bool {
        let plain = AuAccount::find(1, tx).await.expect("account");
        let loaded = AuAccount::query()
            .filter(AuAccount::id.eq(plain.id))
            .with(AuAccount::firm)
            .first(tx)
            .await
            .expect("account with firm")
            .expect("an account");
        let first = plain.change().update(tx).await;
        let second = loaded.into_model().change().update(tx).await;
        match (first, second) {
            (Ok(_), Ok(_)) => true,
            (Err(error), _) | (_, Err(error)) => panic!("save failed: {error}"),
        }
    }
    check("L1201", &saves(&tx).await);
    // `@account.firm.delete`: the account's firm is gone; saving still works.
    AuLoadedFirm::find(1, &tx)
        .await
        .expect("firm")
        .delete(&tx)
        .await
        .expect("deleted");
    check("L1208", &saves(&tx).await);
}

#[tokio::test]
async fn associations__callbacks__test_dont_add_if_before_callback_raises_exception() {
    let cx = Cx::new(&[
        "posts",
        "authors",
        "author_addresses",
        "projects",
        "developers",
    ])
    .await;
    let tx = cx.tx().await;
    check("L18", &take_cb_log());
    let david = CbAuthor::find(1, &tx).await.expect("david");
    let authorless = CbPost::find(3, &tx).await.expect("authorless");
    let members = || david.related(CbAuthor::unchangeable_posts);
    let (rows, sql) = capture(members().all(&tx)).await;
    check_relation_sql("L198", &sql);
    rows.expect("posts");
    // `before_add` raises: the add is refused and nothing is logged or written.
    let refused = david
        .assoc(CbAuthor::unchangeable_posts)
        .push(&authorless, &tx)
        .await;
    match refused {
        Err(Error::Aborted { .. }) => {}
        other => panic!("expected the add to be refused, got {other:?}"),
    }
    check("L203", &take_cb_log());
    let (rows, sql) = capture(members().all(&tx)).await;
    check_relation_sql("L204", &sql);
    rows.expect("posts");
    let david = CbAuthor::find(1, &tx).await.expect("david reloaded");
    let (rows, sql) = capture(david.related(CbAuthor::unchangeable_posts).all(&tx)).await;
    check_relation_sql("L206", &sql);
    rows.expect("posts");
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_destroy_associations_destroys_multiple_associations(
) {
    // `george.destroy_associations`: the join rows of every habtm go, the pirates and treasures
    // stay: `clear` of each relation.
    let cx = Cx::new(&["parrots", "pirates", "parrots_pirates", "treasures"]).await;
    let tx = cx.tx().await;
    let george = CbParrot::find(380_982_691, &tx).await.expect("george");
    let (pirates, sql) = capture(george.related(CbParrot::pirates).all(&tx)).await;
    check_relation_sql("L495", &sql);
    pirates.expect("pirates");
    let (treasures, sql) = capture(george.related(CbParrot::treasures).all(&tx)).await;
    check_relation_sql("L496", &sql);
    treasures.expect("treasures");
    let before = (
        CbPirate::query().count(&tx).await.expect("count"),
        CbTreasure::query().count(&tx).await.expect("count"),
    );
    george
        .assoc(CbParrot::pirates)
        .clear(&tx)
        .await
        .expect("clear");
    george
        .assoc(CbParrot::treasures)
        .clear(&tx)
        .await
        .expect("clear");
    let after = (
        CbPirate::query().count(&tx).await.expect("count"),
        CbTreasure::query().count(&tx).await.expect("count"),
    );
    // `assert_no_difference` of both counts, asserted without an oracle key (D180).
    if before != after {
        panic!("clear deleted rows: {before:?} -> {after:?}");
    }
    let id = george.id.into_inner();
    async fn join(tx: &Transaction<'_>, id: i64, table: &str, other: &str) -> Vec<(i64, i64)> {
        raw::query::<(i64, i64)>(&format!(
            "SELECT parrot_id, {other} FROM {table} WHERE parrot_id = {id}"
        ))
        .all(tx)
        .await
        .expect("join rows")
    }
    let rows = join(&tx, id, "parrots_pirates", "pirate_id").await;
    check(
        "L505",
        &select_all(
            &["parrot_id", "pirate_id"],
            &rows
                .iter()
                .map(|(a, b)| vec![a.to_string(), b.to_string()])
                .collect::<Vec<_>>(),
        ),
    );
    check(
        "L506",
        &relation("Pirate", &george.related(CbParrot::pirates).all(&tx).await),
    );
    let rows = join(&tx, id, "parrots_treasures", "treasure_id").await;
    check(
        "L509",
        &select_all(
            &["parrot_id", "treasure_id"],
            &rows
                .iter()
                .map(|(a, b)| vec![a.to_string(), b.to_string()])
                .collect::<Vec<_>>(),
        ),
    );
    check(
        "L510",
        &relation(
            "Treasure",
            &george.related(CbParrot::treasures).all(&tx).await,
        ),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_with_validate_false_does_not_run_associated_validation_callbacks_on_create(
) {
    // associations/has_and_belongs_to_many_associations_test.rb:865: `treasure.rich_people << rich_person` on a new treasure, then `valid?` and `rich_people.size`: the row asserts the in-memory target and that the associated record's validation callbacks did not run.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_with_validate_false_does_not_run_associated_validation_callbacks_on_update(
) {
    // associations/has_and_belongs_to_many_associations_test.rb:876: `treasure.rich_people << rich_person` on a new treasure, then `valid?` and `rich_people.size`: the row asserts the in-memory target and that the associated record's validation callbacks did not run.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__has_one_associations__test_save_of_record_with_loaded_has_one() {
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let firm = AuLoadedFirm::find(1, &tx).await.expect("firm");
    // The record carries the `aaaa..` column (64 characters in SQLite, cut to 63 by Postgres); the
    // model maps neither, so the recorded NULL is added under the dialect's own name.
    let account = firm
        .related(AuLoadedFirm::account)
        .first(&tx)
        .await
        .expect("account");
    let mut recorded = loco_orm_conformance::ser::Ser::ser(&account);
    let long = if matches!(cx.dialect(), Dialect::Sqlite) {
        64
    } else {
        63
    };
    recorded["attributes"]
        .as_object_mut()
        .expect("attributes")
        .insert("a".repeat(long), serde_json::Value::Null);
    check("L554", &recorded);
    async fn saves(tx: &Transaction<'_>) -> bool {
        let plain = AuLoadedFirm::find(1, tx).await.expect("firm");
        let loaded = AuLoadedFirm::query()
            .filter(AuLoadedFirm::id.eq(plain.id))
            .with(AuLoadedFirm::account)
            .first(tx)
            .await
            .expect("firm with account")
            .expect("a firm");
        let first = plain.change().update(tx).await;
        let second = loaded.into_model().change().update(tx).await;
        match (first, second) {
            (Ok(_), Ok(_)) => true,
            (Err(error), _) | (_, Err(error)) => panic!("save failed: {error}"),
        }
    }
    check("L556", &saves(&tx).await);
    // `@firm.account.destroy`
    let account = firm
        .related(AuLoadedFirm::account)
        .first(&tx)
        .await
        .expect("account")
        .expect("an account");
    account.delete(&tx).await.expect("destroyed");
    check("L563", &saves(&tx).await);
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_autosave_with_primary_key_manually_set() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let post = f1::Post::new()
        .id(Id::new(1234))
        .title("Some title")
        .body("Some content")
        .create(&tx)
        .await
        .expect("post");
    // `author = Author.new(id: 33); author.post = post; author.save`
    let author = Graph::create(AuAuthor::new().id(Id::new(33)).name("Hank Moody"))
        .has_one(AuAuthor::post, Graph::of(&post))
        .save(&tx)
        .await
        .expect("saved");
    let found = author
        .related(AuAuthor::post)
        .first(&tx)
        .await
        .expect("post");
    check("L768", &found);
    check("L769", &found);
}

#[tokio::test]
async fn associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_create_wont_cache_association_so_fetching_after_transaction_commit_works(
) {
    // associations/has_one_associations_test.rb:813: `assert_queries_count(6)` around a `Chef.create` with a polymorphic has_one that touches: the statement count of the in-memory create is the assertion.
    if gap("touch-statement-count") {
        return;
    }
    unreachable!("known gap: touch-statement-count");
}

#[tokio::test]
async fn associations__has_one_through_associations__test_save_of_record_with_loaded_has_one_through(
) {
    let cx = Cx::new(&[
        "members",
        "clubs",
        "memberships",
        "sponsors",
        "organizations",
    ])
    .await;
    let tx = cx.tx().await;
    // `@member.club` is groucho's current membership's club: the fixture `boring_club`.
    let club = Club::find(1_068_705_287, &tx).await.expect("boring_club");
    check(
        "L307",
        &club
            .related(Club::sponsored_member)
            .first(&tx)
            .await
            .expect("member"),
    );
    async fn saves(club: &Club, tx: &Transaction<'_>) -> bool {
        let plain = Club::find(club.id, tx).await.expect("club");
        let loaded = Club::query()
            .filter(Club::id.eq(club.id))
            .with(Club::sponsored_member)
            .first(tx)
            .await
            .expect("club with member")
            .expect("a club");
        let first = plain.change().update(tx).await;
        let second = loaded.into_model().change().update(tx).await;
        match (first, second) {
            (Ok(_), Ok(_)) => true,
            (Err(error), _) | (_, Err(error)) => panic!("save failed: {error}"),
        }
    }
    check("L309", &saves(&club, &tx).await);
    // `@club.sponsor.destroy`
    club.related(Club::sponsor)
        .first(&tx)
        .await
        .expect("sponsor")
        .expect("a sponsor")
        .delete(&tx)
        .await
        .expect("destroyed");
    check("L316", &saves(&club, &tx).await);
}

#[tokio::test]
async fn associations__join_model__test_set_polymorphic_has_one_on_new_record() {
    // associations/join_model_test.rb:145: `post.tagging = tagging` on a new post (a polymorphic has_one assigned in memory), then `tagging.taggable` read from the assigned object.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_should_not_be_autosaved(
) {
    // associations/nested_through_associations_test.rb:602: `c.post_taggings.to_a` on a new `Categorization` reads a through from the in-memory `author` target of an unsaved record.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn reflection__test_reflect_on_all_autosave_associations() {
    // reflection_test.rb:265: `Pirate.reflect_on_all_autosave_associations` compared with a filter of `reflect_on_all_associations`: the relation list is not enumerable at runtime here.
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn reflection__test_default_association_validation() {
    // reflection_test.rb:495: `ActiveRecord::Reflection.create(kind, name, nil, {options}, Firm)` builds a reflection from a runtime option hash and asks `validate?`; relations are types whose `AUTOSAVE` / `VALIDATE` are consts, so there is no runtime reflection to build (`Graph` applies the same rule: `validates::<R>()`).
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn reflection__test_always_validate_association_if_explicit() {
    // reflection_test.rb:502: `ActiveRecord::Reflection.create(kind, name, nil, {options}, Firm)` builds a reflection from a runtime option hash and asks `validate?`; relations are types whose `AUTOSAVE` / `VALIDATE` are consts, so there is no runtime reflection to build (`Graph` applies the same rule: `validates::<R>()`).
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn reflection__test_validate_association_if_autosave() {
    // reflection_test.rb:508: `ActiveRecord::Reflection.create(kind, name, nil, {options}, Firm)` builds a reflection from a runtime option hash and asks `validate?`; relations are types whose `AUTOSAVE` / `VALIDATE` are consts, so there is no runtime reflection to build (`Graph` applies the same rule: `validates::<R>()`).
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn reflection__test_never_validate_association_if_explicit() {
    // reflection_test.rb:514: `ActiveRecord::Reflection.create(kind, name, nil, {options}, Firm)` builds a reflection from a runtime option hash and asks `validate?`; relations are types whose `AUTOSAVE` / `VALIDATE` are consts, so there is no runtime reflection to build (`Graph` applies the same rule: `validates::<R>()`).
    if gap("reflection-runtime-options") {
        return;
    }
    unreachable!("known gap: reflection-runtime-options");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assigning_an_association_doesn_t_result_in_duplicate_objects(
) {
    // `post.comments = [post.comments.build(body:)]; post.save!`: the built comment is attached to
    // one graph and saved once.
    let cx = Cx::new(&["posts", "comments", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let post = f1::Post::new()
        .title("title")
        .body("body")
        .create(&tx)
        .await
        .expect("post");
    Graph::of(&post)
        .has_many(f1::Post::comments, f1::Comment::new().body("body"))
        .save(&tx)
        .await
        .expect("saved");
    check(
        "L1686",
        &post
            .related(f1::Post::comments)
            .count(&tx)
            .await
            .expect("count"),
    );
    check(
        "L1687",
        &f1::Comment::query()
            .filter(f1::Comment::post_id.eq(post.id))
            .count(&tx)
            .await
            .expect("count"),
    );
    let last = f1::Comment::query()
        .order_by(f1::Comment::id)
        .last(&tx)
        .await
        .expect("last")
        .expect("a comment");
    check("L1688", &last.post_id);
}
