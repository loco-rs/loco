//! `inverse_associations_test.rb` rows reopened in the sprint (XL, D3117): "the same object" is the inverse slot of a loaded child
//! holding its owner, read with no statement of its own.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::i1::{Human, Interest};
use loco_orm_conformance::oracle::{check_err, check_held, unchecked};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["humans", "faces", "interests"];

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_first_and_last_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::query().first().on(&tx).await.unwrap().unwrap();
    // One object in Rails; here the row holds a copy of its owner, equal in every field.
    let interests = || human.related(Human::interests);
    let first = interests().first().on(&tx).await.unwrap().unwrap();
    check_held("L562", &["assert"], first.human() == Some(&human));
    let last = interests().last().on(&tx).await.unwrap().unwrap();
    check_held("L563", &["assert"], last.human() == Some(&human));
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_first_n_and_last_n_children(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::query().first().on(&tx).await.unwrap().unwrap();
    let interests = || human.related(Human::interests);
    let first = interests().first_n(2).on(&tx).await.unwrap();
    check_held("L570", &["assert"], first[0].human() == Some(&human));
    check_held("L571", &["assert"], first[1].human() == Some(&human));
    let last = interests().last_n(2).on(&tx).await.unwrap();
    check_held("L574", &["assert"], last[0].human() == Some(&human));
    check_held("L575", &["assert"], last[1].human() == Some(&human));
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_find_child_instance_using_child_instance_id(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create().on(&tx).await.unwrap();
    let interest = Interest::new().create().on(&tx).await.unwrap();
    human
        .assoc(Human::interests)
        .replace(std::slice::from_ref(&interest))
        .on(&tx)
        .await
        .unwrap();
    // `interest` has its key set by the write; the rows read back hold it.
    let mut interest = interest;
    interest.human_id = Some(human.id);
    let interests = || human.related(Human::interests);
    let first = interests().first().on(&tx).await.unwrap().unwrap();
    let found = interests().find(interest.id).on(&tx).await.unwrap();
    check_held("L583", &["assert"], *first == interest);
    check_held("L584", &["assert"], *found == interest);
    check_held("L585", &["assert"], first.human() == Some(&human));
    check_held("L586", &["assert"], found.human() == Some(&human));
}

#[tokio::test]
async fn associations__inverse_associations__test_with_has_many_inversing_should_have_single_record_when_setting_record_through_attribute_in_build_method(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create().on(&tx).await.unwrap();
    let mut interests = human.assoc(Human::interests).collection();
    interests.build(Interest::new().set(Interest::human_id, Some(human.id)));
    check("L806", &interests.size().on(&tx).await.unwrap());
    interests.save_built().on(&tx).await.unwrap();
    check("L808", &interests.size().on(&tx).await.unwrap());
}

/// `reflection(..)` with `SpecialPost` read as `Post`: Rails' `SpecialPost` inherits `Post`'s `author` reflection, here it is declared again.
#[allow(
    clippy::large_types_passed_by_value,
    reason = "call sites of the port pass the value by value; test code"
)]
fn sti_reflection(info: Option<loco_orm::RelationInfo>) -> serde_json::Value {
    let mut v = loco_orm_conformance::ar::assoc::i1::reflection(info);
    if v["active_record"] == "SpecialPost" {
        v["active_record"] = serde_json::Value::String("Post".into());
    }
    v
}

#[tokio::test]
async fn associations__inverse_associations__test_has_many_and_belongs_to_should_find_inverse_automatically_for_sti(
) {
    use loco_orm::{has_inverse, inverse_of};
    use loco_orm_conformance::ar::assoc::i1::Author;
    let _cx = Cx::new(&[]).await;
    check_held(
        "L86",
        &["assert_respond_to"],
        inverse_of(Author::posts).is_some(),
    );
    check("L87", &has_inverse(Author::posts));
    check("L88", &sti_reflection(inverse_of(Author::posts)));
    check_held(
        "L90",
        &["assert_respond_to"],
        inverse_of(Author::special_posts).is_some(),
    );
    check("L91", &has_inverse(Author::special_posts));
    check("L92", &sti_reflection(inverse_of(Author::special_posts)));
}

#[tokio::test]
async fn associations__inverse_associations__test_polymorphic_associations_dont_attempt_to_find_inverse_of(
) {
    use loco_orm::{inverse_of, klass_of};
    use loco_orm_conformance::ar::assoc::i1::{reflection, Face, Sponsor};
    let _cx = Cx::new(&[]).await;
    check_err("L305", &klass_of(Sponsor::sponsor));
    check("L306", &reflection(inverse_of(Sponsor::sponsor)));
    check_err("L309", &klass_of(Face::super_human));
    check("L310", &reflection(inverse_of(Face::super_human)));
}

/// What each `any?` of the callback rows reads: rows came back, the callback ran once for each, and every
/// time it saw the row's own owner.
const fn saw_owner(rows: usize, (calls, all_own): (usize, bool)) -> bool {
    rows > 0 && calls == rows && all_own
}

/// The three reads of L682-L684 (and L692-L694): a lazy read, `includes`, and `joins` with `includes`; each
/// is checked as `key` with the callback counts `take` drains.
async fn callback_reads(keys: [&str; 3], take: fn() -> (usize, bool)) {
    use loco_orm_conformance::ar::assoc::i1::CbHuman;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _ = take();
    let first = CbHuman::query()
        .order(CbHuman::id.asc())
        .limit(1)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .remove(0);
    let _ = take();
    let rows = first
        .related(CbHuman::interests)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        keys[0],
        &["assert_predicate"],
        saw_owner(rows.len(), take()),
    );
    let human = CbHuman::query()
        .includes(CbHuman::interests)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let rows = human.interests().len();
    check_held(keys[1], &["assert_predicate"], saw_owner(rows, take()));
    let human = CbHuman::query()
        .joins(CbHuman::interests)
        .includes(CbHuman::interests)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let rows = human.interests().len();
    check_held(keys[2], &["assert_predicate"], saw_owner(rows, take()));
}

#[tokio::test]
async fn associations__inverse_associations__test_inverse_instance_should_be_set_before_find_callbacks_are_run(
) {
    callback_reads(
        ["L682", "L683", "L684"],
        loco_orm_conformance::ar::assoc::i1::take_found,
    )
    .await;
}

#[tokio::test]
async fn associations__inverse_associations__test_inverse_instance_should_be_set_before_initialize_callbacks_are_run(
) {
    callback_reads(
        ["L692", "L693", "L694"],
        loco_orm_conformance::ar::assoc::i1::take_initialized,
    )
    .await;
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_every_child_on_find_for_sti(
) {
    use loco_orm_conformance::ar::assoc::i1::Author;
    let cx = Cx::new(&["authors", "posts"]).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .order(Author::id.asc())
        .includes(Author::posts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let author = &authors[0];
    let first = author
        .posts()
        .first()
        .and_then(|p| p.author().map(|a| a.name.clone()));
    check("L445", &first.unwrap_or_default());
    // Rails goes on to rename the author through one name and to read it through the other.
    let changed = |line: u32, n: usize| {
        unchecked(
            &format!("L{line}#{n}"),
            &["assert_equal"],
            "a loaded row is a value: a change of one copy of the owner is not a change of another",
        );
    };
    for n in 0..5 {
        if n > 0 {
            changed(445, n);
        }
        changed(447, n);
        changed(449, n);
    }
    for line in [454, 456, 458] {
        changed(line, 0);
    }
}
