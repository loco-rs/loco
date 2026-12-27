//! `enum_test.rb`: `enum` declarations of `Book` (`#[db_enum]` columns of `EBook`).
use super::models::*;
use loco_orm::__private::{LogicalType, SqlType};
use loco_orm::types::DbIntEnum;
use loco_orm::write::tracked::{attribute_names, read_attribute, Tracked};
use loco_orm::NewRow as _;
use loco_orm_conformance::fixtures::books;
use loco_orm_conformance::oracle::{check_held, known_gap, Dialect};
use loco_orm_conformance::prelude::*;

/// `fixtures :books, :authors, :author_addresses` (`enum_test.rb:9`).
const FIXTURES: &[&str] = &["books", "authors", "author_addresses"];

/// `@book = books(:awdr)` (`enum_test.rb:12`).
pub(super) async fn awdr(tx: &impl Executor) -> EBook {
    EBook::find(i32::try_from(books::AWDR).unwrap())
        .on(tx)
        .await
        .unwrap()
}

/// The id of the row Rails reads with `.first`.
async fn first_id(query: Query<EBook>, tx: &impl Executor) -> Option<i32> {
    let first = query.first().on(tx).await.unwrap();
    first.map(|b| b.id.into_inner())
}

/// `assert_equal books(..), <query>.first`: the row is that fixture, by its id.
pub(super) async fn is_first(key: &str, fixture: i64, query: Query<EBook>, tx: &impl Executor) {
    let id = i32::try_from(fixture).unwrap();
    check_held(
        key,
        &["assert_equal"],
        first_id(query, tx).await == Some(id),
    );
}

/// `assert_not_equal @book, <query>.first`.
pub(super) async fn is_not_first(key: &str, query: Query<EBook>, tx: &impl Executor) {
    let id = i32::try_from(books::AWDR).unwrap();
    check_held(
        key,
        &["refute_equal"],
        first_id(query, tx).await != Some(id),
    );
}

/// `Book.where(status: label).first`: a label of no variant is looked for as no value at all.
async fn first_labelled(label: &str, tx: &impl Executor) -> Option<EBook> {
    EBook::filter(EBook::status.in_list(BStatus::from_label(label)))
        .first()
        .on(tx)
        .await
        .unwrap()
}

