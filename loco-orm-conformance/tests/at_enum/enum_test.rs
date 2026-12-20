//! `enum_test.rb`: `enum` declarations of `Book` (`#[db_enum]` columns of `EBook`).
use super::models::*;
use loco_orm::types::{DbFloatEnum, DbIntEnum};
use loco_orm_conformance::fixtures::books;
use loco_orm_conformance::int_enums::LastRead;
use loco_orm_conformance::prelude::*;

/// `fixtures :books, :authors, :author_addresses` (`enum_test.rb:9`).
const FIXTURES: &[&str] = &["books", "authors", "author_addresses"];

/// `@book = books(:awdr)` (`enum_test.rb:12`).
async fn awdr(tx: &impl Executor) -> EBook {
    EBook::find(i32::try_from(books::AWDR).unwrap())
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn enum__test_query_state_by_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L54", &(book.status == Some(BStatus::Published)));
    check("L55", &(book.status != Some(BStatus::Written)));
    check("L56", &(book.status != Some(BStatus::Proposed)));
    check("L58", &(book.last_read == Some(LastRead::Read)));
    check("L59", &(book.language == Some(Language::English)));
    check(
        "L60",
        &(book.author_visibility == Some(Visibility::Visible)),
    );
    check(
        "L61",
        &(book.illustrator_visibility == Some(Visibility::Visible)),
    );
    check("L62", &(book.font_size == Some(FontSize::Medium)));
    check("L63", &(book.difficulty == Some(Difficulty::Medium)));
}

#[tokio::test]
async fn enum__test_query_state_with_strings() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L67", &book.status);
    check("L68", &book.last_read.map(LastRead::name));
    check("L69", &book.language);
    check("L70", &book.author_visibility);
    check("L71", &book.illustrator_visibility);
    check("L72", &book.difficulty);
    check("L73", &book.cover);
}

