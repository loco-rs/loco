//! `core_test.rb` inspect / `pretty_print` rows (D3601): `Model::inspect_class`,
//! `attributes_for_inspect`, `Partial::inspect`, `pretty_print` and the `Inspect` overrides.
//!
//! `attributes_for_inspect` is a process-wide class setting (Rails stubs it per test); every test
//! here and in `xm_inspect` that reads `Topic`'s inspect text holds [`INSPECT`] so a test that
//! narrows the list does not race one that reads all of it.
use loco_orm::{Model as _, NewRow};
use loco_orm_conformance::ar::assoc::t3::Topic as StiTopic;
use loco_orm_conformance::ar::assoc::xq::{
    decoded, inspecting, shouting, NonExistentTable, TitlePrimaryKeyTopic,
};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_match, known_gap, unchecked, Dialect as TestDialect};
use loco_orm_conformance::prelude::*;

pub static INSPECT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const FIXTURES: &[&str] = &["topics"];

/// Rails' `Topic.inspect` on the `topics` table (`test_inspect_class`, the recorded text).
const TOPIC_CLASS: &str = r"^Topic\(id: integer, title: string, author_name: string, author_email_address: string, written_on: datetime, bonus_time: time, last_read: date, content: text, important: text, binary_content: binary, approved: boolean, replies_count: integer, unique_replies_count: integer, parent_id: integer, parent_title: string, type: string, group: string, created_at: datetime, updated_at: datetime\)$";

/// `PP.pp(topics(:first))` (`test_pretty_print_persisted` / `_full`).
const PRETTY_FIRST: &str = r#"\A#<Topic:0x\w+
 id: 1,
 title: "The First Topic",
 author_name: "David",
 author_email_address: "david@loudthinking.com",
 written_on: "2003-07-16 14:28:11\.223300000 \+0000",
 bonus_time: "2000-01-01 14:28:00\.000000000 \+0000",
 last_read: "2004-04-15",
 content: "Have a nice day",
 important: nil,
 binary_content: nil,
 approved: false,
 replies_count: 1,
 unique_replies_count: 0,
 parent_id: nil,
 parent_title: nil,
 type: nil,
 group: nil,
 created_at: [^,]+,
 updated_at: [^,>]+>
\z"#;

#[tokio::test]
async fn core__test_inspect_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check_match(
        "L17",
        &Topic::inspect_class().on(&tx).await.unwrap(),
        TOPIC_CLASS,
    );
    let why = "`inspect_class` reads the columns of a model's table; a base type has none and no text of its own";
    unchecked("L15", &["assert_equal"], why);
    unchecked("L16", &["assert_equal"], why);
}

#[tokio::test]
async fn core__test_inspect_class_without_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L67",
        &NonExistentTable::inspect_class().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn core__test_inspect_includes_attributes_from_attributes_for_inspect() {
    let _lock = INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _list = Topic::set_attributes_for_inspect((Topic::id, Topic::title, Topic::author_name));
    let topic = Topic::find(1).on(&tx).await.unwrap();
    check("L29", &topic.inspect());
}

#[tokio::test]
async fn core__test_inspect_instance_with_lambda_date_formatter() {
    // `Time::DATE_FORMATS[:inspect]` (a Ruby global formatter) does not reach a date: the date
    // reads `"2004-04-15"` whatever the time formatter is.
    let _lock = INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _list = Topic::set_attributes_for_inspect((Topic::id, Topic::last_read));
    let topic = Topic::find(1).on(&tx).await.unwrap();
    check("L40", &topic.inspect());
}

#[tokio::test]
async fn core__test_inspect_limited_select_instance() {
    let _lock = INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _list = Topic::set_attributes_for_inspect((Topic::id, Topic::title));
    let id_only = Topic::filter(Topic::id.eq(Id::new(1)))
        .select_partial(Topic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L56", &id_only.inspect());
    let id_title = Topic::filter(Topic::id.eq(Id::new(1)))
        .select_partial((Topic::id, Topic::title))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L57", &id_title.inspect());
}

#[tokio::test]
async fn core__test_inspect_instance_with_non_primary_key_id_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = StiTopic::find(Id::new(1)).on(&tx).await.unwrap();
    let topic: TitlePrimaryKeyTopic = first.becomes().unwrap();
    check_match(
        "L63",
        &topic.inspect(),
        r#"^#<TitlePrimaryKeyTopic id: 1, title: "The First Topic", "#,
    );
}