/// `attributes_for_database`: every attribute as the record hands it to the database.
fn attributes_for_database(book: &EBook) -> serde_json::Value {
    attribute_names::<EBook>()
        .into_iter()
        .map(|name| {
            let bind = read_attribute(book, name).unwrap();
            (name.to_owned(), loco_orm_conformance::ser::bind(&bind))
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

#[tokio::test]
async fn enum__test_query_state_by_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L54", &book.is_published());
    check("L55", &!book.is_written());
    check("L56", &!book.is_proposed());
    check("L58", &book.is_read());
    check("L59", &book.is_in_english());
    check("L60", &book.is_author_visibility_visible());
    check("L61", &book.is_illustrator_visibility_visible());
    check("L62", &book.is_with_medium_font_size());
    check("L63", &book.is_medium_to_read());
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
    is_first("L77", books::AWDR, EBook::published(), &tx).await;
    is_first("L78", books::AWDR, EBook::read(), &tx).await;
    is_first("L79", books::AWDR, EBook::in_english(), &tx).await;
    is_first("L80", books::AWDR, EBook::author_visibility_visible(), &tx).await;
    is_first(
        "L81",
        books::AWDR,
        EBook::illustrator_visibility_visible(),
        &tx,
    )
    .await;
    is_first("L82", books::AWDR, EBook::medium_to_read(), &tx).await;
    is_first("L83", books::DDD, EBook::forgotten(), &tx).await;
    let david = EAuthor::find(loco_orm_conformance::fixtures::authors::DAVID)
        .on(&tx)
        .await
        .unwrap();
    let unpublished = david.related(EAuthor::unpublished_books);
    let first = unpublished.first().on(&tx).await.unwrap();
    check_held(
        "L84",
        &["assert_equal"],
        first.map(|b| i64::from(b.id.into_inner())) == Some(books::RFR),
    );
}

#[tokio::test]
async fn enum__test_find_via_negative_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let not_published = EBook::not_published().contains(book.id);
    check("L88", &!not_published.on(&tx).await.unwrap());
    let not_proposed = EBook::not_proposed().contains(book.id);
    check("L89", &not_proposed.on(&tx).await.unwrap());
}

#[tokio::test]
async fn enum__test_find_via_where_with_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Book.statuses[:published]`: the stored integer is the variant's `as_int`; the typed
    // column takes the value itself.
    let published = BStatus::from_int(BStatus::Published.as_int()).unwrap();
    let written = BStatus::from_int(BStatus::Written.as_int()).unwrap();
    is_first(
        "L95",
        books::AWDR,
        EBook::filter(EBook::status.eq(published)),
        &tx,
    )
    .await;
    is_not_first("L96", EBook::filter(EBook::status.eq(written)), &tx).await;
    is_first(
        "L97",
        books::AWDR,
        EBook::filter(EBook::status.in_list([published, published])),
        &tx,
    )
    .await;
    is_not_first(
        "L98",
        EBook::filter(EBook::status.in_list([written, written])),
        &tx,
    )
    .await;
    is_not_first("L99", EBook::filter(EBook::status.ne(published)), &tx).await;
    is_first(
        "L100",
        books::AWDR,
        EBook::filter(EBook::status.ne(written)),
        &tx,
    )
    .await;
}

#[tokio::test]
async fn enum__test_find_via_where_with_symbols() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    is_first(
        "L116",
        books::AWDR,
        EBook::filter(EBook::status.eq(BStatus::Published)),
        &tx,
    )
    .await;
    is_not_first(
        "L117",
        EBook::filter(EBook::status.eq(BStatus::Written)),
        &tx,
    )
    .await;
    is_first(
        "L118",
        books::AWDR,
        EBook::filter(EBook::status.in_list([BStatus::Published, BStatus::Published])),
        &tx,
    )
    .await;
    is_not_first(
        "L119",
        EBook::filter(EBook::status.in_list([BStatus::Written, BStatus::Written])),
        &tx,
    )
    .await;
    is_not_first(
        "L120",
        EBook::filter(EBook::status.ne(BStatus::Published)),
        &tx,
    )
    .await;
    is_first(
        "L121",
        books::AWDR,
        EBook::filter(EBook::status.ne(BStatus::Written)),
        &tx,
    )
    .await;
    // An enum has no label for NULL: `last_read: :forgotten` is the scope the model writes.
    is_first("L122", books::DDD, EBook::forgotten(), &tx).await;
    check("L123", &first_labelled("prohibited", &tx).await);
    is_first(
        "L124",
        books::AWDR,
        EBook::filter(EBook::cover.eq(Cover::Soft)),
        &tx,
    )
    .await;
    is_first(
        "L125",
        books::AWDR,
        EBook::filter(EBook::cover.ne(Cover::Hard)),
        &tx,
    )
    .await;
}

#[tokio::test]
async fn enum__test_find_via_where_with_strings() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let published = BStatus::from_label("published").unwrap();
    let written = BStatus::from_label("written").unwrap();
    is_first(
        "L129",
        books::AWDR,
        EBook::filter(EBook::status.eq(published)),
        &tx,
    )
    .await;
    is_not_first("L130", EBook::filter(EBook::status.eq(written)), &tx).await;
    is_first(
        "L131",
        books::AWDR,
        EBook::filter(EBook::status.in_list([published, published])),
        &tx,
    )
    .await;
    is_not_first(
        "L132",
        EBook::filter(EBook::status.in_list([written, written])),
        &tx,
    )
    .await;
    is_not_first("L133", EBook::filter(EBook::status.ne(published)), &tx).await;
    is_first(
        "L134",
        books::AWDR,
        EBook::filter(EBook::status.ne(written)),
        &tx,
    )
    .await;
    // An enum has no label for NULL: `last_read: "forgotten"` is the scope the model writes.
    is_first("L135", books::DDD, EBook::forgotten(), &tx).await;
    check("L136", &first_labelled("prohibited", &tx).await);
}

#[tokio::test]
async fn enum__test_build_from_scope() {
    let _cx = Cx::new(FIXTURES).await;
    let written = EBook::written().build(EBook::new());
    check(
        "L157",
        &(written.get(EBook::status) == Some(BStatus::Written)),
    );
    check(
        "L158",
        &(written.get(EBook::status) != Some(BStatus::Proposed)),
    );
    let hard = PBook::hard().build(PBook::new());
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
    let book = awdr(&tx).await;
    let book = book.set_written().on(&tx).await.unwrap();
    check("L174", &book.is_written());
    let book = book.set_in_english().on(&tx).await.unwrap();
    check("L176", &book.is_in_english());
    let book = book.set_author_visibility_visible().on(&tx).await.unwrap();
    check("L178", &book.is_author_visibility_visible());
    let book = book.set_hard().on(&tx).await.unwrap();
    check("L180", &book.is_hard());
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
    check("L185", &book.is_written());
    let book = book
        .change()
        .set(EBook::cover, Cover::Hard)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L187", &book.is_hard());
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
        .assign(EBook::status, "written")
        .unwrap();
    check(
        "L204",
        &(change.attribute(EBook::status) == Some(BStatus::Written)),
    );
    let change = change.assign(EBook::cover, "hard").unwrap();
    check(
        "L206",
        &(change.attribute(EBook::cover) == Some(Cover::Hard)),
    );
}

#[tokio::test]
async fn enum__test_enum_changed_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut book = Tracked::new(awdr(&tx).await);
    book.set(EBook::status, BStatus::Proposed);
    book.set(EBook::language, Language::Spanish);
    // `changed_attributes[name]`: the value the attribute had, as its column holds it.
    let changed = book.changed_attributes();
    let was = |name: &str| {
        let found = changed.iter().find(|(changed, _)| *changed == name);
        found.map(|(_, bind)| bind.clone()).unwrap()
    };
    check("L214", &BStatus::from_bind(&was("status")));
    check("L215", &Language::from_bind(&was("language")));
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
        .assign(EBook::status, "proposed")
        .unwrap();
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
    // `attribute_changed?(:status, to: "proposed")`: the change is asked for and compared here.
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
    // `attribute_changed?(:status, from: old_status)`: the change is asked for and compared here.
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
    // `attribute_changed?(:status, from: old_status, to: "proposed")`: the change is asked for and compared here.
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
    let written = EBook::written().build(EBook::new());
    check(
        "L400",
        &(written.get(EBook::status) == Some(BStatus::Written)),
    );
    let read = EBook::read().build(EBook::new());
    check(
        "L401",
        &(read.get(EBook::last_read) == Some(LastRead::Read)),
    );
    let spanish = EBook::in_spanish().build(EBook::new());
    check(
        "L402",
        &(spanish.get(EBook::language) == Some(Language::Spanish)),
    );
    let invisible = EBook::illustrator_visibility_invisible().build(EBook::new());
    check(
        "L403",
        &(invisible.get(EBook::illustrator_visibility) == Some(Visibility::Invisible)),
    );
}

#[tokio::test]
async fn enum__test_creating_new_objects_with_enum_scopes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let written = EBook::written().create(EBook::new()).on(&tx).await.unwrap();
    check("L407", &written.is_written());
    let read = EBook::read().create(EBook::new()).on(&tx).await.unwrap();
    check("L408", &read.is_read());
    let spanish = EBook::in_spanish()
        .create(EBook::new())
        .on(&tx)
        .await
        .unwrap();
    check("L409", &spanish.is_in_spanish());
    let invisible = EBook::illustrator_visibility_invisible()
        .create(EBook::new())
        .on(&tx)
        .await
        .unwrap();
    check("L410", &invisible.is_illustrator_visibility_invisible());
}

#[tokio::test]
async fn enum__test_attribute_for_database() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut book = Tracked::new(awdr(&tx).await);
    let for_database = |book: &EBook| {
        let bind = read_attribute(book, "status").unwrap();
        loco_orm_conformance::ser::bind(&bind)
    };
    check("L424", &for_database(&book));
    check("L425", &book.status);
    book.set(EBook::status, BStatus::from_label("published"));
    check("L429", &for_database(&book));
    check("L430", &book.status);
}

#[tokio::test]
async fn enum__test_attributes_for_database() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut book = Tracked::new(awdr(&tx).await);
    check("L434", &attributes_for_database(&book)["status"]);
    book.set(EBook::status, BStatus::from_label("published"));
    check("L438", &attributes_for_database(&book)["status"]);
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
    // A Rust model has no subclass. `SubBook1` names the enum of `Book` for its own column and gets its scopes;
    // `SubBook2` names another one. That a subclass has the enum without naming it is not checked.
    let book1 = SubBook1::proposed()
        .create(SubBook1::new())
        .on(&tx)
        .await
        .unwrap();
    let change1 = book1.change().set(SubBook1::status, BStatus::Written);
    check("L691", &change1.attribute_change(SubBook1::status));
    let book2 = SubBook2::drafted()
        .create(SubBook2::new())
        .on(&tx)
        .await
        .unwrap();
    let change2 = book2.change().set(SubBook2::status, Status2::Uploaded);
    check("L695", &change2.attribute_change(SubBook2::status));
}

#[tokio::test]
async fn enum__test_enum_with_alias_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = AliasBook::proposed()
        .create(AliasBook::new())
        .on(&tx)
        .await
        .unwrap();
    check("L748", &book.is_proposed());
    check("L749", &book.aliased_status);
    let book = AliasBook::find(book.id).on(&tx).await.unwrap();
    check("L752", &book.is_proposed());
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
    check("L759", &book.is_symbol_status_proposed());
}

#[tokio::test]
async fn enum__test_query_state_by_predicate_with_prefix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L763", &book.is_author_visibility_visible());
    check("L764", &!book.is_author_visibility_invisible());
    check("L765", &book.is_illustrator_visibility_visible());
    check("L766", &!book.is_illustrator_visibility_invisible());
}

#[tokio::test]
async fn enum__test_query_state_by_predicate_with_custom_prefix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L770", &book.is_in_english());
    check("L771", &!book.is_in_spanish());
    check("L772", &!book.is_in_french());
}

#[tokio::test]
async fn enum__test_query_state_by_predicate_with_custom_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    check("L776", &book.is_medium_to_read());
    check("L777", &!book.is_easy_to_read());
    check("L778", &!book.is_hard_to_read());
}

#[tokio::test]
async fn enum__test_update_enum_attributes_with_custom_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let book = book.set_medium_to_read().on(&tx).await.unwrap();
    check("L797", &!book.is_easy_to_read());
    check("L798", &book.is_medium_to_read());
    check("L799", &!book.is_hard_to_read());
    let book = book.set_easy_to_read().on(&tx).await.unwrap();
    check("L802", &book.is_easy_to_read());
    check("L803", &!book.is_medium_to_read());
    check("L804", &!book.is_hard_to_read());
    let book = book.set_hard_to_read().on(&tx).await.unwrap();
    check("L807", &!book.is_easy_to_read());
    check("L808", &!book.is_medium_to_read());
    check("L809", &book.is_hard_to_read());
}

#[tokio::test]
async fn enum__test_uses_default_status_when_no_status_is_provided_in_fixtures() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = EBook::find(i32::try_from(books::TLG).unwrap())
        .on(&tx)
        .await
        .unwrap();
    check("L814", &book.is_proposed());
    check("L815", &book.is_in_english());
}

#[tokio::test]
async fn enum__test_uses_default_value_from_database_on_initialization() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Book.new`: the unsaved record reads the column default.
    let book = EBook::new().unsaved(&tx).await.unwrap();
    check(
        "L820",
        &(book.get(EBook::status) == Some(BStatus::Proposed)),
    );
}