#[tokio::test]
async fn enum__test_find_via_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = EAuthor::find(loco_orm_conformance::fixtures::authors::DAVID)
        .on(&tx)
        .await
        .unwrap();
    // `Book.published`, `.read`, `.in_english`, ..: `where(col: value)`.
    check(
        "L77",
        &EBook::filter(EBook::status.eq(BStatus::Published))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L78",
        &EBook::filter(EBook::last_read.eq(LastRead::Read))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L79",
        &EBook::filter(EBook::language.eq(Language::English))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L80",
        &EBook::filter(EBook::author_visibility.eq(Visibility::Visible))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L81",
        &EBook::filter(EBook::illustrator_visibility.eq(Visibility::Visible))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L82",
        &EBook::filter(EBook::difficulty.eq(Difficulty::Medium))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    // `Book.forgotten` is `forgotten: nil`, the NULL label.
    check(
        "L83",
        &EBook::filter(EBook::last_read.is_null())
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L84",
        &david
            .related(EAuthor::unpublished_books)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn enum__test_find_via_negative_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    // `Book.not_published` / `Book.not_proposed`: `where.not(status: ..)`.
    let not_published = EBook::filter(EBook::status.ne(BStatus::Published))
        .order(EBook::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L88", &!not_published.iter().any(|b| b.id == book.id));
    let not_proposed = EBook::filter(EBook::status.ne(BStatus::Proposed))
        .order(EBook::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L89", &not_proposed.iter().any(|b| b.id == book.id));
}

#[tokio::test]
async fn enum__test_find_via_where_with_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Book.statuses[:published]`: the stored integer is the variant's `as_int`; the typed
    // column takes the value itself.
    let published = BStatus::from_int(BStatus::Published.as_int()).unwrap();
    let written = BStatus::from_int(BStatus::Written.as_int()).unwrap();
    check(
        "L95",
        &EBook::filter(EBook::status.eq(published))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L96",
        &EBook::filter(EBook::status.eq(written))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L97",
        &EBook::filter(EBook::status.in_list([published, published]))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L98",
        &EBook::filter(EBook::status.in_list([written, written]))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L99",
        &EBook::filter(EBook::status.ne(published))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L100",
        &EBook::filter(EBook::status.ne(written))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn enum__test_find_via_where_with_symbols() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where(status: :prohibited)` (L123) names no variant: it does not compile (D254).
    check(
        "L116",
        &EBook::filter(EBook::status.eq(BStatus::Published))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L117",
        &EBook::filter(EBook::status.eq(BStatus::Written))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L118",
        &EBook::filter(EBook::status.in_list([BStatus::Published, BStatus::Published]))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L119",
        &EBook::filter(EBook::status.in_list([BStatus::Written, BStatus::Written]))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L120",
        &EBook::filter(EBook::status.ne(BStatus::Published))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L121",
        &EBook::filter(EBook::status.ne(BStatus::Written))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L122",
        &EBook::filter(EBook::last_read.is_null())
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L124",
        &EBook::filter(EBook::cover.eq(Cover::Soft))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L125",
        &EBook::filter(EBook::cover.ne(Cover::Hard))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn enum__test_find_via_where_with_strings() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A name cast to its value; `"prohibited"` (L136) has no value to cast to.
    let published = BStatus::from_name("published").unwrap();
    let written = BStatus::from_name("written").unwrap();
    check(
        "L129",
        &EBook::filter(EBook::status.eq(published))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L130",
        &EBook::filter(EBook::status.eq(written))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L131",
        &EBook::filter(EBook::status.in_list([published, published]))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L132",
        &EBook::filter(EBook::status.in_list([written, written]))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L133",
        &EBook::filter(EBook::status.ne(published))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L134",
        &EBook::filter(EBook::status.ne(written))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    // `where(last_read: "forgotten")`: the label of NULL.
    check(
        "L135",
        &EBook::filter(EBook::last_read.is_null())
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn enum__test_build_from_scope() {
    let _cx = Cx::new(FIXTURES).await;
    let written = EBook::filter(EBook::status.eq(BStatus::Written)).build(EBook::new());
    check(
        "L157",
        &(written.get(EBook::status) == Some(BStatus::Written)),
    );
    check(
        "L158",
        &(written.get(EBook::status) != Some(BStatus::Proposed)),
    );
    let hard = PBook::filter(PBook::cover.eq(PCover::Hard)).build(PBook::new());
    check("L159", &(hard.get(PBook::cover) == Some(PCover::Hard)));
    check("L160", &(hard.get(PBook::cover) != Some(PCover::Soft)));
}

#[tokio::test]
async fn enum__test_build_from_where() {
    let _cx = Cx::new(FIXTURES).await;
    // `where(status: Book.statuses[:written])`, `where(status: :written)`, `where(status: "written")`.
    let by_value =
        EBook::filter(EBook::status.eq(BStatus::from_int(1).unwrap())).build(EBook::new());
    check(
        "L164",
        &(by_value.get(EBook::status) == Some(BStatus::Written)),
    );
    check(
        "L165",
        &(by_value.get(EBook::status) != Some(BStatus::Proposed)),
    );
    let by_symbol = EBook::filter(EBook::status.eq(BStatus::Written)).build(EBook::new());
    check(
        "L166",
        &(by_symbol.get(EBook::status) == Some(BStatus::Written)),
    );
    check(
        "L167",
        &(by_symbol.get(EBook::status) != Some(BStatus::Proposed)),
    );
    let by_string =
        EBook::filter(EBook::status.eq(BStatus::from_name("written").unwrap())).build(EBook::new());
    check(
        "L168",
        &(by_string.get(EBook::status) == Some(BStatus::Written)),
    );
    check(
        "L169",
        &(by_string.get(EBook::status) != Some(BStatus::Proposed)),
    );
}

#[tokio::test]
async fn enum__test_update_by_declaration() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@book.written!` and the other bang setters: one `update` each.
    let book = awdr(&tx).await;
    let book = book
        .change()
        .set(EBook::status, BStatus::Written)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L174", &(book.status == Some(BStatus::Written)));
    let book = book
        .change()
        .set(EBook::language, Language::English)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L176", &(book.language == Some(Language::English)));
    let book = book
        .change()
        .set(EBook::author_visibility, Visibility::Visible)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L178",
        &(book.author_visibility == Some(Visibility::Visible)),
    );
    let book = book
        .change()
        .set(EBook::cover, Cover::Hard)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L180", &(book.cover == Some(Cover::Hard)));
}

#[tokio::test]
async fn enum__test_update_by_setter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let book = book
        .change()
        .set(EBook::status, BStatus::Written)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L185", &(book.status == Some(BStatus::Written)));
    let book = book
        .change()
        .set(EBook::cover, Cover::Hard)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L187", &(book.cover == Some(Cover::Hard)));
}

#[tokio::test]
async fn enum__test_direct_assignment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@book.status = :written`: the changeset holds the assigned value.
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::status, BStatus::Written);
    check(
        "L197",
        &(change.attribute(EBook::status) == Some(BStatus::Written)),
    );
    let change = change.set(EBook::cover, Cover::Hard);
    check(
        "L199",
        &(change.attribute(EBook::cover) == Some(Cover::Hard)),
    );
}

#[tokio::test]
async fn enum__test_assign_string_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::status, BStatus::from_name("written").unwrap());
    check(
        "L204",
        &(change.attribute(EBook::status) == Some(BStatus::Written)),
    );
    let change = change.set(EBook::cover, Cover::from_name("hard").unwrap());
    check(
        "L206",
        &(change.attribute(EBook::cover) == Some(Cover::Hard)),
    );
}

#[tokio::test]
async fn enum__test_enum_changed_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let change = book
        .change()
        .set(EBook::status, BStatus::Proposed)
        .set(EBook::language, Language::Spanish);
    check("L214", &change.attribute_was(EBook::status));
    check("L215", &change.attribute_was(EBook::language));
}

#[tokio::test]
async fn enum__test_enum_value_after_write_symbol() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::status, BStatus::Proposed);
    check("L220", &change.attribute(EBook::status));
}

