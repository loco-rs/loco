//! Rows of unit AU (D209) triaged to a known gap (associations); see GAPS-PP.
#![allow(non_snake_case)]
use crate::common::relation;
use loco_orm::raw;
use loco_orm_conformance::ar::assoc::f1;
use loco_orm_conformance::ar::assoc::h1::select_all;
use loco_orm_conformance::ar::assoc::t1::Club;
use loco_orm_conformance::ar::au::{
    take_cb_log, AuAccount, AuAuthor, AuLoadedFirm, AuRichPerson, AuTreasure, CbAuthor, CbParrot,
    CbPirate, CbPost, CbTreasure,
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
        let plain = AuAccount::find(1).on(tx).await.expect("account");
        let loaded = AuAccount::query()
            .filter(AuAccount::id.eq(plain.id))
            .includes(AuAccount::firm)
            .first()
            .on(tx)
            .await
            .expect("account with firm")
            .expect("an account");
        let first = plain.change().update().on(tx).await;
        let second = loaded.into_model().change().update().on(tx).await;
        match (first, second) {
            (Ok(_), Ok(_)) => true,
            (Err(error), _) | (_, Err(error)) => panic!("save failed: {error}"),
        }
    }
    check("L1201", &saves(&tx).await);
    // `@account.firm.delete`: the account's firm is gone; saving still works.
    AuLoadedFirm::find(1)
        .on(&tx)
        .await
        .expect("firm")
        .destroy()
        .on(&tx)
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
    let david = CbAuthor::find(1).on(&tx).await.expect("david");
    let authorless = CbPost::find(3).on(&tx).await.expect("authorless");
    let held = |rows: &[CbPost]| rows.iter().any(|p| p.id == authorless.id);
    let members = || david.related(CbAuthor::unchangeable_posts);
    let (rows, sql) = capture(members().all().on(&tx)).await;
    check_relation_sql("L198", &sql);
    loco_orm_conformance::oracle::check_held(
        "L198#0",
        &["refute_includes"],
        !held(&rows.expect("posts")),
    );
    // `before_add` raises: the add is refused and nothing is logged or written.
    let refused = david
        .assoc(CbAuthor::unchangeable_posts)
        .push(&authorless)
        .on(&tx)
        .await;
    match refused {
        Err(Error::Aborted { .. }) => {}
        other => panic!("expected the add to be refused, got {other:?}"),
    }
    check("L203", &take_cb_log());
    let (rows, sql) = capture(members().all().on(&tx)).await;
    check_relation_sql("L204", &sql);
    loco_orm_conformance::oracle::check_held(
        "L204#0",
        &["refute_includes"],
        !held(&rows.expect("posts")),
    );
    let david = CbAuthor::find(1).on(&tx).await.expect("david reloaded");
    let (rows, sql) = capture(david.related(CbAuthor::unchangeable_posts).all().on(&tx)).await;
    check_relation_sql("L206", &sql);
    loco_orm_conformance::oracle::check_held(
        "L206#0",
        &["refute_includes"],
        !held(&rows.expect("posts")),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_destroy_associations_destroys_multiple_associations(
) {
    // `george.destroy_associations`, the part of `destroy` that empties every habtm: the join rows go, the pirates
    // and treasures stay. Here `destroy` is the call that does it, and it takes the parrot along (D6257).
    let cx = Cx::new(&["parrots", "pirates", "parrots_pirates", "treasures"]).await;
    let tx = cx.tx().await;
    let george = CbParrot::find(380_982_691).on(&tx).await.expect("george");
    // `parrots.yml` gives george `treasures: diamond, sapphire`; the recorded fixture sets leave those join rows out.
    for name in ["diamond", "sapphire"] {
        let treasure = CbTreasure::query()
            .filter(CbTreasure::name.eq(name))
            .first()
            .on(&tx)
            .await
            .expect("treasure")
            .expect("a treasure of the fixtures");
        george
            .assoc(CbParrot::treasures)
            .push(&treasure)
            .on(&tx)
            .await
            .expect("join row");
    }
    let (pirates, sql) = capture(george.related(CbParrot::pirates).all().on(&tx)).await;
    check_relation_sql("L495", &sql);
    if pirates.expect("pirates").is_empty() {
        panic!("L495: george has no pirates before the clear");
    }
    let (treasures, sql) = capture(george.related(CbParrot::treasures).all().on(&tx)).await;
    check_relation_sql("L496", &sql);
    if treasures.expect("treasures").is_empty() {
        panic!("L496: george has no treasures before the clear");
    }
    let before = (
        CbPirate::query().count().on(&tx).await.expect("count"),
        CbTreasure::query().count().on(&tx).await.expect("count"),
    );
    george.clone().destroy().on(&tx).await.expect("destroyed");
    let after = (
        CbPirate::query().count().on(&tx).await.expect("count"),
        CbTreasure::query().count().on(&tx).await.expect("count"),
    );
    // `assert_no_difference` of `Pirate.count` around the one of `Treasure.count`.
    check("L498", &(after.0 - before.0));
    check("L498/1:assert_equal", &after.1);
    check("L498/4:assert_equal", &after.0);
    let id = george.id.into_inner();
    async fn join(tx: &Transaction<'_>, id: i64, table: &str, other: &str) -> Vec<(i64, i64)> {
        raw::query::<(i64, i64)>(&format!(
            "SELECT parrot_id, {other} FROM {table} WHERE parrot_id = {id}"
        ))
        .all()
        .on(tx)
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
        &relation(
            "Pirate",
            &george.related(CbParrot::pirates).all().on(&tx).await,
        ),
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
            &george.related(CbParrot::treasures).all().on(&tx).await,
        ),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_with_validate_false_does_not_run_associated_validation_callbacks_on_create(
) {
    // has_and_belongs_to_many_associations_test.rb:865: `treasure.rich_people << rich_person` on a new treasure, then `valid?`. The graph holds the treasure and the person as drafts: `validate` passes although the person has no `first_name` (`validate = false` on the relation), the relation holds one, and the draft's name stays unset.
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let graph =
        Graph::create(AuTreasure::new()).habtm(AuTreasure::rich_people, AuRichPerson::new());
    graph.validate().expect("valid");
    let targets = graph.targets(AuTreasure::rich_people);
    check("L872", &targets.len());
    check("L873", &targets[0].get(AuRichPerson::first_name));
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_with_validate_false_does_not_run_associated_validation_callbacks_on_update(
) {
    // has_and_belongs_to_many_associations_test.rb:876: the same with a stored person: `valid?` does not touch it, so its `first_name` is what it was.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let person = AuRichPerson::new().create().on(&tx).await.expect("saved");
    check("L879", &person.first_name);
    let graph = Graph::create(AuTreasure::new()).habtm(AuTreasure::rich_people, Graph::of(&person));
    graph.validate().expect("valid");
    check("L885", &graph.targets(AuTreasure::rich_people).len());
    let person = AuRichPerson::find(person.id)
        .on(&tx)
        .await
        .expect("read again");
    check("L886", &person.first_name);
}

#[tokio::test]
async fn associations__has_one_associations__test_save_of_record_with_loaded_has_one() {
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let firm = AuLoadedFirm::find(1).on(&tx).await.expect("firm");
    // The record carries the `aaaa..` column (64 characters in SQLite, cut to 63 by Postgres); the
    // model maps neither, so the recorded NULL is added under the dialect's own name.
    let account = firm
        .related(AuLoadedFirm::account)
        .first()
        .on(&tx)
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
        let plain = AuLoadedFirm::find(1).on(tx).await.expect("firm");
        let loaded = AuLoadedFirm::query()
            .filter(AuLoadedFirm::id.eq(plain.id))
            .includes(AuLoadedFirm::account)
            .first()
            .on(tx)
            .await
            .expect("firm with account")
            .expect("a firm");
        let first = plain.change().update().on(tx).await;
        // The loaded account is saved with its firm.
        let account = loaded.account().cloned();
        let firm = loaded.into_model();
        let second = match &account {
            Some(account) => {
                let graph = Graph::of(&firm).has_one(AuLoadedFirm::account, Graph::of(account));
                graph.save().on(tx).await
            }
            None => firm.change().update().on(tx).await,
        };
        match (first, second) {
            (Ok(_), Ok(_)) => true,
            (Err(error), _) | (_, Err(error)) => panic!("save failed: {error}"),
        }
    }
    check("L556", &saves(&tx).await);
    // `@firm.account.destroy`
    let account = firm
        .related(AuLoadedFirm::account)
        .first()
        .on(&tx)
        .await
        .expect("account")
        .expect("an account");
    account.destroy().on(&tx).await.expect("destroyed");
    check("L563", &saves(&tx).await);
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_autosave_with_primary_key_manually_set() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let post = f1::Post::new()
        .set(f1::Post::id, Id::new(1234))
        .set(f1::Post::title, "Some title")
        .set(f1::Post::body, "Some content")
        .create()
        .on(&tx)
        .await
        .expect("post");
    // `author = Author.new(id: 33); author.post = post; author.save`
    let author = Graph::create(
        AuAuthor::new()
            .set(AuAuthor::id, Id::new(33))
            .set(AuAuthor::name, "Hank Moody"),
    )
    .has_one(AuAuthor::post, Graph::of(&post))
    .save()
    .on(&tx)
    .await
    .expect("saved");
    let found = author
        .related(AuAuthor::post)
        .first()
        .on(&tx)
        .await
        .expect("post");
    check("L768", &found);
    check("L769", &found);
}

/// A record that was read with its associations is saved without them: what goes along is attached to a `Graph`, and a
/// `has_one .. through` has nothing of its own to write (D6257).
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
    let club = Club::find(1_068_705_287)
        .on(&tx)
        .await
        .expect("boring_club");
    check(
        "L307",
        &club
            .related(Club::sponsored_member)
            .first()
            .on(&tx)
            .await
            .expect("member"),
    );
    async fn saves(club: &Club, tx: &Transaction<'_>) -> bool {
        let plain = Club::find(club.id).on(tx).await.expect("club");
        let loaded = Club::query()
            .filter(Club::id.eq(club.id))
            .includes(Club::sponsored_member)
            .first()
            .on(tx)
            .await
            .expect("club with member")
            .expect("a club");
        let first = plain.change().update().on(tx).await;
        let second = loaded.into_model().change().update().on(tx).await;
        match (first, second) {
            (Ok(_), Ok(_)) => true,
            (Err(error), _) | (_, Err(error)) => panic!("save failed: {error}"),
        }
    }
    check("L309", &saves(&club, &tx).await);
    // `@club.sponsor.destroy`
    club.related(Club::sponsor)
        .first()
        .on(&tx)
        .await
        .expect("sponsor")
        .expect("a sponsor")
        .destroy()
        .on(&tx)
        .await
        .expect("destroyed");
    check("L316", &saves(&club, &tx).await);
}

#[tokio::test]
async fn associations__join_model__test_set_polymorphic_has_one_on_new_record() {
    // associations/join_model_test.rb:145: a stored tagging is assigned to a new post
    // (`post.tagging = tagging; post.save!`); the post save writes the pair, and `taggable` reads
    // the post back. Every value Rails asserts is the stored row after the save.
    use loco_orm_conformance::ar::assoc::ah::{AhOnePost, AhOneTaggableRecord, AhOneTagging};
    use loco_orm_conformance::ar::assoc::j1::{Post, Tagging};
    let cx = Cx::new(&["tags", "taggings", "posts"]).await;
    let tx = cx.tx().await;
    let tagging = AhOneTagging::new()
        .set(AhOneTagging::tag_id, Some(2))
        .create()
        .on(&tx)
        .await
        .unwrap();
    Graph::create(
        AhOnePost::new()
            .set(AhOnePost::title, "foo")
            .set(AhOnePost::body, "bar"),
    )
    .has_one(AhOnePost::tagging, Graph::of(&tagging))
    .save()
    .on(&tx)
    .await
    .unwrap();
    let stored = Tagging::find(tagging.id.into_inner())
        .on(&tx)
        .await
        .unwrap();
    check("L151", &stored.taggable_type);
    check("L152", &stored.taggable_id);
    let stored = AhOneTagging::query()
        .includes(AhOneTagging::taggable)
        .find(tagging.id)
        .on(&tx)
        .await
        .unwrap();
    // The loaded target, read again through the model that has every column.
    let AhOneTaggableRecord::AhOnePost(target) = stored.taggable().unwrap();
    let post = Post::find(target.id.into_inner()).on(&tx).await.unwrap();
    check("L153", &post);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_assigning_an_association_doesn_t_result_in_duplicate_objects(
) {
    // `post.comments = [post.comments.build(body:)]; post.save!`: the built comment is attached to
    // one graph and saved once.
    let cx = Cx::new(&["posts", "comments", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let post = f1::Post::new()
        .set(f1::Post::title, "title")
        .set(f1::Post::body, "body")
        .create()
        .on(&tx)
        .await
        .expect("post");
    Graph::of(&post)
        .has_many(
            f1::Post::comments,
            f1::Comment::new().set(f1::Comment::body, "body"),
        )
        .save()
        .on(&tx)
        .await
        .expect("saved");
    check(
        "L1686",
        &post
            .assoc(f1::Post::comments)
            .collection()
            .load()
            .on(&tx)
            .await
            .expect("comments")
            .len(),
    );
    check(
        "L1687",
        &f1::Comment::query()
            .filter(f1::Comment::post_id.eq(post.id))
            .count()
            .on(&tx)
            .await
            .expect("count"),
    );
    let last = f1::Comment::query()
        .order(f1::Comment::id)
        .last()
        .on(&tx)
        .await
        .expect("last")
        .expect("a comment");
    let of = last.related(f1::Comment::post).first().on(&tx).await;
    check("L1688", &of.expect("post").map(|post| post.id));
}