#[tokio::test]
async fn enum__test_uses_default_value_from_database_on_initialization_when_using_custom_mapping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Book.new`: the unsaved record reads the column default.
    let book = EBook::new().unsaved(&tx).await.unwrap();
    check("L825", &(book.get(EBook::cover) == Some(Cover::Hard)));
}

#[tokio::test]
async fn enum__test_enum_labels_as_keyword_arguments() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `klass.new`: the predicates are methods of a stored record, so the new one is asked for its value.
    let book = KwBook::new().unsaved(&tx).await.unwrap();
    let status = book.get(KwBook::status);
    check("L946", &(status == ActiveStatus::from_label("active")));
    check("L947", &(status != ActiveStatus::from_label("archived")));
}

#[tokio::test]
async fn enum__test_option_names_can_be_used_as_label() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `klass.new`: the predicates are methods of a stored record, so the new one is asked for its values.
    let book = OptBook::new().unsaved(&tx).await.unwrap();
    let is = |value: Option<OptionNames>, label: &str| value == OptionNames::from_label(label);
    let status = book.get(OptBook::status);
    check("L958", &is(status, "default"));
    check("L959", &!is(status, "scopes"));
    check("L960", &!is(status, "prefix"));
    check("L961", &!is(status, "suffix"));
    // The names the labels make with the prefix and the suffix, asked of the saved record.
    let book = OptBook::new().create().on(&tx).await.unwrap();
    check("L963", &book.is_p_default_last_read());
    check("L964", &!book.is_p_scopes_last_read());
    check("L965", &!book.is_p_prefix_last_read());
    check("L966", &!book.is_p_suffix_last_read());
}

#[tokio::test]
async fn enum__test_capital_characters_for_enum_names() {
    let _cx = Cx::new(FIXTURES).await;
    let computer = WComputer::extended_silver().build(WComputer::new());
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
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `klass.🇺🇸.build`: a method cannot have that name, the label does. A built row has no predicates, so
    // the book is created.
    let book = FlagBook::us()
        .create(FlagBook::new())
        .on(&tx)
        .await
        .unwrap();
    let is = |label: &str| book.language.map(|flag| flag.label()) == Some(label);
    check("L997", &(book.is_us() && is("🇺🇸")));
    check("L998", &(!book.is_es() && !is("🇪🇸")));
}

#[tokio::test]
async fn enum__test_mangling_collision_for_enum_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Two columns `NOT NULL` without a default are set, as the computer is created: a built row has no predicates.
    let new = ZComputer::new()
        .set(ZComputer::developer, 1)
        .set(ZComputer::extended_warranty, 1);
    let computer = ZComputer::Etc_GMT_plus_1()
        .create(new)
        .on(&tx)
        .await
        .unwrap();
    check("L1008", &computer.is_Etc_GMT_plus_1());
    check("L1009", &!computer.is_Etc_GMT_minus_1());
}

#[tokio::test]
async fn enum__test_enum_with_float_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `rating_medium!` is a method of a stored record: the new one is saved first.
    let instance = RatedBook::new().create().on(&tx).await.unwrap();
    let instance = instance.set_rating_medium().on(&tx).await.unwrap();
    check("L523", &instance.is_rating_medium());
    let for_database = read_attribute(&instance, "rating").unwrap();
    check("L524", &loco_orm_conformance::ser::bind(&for_database));
    check("L525", &instance.rating);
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

/// `type_for_attribute(..).type` as the symbol Rails has for it.
fn type_symbol(ty: LogicalType) -> loco_orm_conformance::mig::Sym {
    let name = match ty {
        LogicalType::SmallInt | LogicalType::Integer | LogicalType::BigInt => "integer".to_owned(),
        other => format!("{other:?}"),
    };
    loco_orm_conformance::mig::Sym::new(&name)
}

#[tokio::test]
async fn enum__test_data_type_of_enum_type() {
    let _cx = Cx::new(FIXTURES).await;
    // The type the model gives the attribute, which is that of the enum.
    let status = EBook::COLUMNS.iter().find(|c| c.name == "status").unwrap();
    check("L829", &type_symbol(status.logical));
}

#[tokio::test]
async fn enum__test_supports_attributes_declared_with_a_explicit_type() {
    let _cx = Cx::new(FIXTURES).await;
    let types = GenreBook::attribute_types();
    let genre = types.into_iter().find(|(name, _)| *name == "my_genre");
    check("L1154", &genre.map(|(_, ty)| type_symbol(ty)));
}

#[tokio::test]
async fn enum__test_deserialize_enum_value_to_original_hash_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The Ruby Struct that is the key is the variant here.
    let book = KeyBook::new()
        .assign(KeyBook::status, 0)
        .unwrap()
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L1021", &book.status);
    check("L1022", &book.is_proposed());
    check("L1023", &!book.is_written());
}
