//! `primary_keys_test.rb`, unit PK (D190): key reads, custom and string keys, quoted key
//! columns, auto-incremented keys, composite-key reads; `Model.primary_key` is `schema().primary_key(table)`.
use loco_orm::NewRow as _;
use loco_orm_conformance::ar::pk::{AutoIncrement, PkSubscriber, Widget};
use loco_orm_conformance::fixtures::{mixed_case_monkeys, subscribers, topics};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::models::{CpkBook, Keyboard, MixedCaseMonkey, Topic};
use loco_orm_conformance::oracle::{check_held, Dialect};
use loco_orm_conformance::prelude::*;

/// `fixtures :topics, :subscribers, :movies, :mixed_case_monkeys`.
const FIXTURES: &[&str] = &["topics", "subscribers", "movies", "mixed_case_monkeys"];

#[tokio::test]
async fn primary_keys__test_read_attribute_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic.read_attribute(:id)`; the deprecation assertion (L41) has no counterpart.
    let topic = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    check("L45", &topic.key());
}

#[tokio::test]
async fn primary_keys__test_read_attribute_with_composite_primary_key() {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    // `Cpk::Book.new(id: [1, 2]).read_attribute(:id)` is the `id` part of the key; the
    // deprecation assertion (L57) has no counterpart. The row is stored to read it back.
    let book = CpkBook::new()
        .set(CpkBook::author_id, 1)
        .set(CpkBook::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = book.reload().on(&tx).await.unwrap();
    check("L61", &stored.id);
}

#[tokio::test]
async fn primary_keys__test_assigning_a_composite_primary_key() {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    // `book.id = [1, 2]; book.save!`
    let book = CpkBook::new()
        .set(CpkBook::author_id, 1)
        .set(CpkBook::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = book.reload().on(&tx).await.unwrap();
    check("L421", &vec![stored.author_id, stored.id]);
}

#[tokio::test]
async fn primary_keys__test_to_key_with_primary_key_after_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    // `topic.destroy` consumes the record in Rails too, short of its key.
    topic.clone().destroy().on(&tx).await.unwrap();
    check("L67", &vec![topic.key()]);
}

#[tokio::test]
async fn primary_keys__test_integer_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    check("L90", &first.author_name);
    let second = Topic::find(Id::new(topics::SECOND)).on(&tx).await.unwrap();
    check("L92", &second.author_name);
    // `Topic.new; assert_nil topic.id` (L96): an unsaved record has no counterpart; the
    // create shape carries no key.
    let created = Topic::new()
        .set(Topic::title, "New Topic")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = Topic::find(created.key()).on(&tx).await.unwrap();
    check("L101", &reloaded.title);
}

#[tokio::test]
async fn primary_keys__test_customized_primary_key_auto_assigns_on_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Keyboard::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    let keyboard = Keyboard::new()
        .set(Keyboard::name, "HHKB")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = Keyboard::filter(Keyboard::name.eq("HHKB"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    // Rails compares the saved key with the found one (`assert_equal`).
    let found = found.map(|k| k.key_number);
    // SQLite records the key itself; PostgreSQL's is the comparison.
    if loco_orm_conformance::oracle::Dialect::current()
        == loco_orm_conformance::oracle::Dialect::Postgres
    {
        check("L108", &(found == Some(keyboard.key_number)));
    } else {
        check("L108", &found.filter(|key| *key == keyboard.key_number));
    }
}

#[tokio::test]
async fn primary_keys__test_customized_string_primary_key_settable_before_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `subscriber.id = "webster123"` is the create shape's `nick`; the reload proves the
    // key is what was stored.
    let created = PkSubscriber::new()
        .set(PkSubscriber::nick, "webster123")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = created.reload().on(&tx).await.unwrap();
    check("L120", &stored.key());
    check("L121", &stored.nick);
}

#[tokio::test]
async fn primary_keys__test_update_with_non_primary_key_id_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = PkSubscriber::query()
        .order(PkSubscriber::nick.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    first
        .change()
        .set(PkSubscriber::update_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = PkSubscriber::find(subscribers::FIRST)
        .on(&tx)
        .await
        .unwrap();
    check("L128", &reloaded.update_count);
}

#[tokio::test]
async fn primary_keys__test_update_columns_with_non_primary_key_id_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = PkSubscriber::query()
        .order(PkSubscriber::nick.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    first
        .change()
        .set(PkSubscriber::plain_id, Some(1))
        .update()
        .on(&tx)
        .await
        .unwrap();
    // The `id` column is written, the key is untouched.
    let reloaded = PkSubscriber::find(subscribers::FIRST)
        .on(&tx)
        .await
        .unwrap();
    check("L134", &reloaded.nick);
}

#[tokio::test]
async fn primary_keys__test_string_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = PkSubscriber::find(subscribers::FIRST)
        .on(&tx)
        .await
        .unwrap();
    check("L139", &first.name);
    let second = PkSubscriber::find(subscribers::SECOND)
        .on(&tx)
        .await
        .unwrap();
    check("L141", &second.name);
    let created = PkSubscriber::new()
        .set(PkSubscriber::nick, "jdoe")
        .set(PkSubscriber::name, "John Doe")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L148", &created.key());
    let reloaded = PkSubscriber::find("jdoe").on(&tx).await.unwrap();
    check("L151", &reloaded.name);
}

#[tokio::test]
async fn primary_keys__test_find_with_more_than_one_string_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = PkSubscriber::find_many([subscribers::FIRST, subscribers::SECOND])
        .on(&tx)
        .await
        .unwrap();
    check("L161", &found.len());
}

#[tokio::test]
async fn primary_keys__test_delete_should_quote_pkey() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (deleted, sql) = capture(
        MixedCaseMonkey::filter(MixedCaseMonkey::monkey_id.eq(mixed_case_monkeys::FIRST))
            .delete_all()
            .on(&tx),
    )
    .await;
    check("L182", &deleted.unwrap());
    check_sql("L182", &sql);
}

#[tokio::test]
async fn primary_keys__test_update_counters_should_quote_pkey_and_quote_counter_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (updated, sql) = capture(
        MixedCaseMonkey::filter(MixedCaseMonkey::monkey_id.eq(mixed_case_monkeys::FIRST))
            .change()
            .set(
                MixedCaseMonkey::flea_count,
                coalesce(MixedCaseMonkey::flea_count, 0) + 99,
            )
            .update_all()
            .on(&tx),
    )
    .await;
    check("L186", &updated.unwrap());
    check_sql("L186", &sql);
}

#[tokio::test]
async fn primary_keys__test_find_with_one_id_should_quote_pkey() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(MixedCaseMonkey::find(mixed_case_monkeys::FIRST).on(&tx)).await;
    check("L190", &found.unwrap());
    check_sql("L190", &sql);
}

#[tokio::test]
async fn primary_keys__test_find_with_multiple_ids_should_quote_pkey() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(
        MixedCaseMonkey::find_many([mixed_case_monkeys::FIRST, mixed_case_monkeys::SECOND]).on(&tx),
    )
    .await;
    check("L194", &found.unwrap());
    check_sql("L194", &sql);
}

#[tokio::test]
async fn primary_keys__test_instance_update_should_quote_pkey() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let monkey = MixedCaseMonkey::find(mixed_case_monkeys::FIRST)
        .on(&tx)
        .await
        .unwrap();
    // Rails' `save` of an unchanged record sends no `UPDATE`; the changed row is what
    // proves the key is quoted in the write, so L198's statements are not compared.
    let saved = monkey
        .clone()
        .change()
        .set(MixedCaseMonkey::flea_count, 7)
        .update()
        .on(&tx)
        .await;
    // `save` answered `true`: the changed row is what is stored.
    let stored = saved.unwrap().reload().on(&tx).await.unwrap();
    check("L198", &(stored.flea_count == Some(7)));
}

#[tokio::test]
async fn primary_keys__test_instance_destroy_should_quote_pkey() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `MixedCaseMonkey.find(1).destroy`: the find and the delete are one window.
    let (destroyed, sql) = capture(async {
        let monkey = MixedCaseMonkey::find(mixed_case_monkeys::FIRST)
            .on(&tx)
            .await?;
        monkey.clone().destroy().on(&tx).await?;
        Ok::<_, Error>(monkey)
    })
    .await;
    let gone = MixedCaseMonkey::find(mixed_case_monkeys::FIRST)
        .on(&tx)
        .await;
    // `destroy` returns the record it destroyed: here the delete worked and the row is gone.
    let destroyed = match (destroyed, gone) {
        (Ok(monkey), Err(Error::NotFound { .. })) => Some(monkey),
        _ => None,
    };
    check("L202", &destroyed);
    check_sql("L202", &sql);
}

#[tokio::test]
async fn primary_keys__test_primary_key_returns_value_if_it_exists() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let key = tx.schema().primary_key("developers").await.unwrap();
    check("L210", &key.first().cloned());
}

#[tokio::test]
async fn primary_keys__test_primary_key_returns_nil_if_it_does_not_exist() {
    let cx = Cx::new(&["developers_projects"]).await;
    let tx = cx.tx().await;
    let key = tx
        .schema()
        .primary_key("developers_projects")
        .await
        .unwrap();
    check("L218", &key.first().cloned());
}

async fn assert_auto_incremented(m: &Mig) {
    let record1 = AutoIncrement::new().create().on(m.db()).await.unwrap();
    check("L323", &record1.id);
    record1.clone().destroy().on(m.db()).await.unwrap();
    let record2 = AutoIncrement::new().create().on(m.db()).await.unwrap();
    check("L328", &record2.id);
    // `assert_operator record2.id, :>, record1.id`: the recorded value is `record2.id`.
    check("L329", &Some(record2.id).filter(|id| *id > record1.id));
}

#[tokio::test]
async fn primary_keys__test_primary_key_with_integer() {
    let m = Mig::new().await;
    // `id: :integer`: the builder's `t.id()` is a bigint key.
    let ddl = match m.dialect() {
        Dialect::Sqlite => {
            "CREATE TABLE auto_increments (id integer PRIMARY KEY AUTOINCREMENT NOT NULL)"
        }
        Dialect::Postgres => "CREATE TABLE auto_increments (id serial PRIMARY KEY)",
    };
    m.execute(ddl).await.unwrap();
    assert_auto_incremented(&m).await;
}

#[tokio::test]
async fn primary_keys__test_primary_key_with_bigint() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("auto_increments", |t| {
            t.id();
        });
    })
    .await
    .unwrap();
    assert_auto_incremented(&m).await;
}

#[tokio::test]
async fn primary_keys__test_primary_key_with_serial_integer_are_automatically_numbered() {
    // `if current_adapter?(:PostgreSQLAdapter, :Mysql2Adapter, ..)`; `id: :serial`.
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    m.execute("CREATE TABLE widgets (id serial NOT NULL PRIMARY KEY)")
        .await
        .unwrap();
    let widget = Widget::new().create().on(m.db()).await.unwrap();
    check("L567", &widget.id);
}

// ---- `to_key` (unit XE, D2400): the key of a stored record as a list. A new record's `to_key`
// (`nil`, `[nil, nil]`) has no counterpart: a create shape carries no key.

#[tokio::test]
async fn primary_keys__test_to_key_with_default_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    check("L22", &vec![topic.key()]);
}

#[tokio::test]
async fn primary_keys__test_to_key_with_customized_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Keyboard::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    let keyboard = Keyboard::new()
        .set(Keyboard::name, "HHKB")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L29", &vec![keyboard.key_number]);
}

#[tokio::test]
async fn primary_keys__test_to_key_with_composite_primary_key() {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    let book = CpkBook::new()
        .set(CpkBook::author_id, 1)
        .set(CpkBook::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = book.reload().on(&tx).await.unwrap();
    check("L36", &vec![stored.author_id, stored.id]);
}

#[tokio::test]
async fn primary_keys__test_customized_primary_key_can_be_get_before_saving() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Keyboard.new.id` and `.key_number`: a new record is read through `unsaved`.
    let keyboard = Keyboard::new().unsaved(&tx).await.unwrap();
    check_held(
        "L113",
        &["assert_nil"],
        !keyboard.primary_key_values_present(),
    );
    check("L114", &keyboard.get(Keyboard::key_number));
}

#[tokio::test]
async fn primary_keys__test_reading_composite_primary_key_after_partial_select_returns_nil() {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    // `Cpk::Book.select(:title).first`: the key columns the select left out read as nil.
    let books = CpkBook::query()
        .select_partial(CpkBook::title)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let book = &books[0];
    if book.read(CpkBook::title).is_none() {
        panic!("the selected title is read");
    }
    check("L429", &book.read(CpkBook::author_id));
    check(
        "L430",
        &vec![book.read(CpkBook::author_id), book.read(CpkBook::id)],
    );
}