#[tokio::test]
async fn enum__test_enum_value_after_write_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::status, BStatus::from_name("proposed").unwrap());
    check("L225", &change.attribute(EBook::status));
}

#[tokio::test]
async fn enum__test_enum_changes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::status, BStatus::Proposed)
        .set(EBook::language, Language::Spanish);
    check("L233", &change.attribute_change(EBook::status));
    check("L234", &change.attribute_change(EBook::language));
}

#[tokio::test]
async fn enum__test_enum_attribute_was() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::status, BStatus::Published)
        .set(EBook::language, Language::Spanish);
    check("L242", &change.attribute_was(EBook::status));
    check("L243", &change.attribute_was(EBook::language));
}

#[tokio::test]
async fn enum__test_enum_attribute_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::status, BStatus::Proposed)
        .set(EBook::language, Language::French);
    check("L249", &change.will_save_change_to(EBook::status));
    check("L250", &change.will_save_change_to(EBook::language));
}

#[tokio::test]
async fn enum__test_enum_attribute_changed_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::status, BStatus::Proposed)
        .set(EBook::language, Language::French);
    // `attribute_changed?(:status, to: "proposed")`
    let status_to = change.attribute_change(EBook::status).map(|(_, now)| now);
    check("L256", &(status_to == Some(Some(BStatus::Proposed))));
    let language_to = change.attribute_change(EBook::language).map(|(_, now)| now);
    check("L257", &(language_to == Some(Some(Language::French))));
}

#[tokio::test]
async fn enum__test_enum_attribute_changed_from() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let (old_status, old_language) = (book.status, book.language);
    let change = book
        .change()
        .set(EBook::status, BStatus::Proposed)
        .set(EBook::language, Language::French);
    // `attribute_changed?(:status, from: old_status)`
    let status_from = change.attribute_change(EBook::status).map(|(was, _)| was);
    check("L265", &(status_from == Some(old_status)));
    let language_from = change.attribute_change(EBook::language).map(|(was, _)| was);
    check("L266", &(language_from == Some(old_language)));
}

#[tokio::test]
async fn enum__test_enum_attribute_changed_from_old_status_to_new_status() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let (old_status, old_language) = (book.status, book.language);
    let change = book
        .change()
        .set(EBook::status, BStatus::Proposed)
        .set(EBook::language, Language::French);
    let status = change.attribute_change(EBook::status);
    check(
        "L274",
        &(status == Some((old_status, Some(BStatus::Proposed)))),
    );
    let language = change.attribute_change(EBook::language);
    check(
        "L275",
        &(language == Some((old_language, Some(Language::French)))),
    );
}

#[tokio::test]
async fn enum__test_enum_didn_t_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let old_status = book.status;
    let change = book.change().set(EBook::status, old_status);
    check("L281", &change.will_save_change_to(EBook::status));
}

