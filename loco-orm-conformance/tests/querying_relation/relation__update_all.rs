//! `relation/update_all_test.rb`: the rows D61 had deferred (unit Q3, D162).
//!
//! `update_all` over joins, a limit or an offset is `WHERE key IN (SELECT key ..)`, one statement
//! (SPEC §6.3); Rails' own text for the join-only forms is `UPDATE .. FROM`, so these rows check
//! the counts and stored values and not the statement.

use loco_orm::raw;
use loco_orm_conformance::ar::assoc::t1::hmt::{Pet, Toy};
use loco_orm_conformance::ar::assoc::{Comment, Post};
use loco_orm_conformance::prelude::*;

const PETS: &[&str] = &["pets", "toys", "owners"];

#[tokio::test]
async fn relation__update_all__test_update_all_with_left_joins() {
    let cx = Cx::new(PETS).await;
    let tx = cx.tx().await;
    let pets = || {
        Pet::query()
            .left_joins(Pet::toys)
            .filter(Toy::name.eq("Bone"))
    };
    check("L186", &pets().exists().on(&tx).await);
    check("L187#0", &pets().count().on(&tx).await);
    let updated = pets()
        .change()
        .set(Pet::name, "Bob")
        .update_all()
        .on(&tx)
        .await;
    check("L187#0", &updated.map(|n| i64::try_from(n).unwrap()));
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_includes() {
    let cx = Cx::new(PETS).await;
    let tx = cx.tx().await;
    // The condition names the included table, so the include is read through a join (D6100: as text).
    let pets = || {
        Pet::query()
            .includes(Pet::toys)
            .references(Pet::toys)
            .filter(raw::condition("toys.name = ?").bind("Bone".to_owned()))
    };
    check("L246", &pets().exists().on(&tx).await);
    check("L247#0", &pets().count().on(&tx).await);
    let updated = pets()
        .change()
        .set(Pet::name, "Bob")
        .update_all()
        .on(&tx)
        .await;
    check("L247#0", &updated.map(|n| i64::try_from(n).unwrap()));
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_joins_and_limit() {
    let cx = Cx::new(PETS).await;
    let tx = cx.tx().await;
    let pets = || {
        Pet::query()
            .joins(Pet::toys)
            .filter(Toy::name.eq("Bone"))
            .limit(2)
    };
    check("L89", &pets().exists().on(&tx).await);
    check("L91#0", &pets().count().on(&tx).await);
    let (updated, sql) = capture(pets().change().set(Pet::name, "Bob").update_all().on(&tx)).await;
    check("L91#0", &updated.map(|n| i64::try_from(n).unwrap()));
    // `assert_match /SELECT "pets"."pet_id"/, sqls.last`: the key subselect.
    check_match(
        "L97",
        sql.statements.last().unwrap(),
        r#"SELECT "pets"\."pet_id""#,
    );
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_joins_and_limit_and_order() {
    let cx = Cx::new(&["comments", "posts"]).await;
    let tx = cx.tx().await;
    let comments = || {
        Comment::query()
            .joins(Comment::post)
            .filter(Post::id.eq(Id::new(1)))
            .order(Comment::id.asc())
            .limit(1)
    };
    check("L252", &comments().count().on(&tx).await);
    let updated = comments()
        .change()
        .set(Comment::post_id, Id::new(2))
        .update_all()
        .on(&tx)
        .await;
    check("L253", &updated);
    // `comments(:greetings).post` and `comments(:more_greetings).post` after the update .
    let first = Comment::find(Id::new(1)).on(&tx).await.unwrap();
    check("L254", &first.related(Comment::post).first().on(&tx).await);
    let second = Comment::find(Id::new(2)).on(&tx).await.unwrap();
    check("L255", &second.related(Comment::post).first().on(&tx).await);
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_joins_and_offset_and_order() {
    let cx = Cx::new(&["comments", "posts"]).await;
    let tx = cx.tx().await;
    let comments = || {
        Comment::query()
            .joins(Comment::post)
            .filter(Post::id.eq(Id::new(1)))
            .order(Comment::id.asc())
            .offset(1)
    };
    check("L260", &comments().count().on(&tx).await);
    let updated = comments()
        .change()
        .set(Comment::post_id, Id::new(2))
        .update_all()
        .on(&tx)
        .await;
    check("L261", &updated);
    // `comments(:more_greetings).post` and `comments(:greetings).post` after the update.
    let more = Comment::find(Id::new(2)).on(&tx).await.unwrap();
    check("L262", &more.related(Comment::post).first().on(&tx).await);
    let greetings = Comment::find(Id::new(1)).on(&tx).await.unwrap();
    check(
        "L263",
        &greetings.related(Comment::post).first().on(&tx).await,
    );
}

#[tokio::test]
async fn relation__update_all__test_update_counters_with_joins() {
    let cx = Cx::new(PETS).await;
    let tx = cx.tx().await;
    let parrot = Pet::find(Id::new(1)).on(&tx).await.unwrap();
    check("L267", &parrot.integer_);
    Pet::query()
        .joins(Pet::toys)
        .filter(Toy::name.eq("Bone"))
        .change()
        .add(Pet::integer_, 1)
        .unwrap()
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let after = parrot.reload().on(&tx).await.unwrap();
    check("L271", &after.integer_);
}

/// `Pet.joins("FULL OUTER JOIN toys ON toys.pet_id = pets.pet_id").where(toys: { name: ["Bone", nil] })`: the join is text, so the
/// condition and the `SET` read the joined table by name (`COALESCE(toys.name, 'Toyless')`).
#[tokio::test]
async fn relation__update_all__test_update_all_with_string_joins_can_reference_joined_table() {
    let cx = Cx::new(PETS).await;
    let tx = cx.tx().await;
    let pets = || {
        Pet::query()
            .joins_sql("FULL OUTER JOIN toys ON toys.pet_id = pets.pet_id")
            .filter(loco_orm::raw::condition(
                "(toys.name = 'Bone' OR toys.name IS NULL)",
            ))
    };
    check("L203", &pets().exists().on(&tx).await.unwrap());
    // `assert_equal pets.count, pets.update_all(..)`: the count of the relation, then the rows updated.
    check("L204#0", &pets().count().on(&tx).await.unwrap());
    let updated = pets()
        .change()
        .set(
            Pet::name,
            loco_orm::sql::raw_expr::<String>("COALESCE(toys.name, 'Toyless')"),
        )
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    check("L204#0", &i64::try_from(updated).unwrap());
    let toyless = Pet::query()
        .filter(Pet::toys.missing())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L205", &toyless.name);
    let first = Pet::query()
        .joins(Pet::toys)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L206", &first.name);
}