#[tokio::test]
async fn core__test_pretty_print_with_non_primary_key_id_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = StiTopic::find(Id::new(1)).on(&tx).await.unwrap();
    let topic: TitlePrimaryKeyTopic = first.becomes().unwrap();
    check_match(
        "L223",
        &topic.pretty_print(),
        r"\A#<TitlePrimaryKeyTopic:0x\w+\n id: 1,\n",
    );
}

#[tokio::test]
async fn core__test_inspect_with_overridden_attribute_for_inspect() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = shouting::Topic::find(1).on(&tx).await.unwrap();
    check_match("L98", &topic.full_inspect(), r#"title: "THE FIRST TOPIC""#);
}

#[tokio::test]
async fn core__test_pretty_print_with_overridden_attribute_for_inspect() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = shouting::Topic::find(1).on(&tx).await.unwrap();
    let _all = shouting::Topic::set_attributes_for_inspect_all();
    check_match(
        "L242",
        &topic.pretty_print(),
        r#"\n title: "THE FIRST TOPIC",\n"#,
    );
}

#[tokio::test]
async fn core__test_pretty_print_overridden_by_inspect() {
    // The override is asked on a stored row only; the text of a new record is the default one.
    if known_gap(TestDialect::Sqlite, "unsaved-inspect-override")
        || known_gap(TestDialect::Postgres, "unsaved-inspect-override")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = inspecting::Topic::new().unsaved(&tx).await.unwrap();
    check("L216", &topic.pretty_print());
}

#[tokio::test]
async fn core__test_pretty_print_new() {
    let _lock = INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::author_email_address, "test@test.com")
        .unsaved(&tx)
        .await
        .unwrap();
    let actual = topic.pretty_print();
    // Rails' expected text, split at the address.
    let expected = "#<Topic:0xXXXXXX\n id: nil,\n title: nil,\n author_name: nil,\n author_email_address: \"test@test.com\",\n written_on: nil,\n bonus_time: nil,\n last_read: nil,\n content: nil,\n important: nil,\n binary_content: nil,\n approved: true,\n replies_count: 0,\n unique_replies_count: 0,\n parent_id: nil,\n parent_title: nil,\n type: nil,\n group: nil,\n created_at: nil,\n updated_at: nil>\n";
    let (head, tail) = expected.split_once("XXXXXX").unwrap();
    check("L135", &actual.starts_with(head));
    check("L136", &actual.ends_with(tail));
}

#[tokio::test]
async fn core__test_pretty_print_persisted() {
    let _lock = INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = decoded::Topic::find(1).on(&tx).await.unwrap();
    check_match("L165", &topic.pretty_print(), PRETTY_FIRST);
}

#[tokio::test]
async fn core__test_pretty_print_full() {
    let _lock = INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _short = decoded::Topic::set_attributes_for_inspect(decoded::Topic::id);
    let _all = decoded::Topic::set_attributes_for_inspect_all();
    let topic = decoded::Topic::find(1).on(&tx).await.unwrap();
    check_match("L195", &topic.pretty_print(), PRETTY_FIRST);
}

#[tokio::test]
async fn core__test_inspect_relation_with_virtual_field() {
    use loco_orm::expr::val;
    use loco_orm::ReadAsAttribute as _;
    use loco_orm_conformance::ar::assoc::xq::virtual_field::Topic as VTopic;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.limit(1).select("1 as virtual_field").first.full_inspect`: the row carries the
    // virtual attribute, then the key Rails always has (nil, not selected).
    let row = VTopic::query()
        .limit(1)
        .select_partial(val(1_i64).read_as(VTopic::virtual_field))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_match(
        "L82",
        &row.full_inspect(),
        r"\A#<Topic virtual_field: 1, id: nil>\z",
    );
}