#[tokio::test]
async fn enum__test_persist_changes_that_are_dirty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::status, BStatus::Proposed);
    check("L286", &change.will_save_change_to(EBook::status));
    let change = change.set(EBook::status, BStatus::Written);
    check("L288", &change.will_save_change_to(EBook::status));
}

#[tokio::test]
async fn enum__test_reverted_changes_that_are_not_dirty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let old_status = book.status;
    let change = book.change().set(EBook::status, BStatus::Proposed);
    check("L294", &change.will_save_change_to(EBook::status));
    let change = change.set(EBook::status, old_status);
    check("L296", &change.will_save_change_to(EBook::status));
}

#[tokio::test]
async fn enum__test_reverted_changes_are_not_dirty_going_from_nil_to_value_and_back() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Book.create!(nullable_status: nil)`
    let book = EBook::new()
        .set(EBook::nullable_status, None::<NullableStatus>)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let change = book
        .change()
        .set(EBook::nullable_status, NullableStatus::Married);
    check("L303", &change.will_save_change_to(EBook::nullable_status));
    let change = change.set(EBook::nullable_status, None::<NullableStatus>);
    check("L306", &change.will_save_change_to(EBook::nullable_status));
}

#[tokio::test]
async fn enum__test_null_values_from_database_should_be_casted_to_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    // `Book.where(id: @book.id).update_all("status = NULL")`
    EBook::filter(EBook::id.eq(book.id))
        .change()
        .set(EBook::status, None::<BStatus>)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let book = book.reload().on(&tx).await.unwrap();
    check("L356", &book.status);
}

#[tokio::test]
async fn enum__test_deserialize_nil_value_to_enum_which_defines_nil_value_to_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ddd = EBook::find(i32::try_from(books::DDD).unwrap())
        .on(&tx)
        .await
        .unwrap();
    check("L360", &last_read_label(ddd.last_read));
}

#[tokio::test]
async fn enum__test_assign_nil_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx).await.change().set(EBook::status, None::<BStatus>);
    check("L365", &change.attribute(EBook::status));
}

#[tokio::test]
async fn enum__test_assign_nil_value_to_enum_which_defines_nil_value_to_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = awdr(&tx)
        .await
        .change()
        .set(EBook::last_read, None::<LastRead>);
    check("L370", &last_read_label(change.attribute(EBook::last_read)));
}

#[tokio::test]
async fn enum__test_constant_to_access_the_mapping() {
    let _cx = Cx::new(FIXTURES).await;
    // `Book.statuses[:proposed]`, `["written"]`, `[:published]`: the stored integers.
    check("L394", &BStatus::Proposed.as_int());
    check("L395", &BStatus::from_name("written").unwrap().as_int());
    check("L396", &BStatus::Published.as_int());
}

#[tokio::test]
async fn enum__test_building_new_objects_with_enum_scopes() {
    let _cx = Cx::new(FIXTURES).await;
    let written = EBook::filter(EBook::status.eq(BStatus::Written)).build(EBook::new());
    check(
        "L400",
        &(written.get(EBook::status) == Some(BStatus::Written)),
    );
    let read = EBook::filter(EBook::last_read.eq(LastRead::Read)).build(EBook::new());
    check(
        "L401",
        &(read.get(EBook::last_read) == Some(LastRead::Read)),
    );
    let spanish = EBook::filter(EBook::language.eq(Language::Spanish)).build(EBook::new());
    check(
        "L402",
        &(spanish.get(EBook::language) == Some(Language::Spanish)),
    );
    let invisible =
        EBook::filter(EBook::illustrator_visibility.eq(Visibility::Invisible)).build(EBook::new());
    check(
        "L403",
        &(invisible.get(EBook::illustrator_visibility) == Some(Visibility::Invisible)),
    );
}

#[tokio::test]
async fn enum__test_creating_new_objects_with_enum_scopes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let written = EBook::filter(EBook::status.eq(BStatus::Written))
        .create(EBook::new())
        .on(&tx)
        .await
        .unwrap();
    check("L407", &(written.status == Some(BStatus::Written)));
    let read = EBook::filter(EBook::last_read.eq(LastRead::Read))
        .create(EBook::new())
        .on(&tx)
        .await
        .unwrap();
    check("L408", &(read.last_read == Some(LastRead::Read)));
    let spanish = EBook::filter(EBook::language.eq(Language::Spanish))
        .create(EBook::new())
        .on(&tx)
        .await
        .unwrap();
    check("L409", &(spanish.language == Some(Language::Spanish)));
    let invisible = EBook::filter(EBook::illustrator_visibility.eq(Visibility::Invisible))
        .create(EBook::new())
        .on(&tx)
        .await
        .unwrap();
    check(
        "L410",
        &(invisible.illustrator_visibility == Some(Visibility::Invisible)),
    );
}

#[tokio::test]
async fn enum__test_attribute_for_database() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L424", &book.status.map(|s| s.as_int()));
    check("L425", &book.status);
    let change = book
        .change()
        .set(EBook::status, BStatus::from_name("published").unwrap());
    check("L429", &change.attribute(EBook::status).map(|s| s.as_int()));
    check("L430", &change.attribute(EBook::status));
}

#[tokio::test]
async fn enum__test_attributes_for_database() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L434", &book.status.map(|s| s.as_int()));
    let change = book
        .change()
        .set(EBook::status, BStatus::from_name("published").unwrap());
    check("L438", &change.attribute(EBook::status).map(|s| s.as_int()));
}

#[tokio::test]
async fn enum__test_validate_uniqueness() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `klass.delete_all; klass.create!(status: "proposed")`
    UniqBook::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    UniqBook::new()
        .set(UniqBook::status, Status1::Proposed)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let written = UniqBook::new()
        .set(UniqBook::status, Status1::Written)
        .validate_with()
        .on(&tx)
        .await;
    check("L645", &invalid_messages(written).is_empty());
    let proposed = UniqBook::new()
        .set(UniqBook::status, Status1::Proposed)
        .validate_with()
        .on(&tx)
        .await;
    check("L647", &!invalid_messages(proposed).is_empty());
}

/// `errors.full_messages` of a failed validation; empty when the record is valid.
fn invalid_messages(result: loco_orm::Result<()>) -> Vec<String> {
    match result {
        Ok(()) => Vec::new(),
        Err(loco_orm::Error::Validation(errors)) => errors.full_messages(),
        Err(other) => panic!("not a validation failure: {other}"),
    }
}

#[tokio::test]
async fn enum__test_validate_inclusion_of_value_in_array() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check(
        "L657",
        &InclBook::new()
            .set(InclBook::status, Status1::Proposed)
            .validate()
            .err()
            .is_some_and(|e| !e.full_messages().is_empty()),
    );
    check(
        "L659",
        &InclBook::new()
            .set(InclBook::status, Status1::Written)
            .validate()
            .err()
            .is_none_or(|e| e.full_messages().is_empty()),
    );
}

#[tokio::test]
async fn enum__test_enums_are_distinct_per_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book1 = Klass1::filter(Klass1::status.eq(Status1::Proposed))
        .create(Klass1::new())
        .on(&tx)
        .await
        .unwrap();
    let change1 = book1.change().set(Klass1::status, Status1::Written);
    check("L675", &change1.attribute_change(Klass1::status));
    let book2 = Klass2::filter(Klass2::status.eq(Status2::Drafted))
        .create(Klass2::new())
        .on(&tx)
        .await
        .unwrap();
    let change2 = book2.change().set(Klass2::status, Status2::Uploaded);
    check("L679", &change2.attribute_change(Klass2::status));
}

#[tokio::test]
async fn enum__test_enums_are_inheritable() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Class.new(Book)` inherits Book's enum; the subclass with its own `enum :status`
    // overrides it. Both read and write the one `books` table.
    let book1 = EBook::filter(EBook::status.eq(BStatus::Proposed))
        .create(EBook::new())
        .on(&tx)
        .await
        .unwrap();
    let change1 = book1.change().set(EBook::status, BStatus::Written);
    check("L691", &change1.attribute_change(EBook::status));
    let book2 = Klass2::filter(Klass2::status.eq(Status2::Drafted))
        .create(Klass2::new())
        .on(&tx)
        .await
        .unwrap();
    let change2 = book2.change().set(Klass2::status, Status2::Uploaded);
    check("L695", &change2.attribute_change(Klass2::status));
}

#[tokio::test]
async fn enum__test_enum_with_alias_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = AliasBook::filter(AliasBook::aliased_status.eq(BStatus::Proposed))
        .create(AliasBook::new())
        .on(&tx)
        .await
        .unwrap();
    check("L748", &(book.aliased_status == Some(BStatus::Proposed)));
    check("L749", &book.aliased_status);
    let book = AliasBook::find(book.id).on(&tx).await.unwrap();
    check("L752", &(book.aliased_status == Some(BStatus::Proposed)));
    check("L753", &book.aliased_status);
}

#[tokio::test]
async fn enum__test_enum_with_a_hash_with_symbol_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = EBook::new()
        .set(EBook::symbol_status, SymbolStatus::Proposed)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L758", &book.symbol_status);
    check(
        "L759",
        &(book.symbol_status == Some(SymbolStatus::Proposed)),
    );
}

#[tokio::test]
async fn enum__test_query_state_by_predicate_with_prefix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check(
        "L763",
        &(book.author_visibility == Some(Visibility::Visible)),
    );
    check(
        "L764",
        &(book.author_visibility != Some(Visibility::Invisible)),
    );
    check(
        "L765",
        &(book.illustrator_visibility == Some(Visibility::Visible)),
    );
    check(
        "L766",
        &(book.illustrator_visibility != Some(Visibility::Invisible)),
    );
}

#[tokio::test]
async fn enum__test_query_state_by_predicate_with_custom_prefix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L770", &(book.language == Some(Language::English)));
    check("L771", &(book.language != Some(Language::Spanish)));
    check("L772", &(book.language != Some(Language::French)));
}

#[tokio::test]
async fn enum__test_query_state_by_predicate_with_custom_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L776", &(book.difficulty == Some(Difficulty::Medium)));
    check("L777", &(book.difficulty != Some(Difficulty::Easy)));
    check("L778", &(book.difficulty != Some(Difficulty::Hard)));
}

#[tokio::test]
async fn enum__test_update_enum_attributes_with_custom_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let book = book
        .change()
        .set(EBook::difficulty, Difficulty::Medium)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L797", &(book.difficulty != Some(Difficulty::Easy)));
    check("L798", &(book.difficulty == Some(Difficulty::Medium)));
    check("L799", &(book.difficulty != Some(Difficulty::Hard)));
    let book = book
        .change()
        .set(EBook::difficulty, Difficulty::Easy)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L802", &(book.difficulty == Some(Difficulty::Easy)));
    check("L803", &(book.difficulty != Some(Difficulty::Medium)));
    check("L804", &(book.difficulty != Some(Difficulty::Hard)));
    let book = book
        .change()
        .set(EBook::difficulty, Difficulty::Hard)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L807", &(book.difficulty != Some(Difficulty::Easy)));
    check("L808", &(book.difficulty != Some(Difficulty::Medium)));
    check("L809", &(book.difficulty == Some(Difficulty::Hard)));
}

#[tokio::test]
async fn enum__test_uses_default_status_when_no_status_is_provided_in_fixtures() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = EBook::find(i32::try_from(books::TLG).unwrap())
        .on(&tx)
        .await
        .unwrap();
    check("L814", &(book.status == Some(BStatus::Proposed)));
    check("L815", &(book.language == Some(Language::English)));
}

#[tokio::test]
async fn enum__test_uses_default_value_from_database_on_initialization() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Book.new` reads the column default; the created row is the first place loco-orm shows it.
    let book = EBook::new().create().on(&tx).await.unwrap();
    check("L820", &(book.status == Some(BStatus::Proposed)));
}

#[tokio::test]
async fn enum__test_uses_default_value_from_database_on_initialization_when_using_custom_mapping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = EBook::new().create().on(&tx).await.unwrap();
    check("L825", &(book.cover == Some(Cover::Hard)));
}

#[tokio::test]
async fn enum__test_enum_labels_as_keyword_arguments() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = KwBook::new().create().on(&tx).await.unwrap();
    check("L946", &(book.status == Some(ActiveStatus::Active)));
    check("L947", &(book.status != Some(ActiveStatus::Archived)));
}

#[tokio::test]
async fn enum__test_option_names_can_be_used_as_label() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = OptBook::new().create().on(&tx).await.unwrap();
    check("L958", &(book.status == Some(OptionNames::Default)));
    check("L959", &(book.status != Some(OptionNames::Scopes)));
    check("L960", &(book.status != Some(OptionNames::Prefix)));
    check("L961", &(book.status != Some(OptionNames::Suffix)));
    check("L963", &(book.last_read == Some(OptionNames::Default)));
    check("L964", &(book.last_read != Some(OptionNames::Scopes)));
    check("L965", &(book.last_read != Some(OptionNames::Prefix)));
    check("L966", &(book.last_read != Some(OptionNames::Suffix)));
}

#[tokio::test]
async fn enum__test_capital_characters_for_enum_names() {
    let _cx = Cx::new(FIXTURES).await;
    let computer = WComputer::filter(WComputer::extended_warranty.eq(Warranty::ExtendedSilver))
        .build(WComputer::new());
    check(
        "L986",
        &(computer.get(WComputer::extended_warranty) == Some(Warranty::ExtendedSilver)),
    );
    check(
        "L987",
        &(computer.get(WComputer::extended_warranty) != Some(Warranty::ExtendedGold)),
    );
}

#[tokio::test]
async fn enum__test_unicode_characters_for_enum_names() {
    let _cx = Cx::new(FIXTURES).await;
    let book = FlagBook::filter(FlagBook::language.eq(Flag::Us)).build(FlagBook::new());
    check("L997", &(book.get(FlagBook::language) == Some(Flag::Us)));
    check("L998", &(book.get(FlagBook::language) != Some(Flag::Es)));
}

#[tokio::test]
async fn enum__test_mangling_collision_for_enum_names() {
    let _cx = Cx::new(FIXTURES).await;
    let computer =
        ZComputer::filter(ZComputer::timezone.eq(Zone::EtcGmtPlus1)).build(ZComputer::new());
    check(
        "L1008",
        &(computer.get(ZComputer::timezone) == Some(Zone::EtcGmtPlus1)),
    );
    check(
        "L1009",
        &(computer.get(ZComputer::timezone) != Some(Zone::EtcGmtMinus1)),
    );
}

#[tokio::test]
async fn enum__test_enum_with_float_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `instance.rating_medium!` on a new record: one INSERT of `rating: 0.5`.
    let instance = RatedBook::new()
        .set(RatedBook::rating, Rating::Medium)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L523", &(instance.rating == Some(Rating::Medium)));
    check("L524", &instance.rating.map(|r| r.as_float()));
    check("L525", &instance.rating.map(Rating::name));
}

#[tokio::test]
async fn enum__test_enum_on_custom_attribute_with_default() {
    let _cx = Cx::new(FIXTURES).await;
    // `attribute :status, default: 2`: a new record already holds `published`.
    check(
        "L839",
        &DefaultedBook::new()
            .attribute(DefaultedBook::status)
            .map(BStatus::name),
    );
}

#[tokio::test]
async fn enum__test_overloaded_default_by_default() {
    let _cx = Cx::new(FIXTURES).await;
    // `enum :status, .., default: :published`.
    check(
        "L848",
        &DefaultedBook::new()
            .attribute(DefaultedBook::status)
            .map(BStatus::name),
    );
}

/// `Book.type_for_attribute(col).type`: the symbol of the column's database type.
async fn column_type(cx: &Cx, column: &str) -> loco_orm_conformance::mig::Sym {
    use loco_orm::reflect::Reflect;
    let col = cx
        .db()
        .schema()
        .column("books", column)
        .await
        .unwrap()
        .unwrap_or_else(|| panic!("no column {column}"));
    loco_orm_conformance::mig::Sym::new(loco_orm_conformance::ar::assoc::s2::rails_type(col.ty))
}

#[tokio::test]
async fn enum__test_data_type_of_enum_type() {
    let cx = Cx::new(FIXTURES).await;
    check("L829", &column_type(&cx, "status").await);
}

#[tokio::test]
async fn enum__test_supports_attributes_declared_with_a_explicit_type() {
    let cx = Cx::new(FIXTURES).await;
    check("L1154", &column_type(&cx, "language").await);
}

#[tokio::test]
async fn enum__test_deserialize_enum_value_to_original_hash_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `enum :status, { proposed => 0, written => 1 }` with Struct keys: `create!(status: 0)` reads
    // back as the key it was declared with (L1021 holds a Ruby Struct and is opaque).
    let book = EBook::new()
        .set(EBook::status, BStatus::from_int(0).unwrap())
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L1022", &(book.status == Some(BStatus::Proposed)));
    check("L1023", &(book.status != Some(BStatus::Written)));
}
