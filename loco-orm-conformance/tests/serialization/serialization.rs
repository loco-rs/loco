//! Unit BM (D255), batch c: `serialization_test.rb`, `json_serialization_test.rb`,
//! `coders/json_test.rb` (the shared JSON cases are in `json_shared.rs`).
//!
//! A model has no `to_json`: the app derives `serde::Serialize` on it (SPEC §2) and a model loaded
//! with `.with(Relation)` serializes as its fields plus one key per loaded relation. The Rails
//! regexps are stated as the regexps that loco-orm's JSON text must match (`check_match`).
use loco_orm::attributes::{Typed, ValueType};
use loco_orm::cast::JsonAttr;
use loco_orm::migrate::reflect::Reflect;
use loco_orm::msgpack::wire::RailsYaml;
use loco_orm::types::{AttributeInput, LogicalType};
use loco_orm::write::dirty::{Key, Writes};
use loco_orm::write::tracked::Tracked;
use loco_orm::write::NewRow;
use loco_orm::{to_json_list, Serializable, Spec};
use loco_orm_conformance::ar::assoc::bm_c::*;
use loco_orm_conformance::ar::assoc::sr::*;
use loco_orm_conformance::models::{AdminUser, Book};
use loco_orm_conformance::oracle::{
    check_held, check_match, check_passes, known_gap, unchecked, Dialect,
};
use loco_orm_conformance::prelude::*;

const SER_FIXTURES: &[&str] = &["books"];
const JSON_FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "comments",
    "tags",
    "taggings",
];

fn at_2006_08_01() -> NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(2006, 8, 1)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .unwrap_or_else(|| panic!("date"))
}

/// `Contact.new` (every attribute nil).
const fn blank_contact() -> BmcContact {
    BmcContact {
        id: Id::new(0),
        name: None,
        age: None,
        avatar: None,
        created_at: None,
        awesome: None,
        preferences: None,
        alternative_id: None,
    }
}

fn to_json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|e| panic!("to_json: {e}"))
}

// ---- serialization_test.rb ------------------------------------------------------------------

/// `Contact.new.to_json` read back by `from_json`: the same attribute names.
#[tokio::test]
async fn serialization__test_serialize_should_be_reversible() {
    let cx = Cx::new(SER_FIXTURES).await;
    let _tx = cx.tx().await;
    let contact = contact_from(&to_json(&blank_contact()));
    let blank =
        contact.name.is_none() && contact.created_at.is_none() && contact.preferences.is_none();
    let attributes = loco_orm_conformance::ser::record(&contact)["attributes"].take();
    let mut names: Vec<String> = attributes
        .as_object()
        .map(|own| own.keys().cloned().collect())
        .unwrap_or_default();
    names.sort();
    check("L37", &blank.then_some(names));
}

#[tokio::test]
async fn serialization__test_read_attribute_for_serialization_with_format_without_method_missing() {
    let cx = Cx::new(SER_FIXTURES).await;
    let _tx = cx.tx().await;
    let book = Book::new();
    check("L81", &book.attribute(Book::format));
}

#[tokio::test]
async fn serialization__test_read_attribute_for_serialization_with_format_after_init() {
    let cx = Cx::new(SER_FIXTURES).await;
    let _tx = cx.tx().await;
    let book = Book::new().set(Book::format, "paperback");
    check("L89", &book.attribute(Book::format));
}

#[tokio::test]
async fn serialization__test_read_attribute_for_serialization_with_format_after_find() {
    let cx = Cx::new(SER_FIXTURES).await;
    let tx = cx.tx().await;
    let book = Book::find(1)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    check("L97", &book.format);
}

#[tokio::test]
async fn serialization__test_find_records_by_serialized_attributes_through_join() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let title = || AsText(Json("Hello".to_owned()));
    let author = BmcAuthor::new()
        .set(BmcAuthor::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    BmcSerializedPost::new()
        .set(BmcSerializedPost::author_id, author.id.into_inner())
        .set(BmcSerializedPost::title, title())
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    // The column holds the coded text, not `Hello`. SQL is not compared: the coder is JSON here
    // and YAML in Rails.
    let stored: String = loco_orm::raw::query::<(String,)>("SELECT title FROM serialized_posts")
        .sole()
        .on(&tx)
        .await
        .unwrap()
        .0;
    let coded = stored == r#""Hello""#;
    let found = BmcAuthor::query()
        .joins(BmcAuthor::serialized_posts)
        .filter(BmcAuthor::name.eq("David"))
        .filter(BmcSerializedPost::title.eq(title()))
        .all()
        .on(&tx)
        .await;
    check("L104", &found.ok().filter(|_| coded).map(|v| v.len()));
}

// ---- json_serialization_test.rb -------------------------------------------------------------

#[tokio::test]
async fn json_serialization__test_should_encode_all_encodable_attributes() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let contact = BmcContact {
        name: Some("Konata Izumi".to_owned()),
        age: Some(16),
        avatar: Some(b"binarydata".to_vec()),
        created_at: Some(at_2006_08_01()),
        awesome: Some(true),
        preferences: Some(Json(serde_json::json!({ "shows": "anime" }))),
        ..blank_contact()
    };
    let json = to_json(&contact);
    check_match("L64", &json, r#""name":"Konata Izumi""#);
    check_match("L65", &json, r#""age":16"#);
    check_match("L67", &json, r#""awesome":true"#);
    check_match("L68", &json, r#""preferences":\{"shows":"anime"\}"#);
    // Rails' `to_json` writes a time with milliseconds and a `Z`: `created_at` opts in with
    // `loco_orm::rails_time` (the record dump itself is unchanged, D404).
    check_match("L66", &json, r#""created_at":"2006-08-01T00:00:00.000Z""#);
}

#[tokio::test]
async fn json_serialization__test_includes_uses_association_name() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let david = SrAuthor::query()
        .includes(SrAuthor::posts)
        .find(Id::new(1))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let json = Serializable::<_, SrAuthor>::of(&david)
        .include(SrAuthor::posts, Spec::new())
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L182", &json, r#""posts":\["#);
    check_match("L184", &json, r#""id":1"#);
    check_match("L185", &json, r#""name":"David""#);
    check_match("L187", &json, r#""author_id":1"#);
    check_match("L188", &json, r#""title":"Welcome to the weblog""#);
    check_match("L189", &json, r#""body":"Such a lovely day""#);
    check_match("L191", &json, r#""title":"So I was thinking""#);
    check_match("L192", &json, r#""body":"Like I hopefully always am""#);
}

/// `to_json(only: :id, include: :posts)`: the author's `only` does not filter the included posts.
#[tokio::test]
async fn json_serialization__test_includes_doesnt_merge_opts_from_base() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let david = SrAuthor::query()
        .includes(SrAuthor::posts)
        .find(Id::new(1))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let json = Serializable::<_, SrAuthor>::of(&david)
        .only(SrAuthor::id)
        .include(SrAuthor::posts, Spec::new())
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L247", &json, r#""title":"Welcome to the weblog""#);
}

// ---- coders/json_test.rb --------------------------------------------------------------------
// `ActiveRecord::Coders::JSON` is `JsonText`, the codec of a `text` column. A `Json<T>` column, the typed counterpart,
// must answer the same.

/// `coder.load(nil)`: a NULL JSON column reads as nil.
#[tokio::test]
async fn coders__json__test_returns_nil_if_nil_given() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = AdminUser::new()
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let user = AdminUser::find(user.id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let loaded = <loco_orm::JsonText as loco_orm::Codec>::load(None);
    check("L15", &loaded.unwrap_or_else(|e| panic!("load: {e}")));
    check("L15#0", &user.json_options);
}

/// `coder.dump({ "k" => "<>&" })`: the stored text is `{"k":"<>&"}`, with no HTML escaping.
#[tokio::test]
async fn coders__json__test_dump_does_not_html_escape() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let coded = serde_json::json!({ "k": "<>&" });
    check(
        "L25",
        &<loco_orm::JsonText as loco_orm::Codec>::dump(&coded),
    );
    let _created = AdminUser::new()
        .set(
            AdminUser::json_options,
            Json(serde_json::json!({ "k": "<>&" })),
        )
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let stored =
        loco_orm::raw::query::<(String,)>("SELECT CAST(json_options AS TEXT) FROM admin_users")
            .all()
            .on(&tx)
            .await
            .unwrap_or_else(|e| panic!("raw: {e}"));
    // PostgreSQL prints a stored document with a space after each `:`; the compact text is the dump.
    check(
        "L25#0",
        &stored
            .into_iter()
            .next()
            .map(|r| r.0.replace("\": ", "\":")),
    );
}

// ---- serializable_hash: `only:` / `except:` / `include:` (D396) ---------------------------------
// `Serializable` (loco-orm) prunes the serde output with typed columns and relations; the ordered
// text is what Rails' `to_json(only:, except:, include:)` writes.

/// `@contact` of `JsonSerializationTest#setup`.
fn konata() -> BmcContact {
    BmcContact {
        name: Some("Konata Izumi".to_owned()),
        age: Some(16),
        avatar: Some(b"binarydata".to_vec()),
        created_at: Some(at_2006_08_01()),
        awesome: Some(true),
        preferences: Some(Json(serde_json::json!({ "shows": "anime" }))),
        ..blank_contact()
    }
}

/// `@contact_attributes` of `SerializationTest#setup`.
fn aaron() -> BmcContact {
    BmcContact {
        name: Some("aaron stack".to_owned()),
        age: Some(25),
        avatar: Some(b"binarydata".to_vec()),
        created_at: Some(at_2006_08_01()),
        awesome: Some(false),
        preferences: Some(Json(serde_json::json!({ "gem": "<strong>ruby</strong>" }))),
        ..blank_contact()
    }
}

fn regex_escape(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if "\\.+*?()|[]{}^$".contains(c) {
                vec!['\\', c]
            } else {
                vec![c]
            }
        })
        .collect()
}

fn read_back(json: &str) -> serde_json::Value {
    serde_json::from_str(json).unwrap_or_else(|e| panic!("from_json: {e}"))
}

/// `Contact.new.from_json(json)`.
fn contact_from(json: &str) -> BmcContact {
    loco_orm::serializable::from_json(json, false).unwrap_or_else(|e| panic!("from_json: {e}"))
}

const TIME_JSON: &str = r#""created_at":"2006-08-01T00:00:00\.000Z""#;

#[tokio::test]
async fn serialization__test_serialize_should_allow_attribute_only_filtering() {
    let cx = Cx::new(SER_FIXTURES).await;
    let _tx = cx.tx().await;
    let json = Serializable::new(&aaron())
        .only(BmcContact::age)
        .only(BmcContact::name)
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    let contact = contact_from(&json);
    check("L45", &contact.name);
    check("L46", &contact.avatar.map(|bytes| bytes.len()));
}

#[tokio::test]
async fn serialization__test_serialize_should_allow_attribute_except_filtering() {
    let cx = Cx::new(SER_FIXTURES).await;
    let _tx = cx.tx().await;
    let json = Serializable::new(&aaron())
        .except(BmcContact::age)
        .except(BmcContact::name)
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    let contact = contact_from(&json);
    check("L54", &contact.name);
    check("L55", &contact.age);
    check("L56", &contact.awesome);
}

#[tokio::test]
async fn json_serialization__test_should_allow_attribute_filtering_with_only() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let json = Serializable::new(&konata())
        .only(BmcContact::name)
        .only(BmcContact::age)
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L74", &json, r#""name":"Konata Izumi""#);
    check_match("L75", &json, r#""age":16"#);
    check_match("L76", &json, r#""awesome":true"#);
    check_match("L77", &json, TIME_JSON);
    check_match("L78", &json, r#""preferences":\{"shows":"anime"\}"#);
}

#[tokio::test]
async fn json_serialization__test_should_allow_attribute_filtering_with_except() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let json = Serializable::new(&konata())
        .except(BmcContact::name)
        .except(BmcContact::age)
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L84", &json, r#""name":"Konata Izumi""#);
    check_match("L85", &json, r#""age":16"#);
    check_match("L86", &json, r#""awesome":true"#);
    check_match("L88", &json, r#""preferences":\{"shows":"anime"\}"#);
    // Rails' `to_json` writes a time with milliseconds and a `Z`: `created_at` opts in with
    // `loco_orm::rails_time` (the record dump itself is unchanged, D404).
    check_match("L87", &json, TIME_JSON);
}

fn konata_sti() -> ContactSti {
    let c = konata();
    ContactSti {
        id: Id::new(0),
        name: c.name,
        age: c.age,
        avatar: c.avatar,
        created_at: c.created_at,
        awesome: c.awesome,
        preferences: c.preferences,
        alternative_id: c.alternative_id,
        type_: ContactStiKind::ContactSti,
    }
}

#[tokio::test]
async fn json_serialization__test_does_not_include_inheritance_column_from_sti() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let contact = konata_sti();
    // `assert_equal "ContactSti", @contact.type`: the column stores the class name.
    check("L140", &read_back(&to_json(&contact))["type"].as_str());
    let json = Serializable::new(&contact)
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L143", &json, r#""name":"Konata Izumi""#);
    check_match("L144", &json, "type");
    check_match("L145", &json, "ContactSti");
}

#[tokio::test]
async fn json_serialization__test_serializable_hash_with_default_except_option_and_excluding_inheritance_column_from_sti(
) {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let c = konata();
    let contact = ContactStiWithoutAge {
        id: Id::new(0),
        name: c.name,
        age: c.age,
        avatar: c.avatar,
        created_at: c.created_at,
        awesome: c.awesome,
        preferences: c.preferences,
        alternative_id: c.alternative_id,
        type_: ContactStiKind::ContactSti,
    };
    check("L150", &contact.type_.as_db());
    let json = to_json(&contact);
    check_match("L157", &json, r#""name":"Konata Izumi""#);
    check_match("L158", &json, "age");
    check_match("L159", &json, "type");
    check_match("L160", &json, "ContactSti");
}

/// `def @contact.label; "Has cheezburger"; end` then `to_json(only: :name, methods: :label)`: a
/// computed key is a typed closure on the model, written after the columns and kept by `only`.
#[tokio::test]
async fn json_serialization__test_methods_are_called_on_object() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let contact = konata();
    let single = Serializable::new(&contact)
        .only(BmcContact::name)
        .method("label", |_| "Has cheezburger")
        .and_then(|s| s.to_json())
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L97", &single, r#""label":"Has cheezburger""#);
    let both = Serializable::new(&contact)
        .only(BmcContact::name)
        .method("label", |_| "Has cheezburger")
        .and_then(|s| s.method("favorite_quote", |_| "Constraints are liberating"))
        .and_then(|s| s.to_json())
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L101", &both, r#""label":"Has cheezburger""#);
    check_match(
        "L102",
        &both,
        r#""favorite_quote":"Constraints are liberating""#,
    );
}

/// `def serializable_hash(options = nil); super(..); end`: the model writes itself through a view with its own options, so
/// serializing it takes none. `derive` with `remote = "Self"` gives the plain form of the columns, which the view narrows.
macro_rules! default_options {
    ($name:ident, |$view:ident| $narrowed:expr) => {
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                struct Columns<'a>(&'a $name);
                impl serde::Serialize for Columns<'_> {
                    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                        $name::serialize(self.0, s)
                    }
                }
                let columns = Columns(self);
                let $view = Serializable::<_, $name>::of(&columns);
                $narrowed.serialize(s)
            }
        }
    };
}

/// `Contact` with default options of its own.
macro_rules! contact_with_options {
    ($name:ident, |$view:ident| $narrowed:expr) => {
        #[derive(serde::Serialize)]
        #[serde(remote = "Self")]
        #[model(table_name = "contacts")]
        pub struct $name {
            pub id: Id<$name>,
            pub name: Option<String>,
            pub age: Option<i32>,
            pub avatar: Option<Vec<u8>>,
            #[timestamp(none)]
            #[serde(serialize_with = "loco_orm::rails_time::serialize_opt")]
            pub created_at: Option<NaiveDateTime>,
            pub awesome: Option<bool>,
            #[serde(serialize_with = "root_json")]
            pub preferences: Option<Json<serde_json::Value>>,
            pub alternative_id: Option<i64>,
        }

        default_options!($name, |$view| $narrowed);

        impl From<BmcContact> for $name {
            fn from(c: BmcContact) -> Self {
                Self {
                    id: Id::new(0),
                    name: c.name,
                    age: c.age,
                    avatar: c.avatar,
                    created_at: c.created_at,
                    awesome: c.awesome,
                    preferences: c.preferences,
                    alternative_id: c.alternative_id,
                }
            }
        }
    };
}

contact_with_options!(ContactNameOnly, |view| view.only(ContactNameOnly::name));
contact_with_options!(ContactWithoutAge, |view| view
    .except(ContactWithoutAge::age));

/// `ContactSti` with `super({ except: %w(age) }.merge!(options))`.
#[derive(serde::Serialize)]
#[serde(remote = "Self")]
#[model(table_name = "contacts", sti(column = type_, kinds = [ContactStiKind::ContactSti]))]
pub struct ContactStiWithoutAge {
    pub id: Id<ContactStiWithoutAge>,
    pub name: Option<String>,
    pub age: Option<i32>,
    pub avatar: Option<Vec<u8>>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    pub awesome: Option<bool>,
    #[serde(serialize_with = "root_json")]
    pub preferences: Option<Json<serde_json::Value>>,
    pub alternative_id: Option<i64>,
    #[column(name = "type")]
    #[serde(rename = "type")]
    pub type_: ContactStiKind,
}

default_options!(ContactStiWithoutAge, |view| view
    .except(ContactStiWithoutAge::age));

/// `serializable_hash` overridden to call `super({ only: %w(name) }.freeze)`. A view takes its options by value and has none
/// that could be frozen, so this is the default `only` of the next test.
#[tokio::test]
async fn json_serialization__test_uses_serializable_hash_with_frozen_hash() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let json = to_json(&ContactNameOnly::from(konata()));
    check_match("L111", &json, r#""name":"Konata Izumi""#);
    check_match("L112", &json, "awesome");
    check_match("L113", &json, "age");
}

/// `serializable_hash` overridden to apply `only: %w(name)` by default.
#[tokio::test]
async fn json_serialization__test_uses_serializable_hash_with_only_option() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let json = to_json(&ContactNameOnly::from(konata()));
    check_match("L122", &json, r#""name":"Konata Izumi""#);
    check_match("L123", &json, "awesome");
    check_match("L124", &json, "age");
}

/// `serializable_hash` overridden to apply `except: %w(age)` by default.
#[tokio::test]
async fn json_serialization__test_uses_serializable_hash_with_except_option() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let json = to_json(&ContactWithoutAge::from(konata()));
    check_match("L133", &json, r#""name":"Konata Izumi""#);
    check_match("L134", &json, r#""awesome":true"#);
    check_match("L135", &json, "age");
}

/// A frozen options hash is not modified: `serializable_hash` borrows the view, so a second call has the same options.
#[tokio::test]
async fn json_serialization__test_serializable_hash_should_not_modify_options_in_argument() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let contact = konata();
    let view = Serializable::new(&contact).only(BmcContact::name);
    for _ in 0..2 {
        let hash = view
            .serializable_hash()
            .unwrap_or_else(|e| panic!("serializable_hash: {e}"));
        check("L165#0", &serde_json::Value::Object(hash));
    }
}

#[tokio::test]
async fn json_serialization__test_includes_uses_association_name_and_applies_attribute_filters() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let david = SrAuthor::query()
        .includes(SrAuthor::posts)
        .find(Id::new(1))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let json = Serializable::<_, SrAuthor>::of(&david)
        .include(SrAuthor::posts, Spec::new().only(SrPost::title))
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L198", &json, r#""name":"David""#);
    check_match("L199", &json, r#""posts":\["#);
    check_match("L201", &json, r#""title":"Welcome to the weblog""#);
    check_match("L202", &json, r#""body":"Such a lovely day""#);
    check_match("L204", &json, r#""title":"So I was thinking""#);
    check_match("L205", &json, r#""body":"Like I hopefully always am""#);
}

#[tokio::test]
async fn json_serialization__test_includes_fetches_second_level_associations() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let david = SrAuthor::query()
        .includes(SrAuthor::posts.includes(SrPost::comments))
        .find(Id::new(1))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let json = Serializable::<_, SrAuthor>::of(&david)
        .include(
            SrAuthor::posts,
            Spec::new().include(SrPost::comments, Spec::new().only(SrComment::body)),
        )
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L211", &json, r#""name":"David""#);
    check_match("L212", &json, r#""posts":\["#);
    check_match("L214", &json, r#""comments":\["#);
    check_match(
        "L215",
        &json,
        r#"\{"body":"Thank you again for the welcome"\}"#,
    );
    check_match("L216", &json, r#"\{"body":"Don't think too hard"\}"#);
    check_match("L217", &json, r#""post_id":"#);
}

#[tokio::test]
async fn json_serialization__test_includes_fetches_nth_level_associations() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let david = SrAuthor::query()
        .includes(SrAuthor::posts.includes(SrPost::taggings.includes(SrTagging::tag)))
        .find(Id::new(1))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let json = Serializable::<_, SrAuthor>::of(&david)
        .include(
            SrAuthor::posts,
            Spec::new().include(
                SrPost::taggings,
                Spec::new().include(SrTagging::tag, Spec::new().only(SrTag::name)),
            ),
        )
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    check_match("L234", &json, r#""name":"David""#);
    check_match("L235", &json, r#""posts":\["#);
    check_match("L237", &json, r#""taggings":\["#);
    check_match("L238", &json, r#""tag":\{"name":"General"\}"#);
}

/// `[@david, @mary]` read plain.
async fn david_and_mary(tx: &impl Executor) -> Vec<SrAuthor> {
    let mut out = Vec::new();
    for id in [1, 2] {
        out.push(
            SrAuthor::find(Id::new(id))
                .on(tx)
                .await
                .unwrap_or_else(|e| panic!("find: {e}")),
        );
    }
    out
}

#[tokio::test]
async fn json_serialization__test_should_allow_only_option_for_list_of_authors() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let authors = david_and_mary(&tx).await;
    let json = to_json_list(
        &authors,
        &Spec::<SrAuthor>::new().only(SrAuthor::name),
        None,
    )
    .unwrap_or_else(|e| panic!("to_json: {e}"));
    check("L262", &json);
}

#[tokio::test]
async fn json_serialization__test_should_allow_except_option_for_list_of_authors() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let authors = david_and_mary(&tx).await;
    let spec = Spec::<SrAuthor>::new()
        .except(SrAuthor::name)
        .except(SrAuthor::author_address_id)
        .except(SrAuthor::author_address_extra_id)
        .except(SrAuthor::organization_id)
        .except(SrAuthor::owned_essay_id)
        .except(SrAuthor::published_author_id);
    let json = to_json_list(&authors, &spec, None).unwrap_or_else(|e| panic!("to_json: {e}"));
    check("L273", &json);
}

#[tokio::test]
async fn json_serialization__test_should_allow_includes_for_list_of_authors() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let authors = SrAuthor::query()
        .includes(SrAuthor::posts)
        .filter(SrAuthor::id.in_list(vec![Id::new(1), Id::new(2)]))
        .order(SrAuthor::id)
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("all: {e}"));
    let spec = Spec::<SrAuthor>::new()
        .only(SrAuthor::name)
        .include(SrAuthor::posts, Spec::new().only(SrPost::id));
    let json = to_json_list(&authors, &spec, None).unwrap_or_else(|e| panic!("to_json: {e}"));
    for fragment in [
        r#""name":"David""#,
        r#""posts":["#,
        r#"{"id":1}"#,
        r#"{"id":2}"#,
        r#"{"id":4}"#,
        r#"{"id":5}"#,
        r#"{"id":6}"#,
        r#""name":"Mary""#,
        r#""posts":["#,
        r#"{"id":7}"#,
        r#"{"id":9}"#,
    ] {
        check_match("L288", &json, &regex_escape(fragment));
    }
}

/// `ActiveSupport::JSON.encode({ 1 => @david, 2 => @mary }, only: [1, :name])`: the option names a key of the map and a
/// column. The map of views is encoded whole; its own keys are an iterator filter, the columns are the views'.
#[tokio::test]
async fn json_serialization__test_should_allow_options_for_hash_of_authors() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let authors: std::collections::BTreeMap<i32, SrAuthor> =
        (1..).zip(david_and_mary(&tx).await).collect();
    let views: std::collections::BTreeMap<i32, _> = authors
        .iter()
        .filter(|(key, _)| **key == 1)
        .map(|(key, author)| {
            let view = Serializable::new(author).only(SrAuthor::name);
            (*key, view.root("author"))
        })
        .collect();
    check("L298", &to_json(&views));
}

#[tokio::test]
async fn json_serialization__test_should_be_able_to_encode_relation() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let authors = SrAuthor::filter(SrAuthor::id.in_list(vec![Id::new(1), Id::new(2)]))
        .order(SrAuthor::id)
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("all: {e}"));
    let json = to_json_list(
        &authors,
        &Spec::<SrAuthor>::new().only(SrAuthor::name),
        Some("author"),
    )
    .unwrap_or_else(|e| panic!("to_json: {e}"));
    check("L307", &json);
}

// ---- json_shared_test_cases.rb ----------------------------------------------------------------
// Rails runs this shared module inside the adapters' `json_test.rb` classes against a
// `json_data_type` table its setup creates (`payload` default `{}`, `with_defaults` default
// `{"list":[]}`, `settings`; PostgreSQL adds `objects`). Each port creates the table on the scratch
// database. A `Json<Value>` column is `json` text on SQLite and `jsonb` on PostgreSQL.
use loco_orm_conformance::mig::Mig;

type Doc = Option<Json<serde_json::Value>>;

#[allow(
    clippy::unnecessary_wraps,
    reason = "the signature mirrors the shape the port's call sites expect; test code"
)]
const fn doc(v: serde_json::Value) -> Doc {
    Some(Json(v))
}

#[allow(
    clippy::single_option_map,
    reason = "helper named after the Rails method it ports; test code"
)]
fn value(d: Doc) -> Option<serde_json::Value> {
    d.map(|j| j.0)
}

async fn table() -> Mig {
    let m = Mig::new().await;
    let ddl = if Dialect::current() == Dialect::Sqlite {
        "CREATE TABLE json_data_type (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, \
         payload json DEFAULT '{}', with_defaults json DEFAULT '{\"list\":[]}', settings json)"
    } else {
        "CREATE TABLE json_data_type (id bigserial PRIMARY KEY, payload jsonb DEFAULT '{}', \
         with_defaults jsonb DEFAULT '{\"list\":[]}', settings jsonb, objects jsonb[])"
    };
    m.execute(ddl)
        .await
        .unwrap_or_else(|e| panic!("create table: {e}"));
    m
}

/// `JsonAttributeTest#setup`: `json_data_type` with string `payload` / `settings`, on either database.
async fn text_table() -> Mig {
    let m = Mig::new().await;
    let ddl = if Dialect::current() == Dialect::Sqlite {
        "CREATE TABLE json_data_type (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, \
         payload varchar, settings varchar)"
    } else {
        "CREATE TABLE json_data_type (id bigserial PRIMARY KEY, payload varchar, settings varchar)"
    };
    m.execute(ddl)
        .await
        .unwrap_or_else(|e| panic!("create table: {e}"));
    m
}

/// `insert into json_data_type (payload) VALUES ('<text>')`.
async fn insert_text(m: &Mig, text: &str) {
    m.execute(&format!(
        "insert into json_data_type (payload) VALUES ('{text}')"
    ))
    .await
    .unwrap_or_else(|e| panic!("insert: {e}"));
}

/// `klass.first`.
async fn first(m: &Mig) -> BmcJsonDataType {
    BmcJsonDataType::query()
        .order(BmcJsonDataType::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("first: {e}"))
        .unwrap_or_else(|| panic!("no row"))
}

async fn create(m: &Mig, payload: Doc) -> BmcJsonDataType {
    BmcJsonDataType::new()
        .set(BmcJsonDataType::payload, payload)
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"))
}

async fn reload(m: &Mig, r: &BmcJsonDataType) -> BmcJsonDataType {
    BmcJsonDataType::find(r.id)
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("find: {e}"))
}

/// `klass.columns_hash["payload"]` is of the JSON type the database gives it, and the type of the attribute (the field's,
/// `Json<Value>`) is not binary.
#[tokio::test]
async fn json_shared_test_cases__test_column() {
    let m = table().await;
    let column = m.db().schema().column("json_data_type", "payload").await;
    let column = column.unwrap().unwrap();
    check(
        "L26",
        &loco_orm_conformance::mig::Sym::new(&column.rails_type()),
    );
    check_match("L289", column.rails_sql_type(), r"\Ajson");
    let payload = BmcJsonDataType::COLUMNS
        .iter()
        .find(|c| c.name == "payload")
        .unwrap();
    check("L30", &(payload.logical != LogicalType::Bytes));
}

/// A `Json<Value>` column added by `change_table`; its type is what the database reports.
#[tokio::test]
async fn json_shared_test_cases__test_change_table_supports_json() {
    let mut m = table().await;
    m.apply(|s| {
        s.change_table("json_data_type", |t| {
            t.jsonb("users").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let column = m.catalog().column("json_data_type", "users").await;
    let sql_type = column.map(|c| c.sql_type).unwrap_or_default();
    let ty = sql_type
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("");
    check("L39", &loco_orm_conformance::mig::Sym::new(ty));
    check_match("L289", &sql_type, r"\Ajson");
}

/// `klass.type_for_attribute("payload").deserialize(text)`, with the attribute type of `attribute :payload, :json`.
#[tokio::test]
async fn json_shared_test_cases__test_type_cast_json() {
    let _cx = Cx::new(&[]).await;
    let ty = Typed::<JsonAttr>::new();
    let deserialize = |text: &str| match ty.deserialize(AttributeInput::from(text)) {
        Ok(AttributeInput::Json(document)) => document,
        other => panic!("deserialize {text}: {other:?}"),
    };
    let data = r#"{"a_key":"a_value"}"#;
    check("L61", &deserialize(data));
    check("L62", &deserialize(data));
    check("L64", &deserialize("{}"));
    check("L65", &deserialize(r#"{"key": null}"#));
    check("L66", &deserialize(r#"{"c":"}", "\"a\"":"b \"a b"}"#));
}

#[tokio::test]
async fn json_shared_test_cases__test_rewrite() {
    let m = table().await;
    insert_text(&m, r#"{"k":"v"}"#).await;
    let x = first(&m).await;
    let saved = x
        .change()
        .set(
            BmcJsonDataType::payload,
            doc(serde_json::json!({ "\"a'": "b" })),
        )
        .update()
        .on(m.db())
        .await;
    check("L73", &saved.map(|_| true));
}

#[tokio::test]
async fn json_shared_test_cases__test_select() {
    let m = table().await;
    insert_text(&m, r#"{"k":"v"}"#).await;
    check("L79", &value(first(&m).await.payload));
}

#[tokio::test]
async fn json_shared_test_cases__test_select_multikey() {
    let m = table().await;
    insert_text(&m, r#"{"k1":"v1", "k2":"v2", "k3":[1,2,3]}"#).await;
    check("L85", &value(first(&m).await.payload));
}

/// The JSON literal `null` is a document whose value is nil: the field is `Some(Json(Null))`, and `None` is SQL NULL.
#[tokio::test]
async fn json_shared_test_cases__test_null_json() {
    let m = table().await;
    insert_text(&m, "null").await;
    check("L91", &value(first(&m).await.payload));
}

/// `klass.where(payload: nil).first`, as the record Rails compares (PostgreSQL's carries `objects`).
async fn nil_payload_record(m: &Mig) -> Option<serde_json::Value> {
    if Dialect::current() == Dialect::Sqlite {
        BmcJsonDataType::query()
            .filter(BmcJsonDataType::payload.is_null())
            .order(BmcJsonDataType::id.asc())
            .first()
            .on(m.db())
            .await
            .unwrap_or_else(|e| panic!("first: {e}"))
            .map(|r| r.ser())
    } else {
        BmcJsonDataTypePg::query()
            .filter(BmcJsonDataTypePg::payload.is_null())
            .order(BmcJsonDataTypePg::id.asc())
            .first()
            .on(m.db())
            .await
            .unwrap_or_else(|e| panic!("first: {e}"))
            .map(|r| r.ser())
    }
}

#[tokio::test]
async fn json_shared_test_cases__test_select_nil_json_after_create() {
    let m = table().await;
    create(&m, None).await;
    check("L97", &nil_payload_record(&m).await);
}

#[tokio::test]
async fn json_shared_test_cases__test_select_nil_json_after_update() {
    let m = table().await;
    let json = create(&m, doc(serde_json::json!("foo"))).await;
    check("L103", &nil_payload_record(&m).await);
    json.change()
        .set(BmcJsonDataType::payload, None)
        .update()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    check("L107", &nil_payload_record(&m).await);
}

#[tokio::test]
async fn json_shared_test_cases__test_select_array_json_value() {
    let m = table().await;
    insert_text(&m, r#"["v0",{"k1":"v1"}]"#).await;
    check("L113", &value(first(&m).await.payload));
}

#[tokio::test]
async fn json_shared_test_cases__test_rewrite_array_json_value() {
    let m = table().await;
    insert_text(&m, r#"["v0",{"k1":"v1"}]"#).await;
    let x = first(&m).await;
    let saved = x
        .change()
        .set(
            BmcJsonDataType::payload,
            doc(serde_json::json!(["v1", { "k2": "v2" }, "v3"])),
        )
        .update()
        .on(m.db())
        .await;
    check("L120", &saved.map(|_| true));
}

/// `store_accessor :settings, :resolution`: the key of the `settings` document.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Resolution {
    pub resolution: Option<String>,
}

#[model(table_name = "json_data_type", wire)]
pub struct JsonStoreData {
    pub id: Id<JsonStoreData>,
    #[column(stored(resolution))]
    pub settings: Option<Json<Resolution>>,
}

impl JsonStoreData {
    const RESOLUTION: Key<Self, Resolution, Option<String>, Writes> =
        Key::new(Self::settings, |s: &Resolution| s.resolution.clone())
            .writes(|s, text| s.resolution = text);
}

/// `klass.new(resolution: text)`.
fn with_resolution(text: &str) -> loco_orm::Build<JsonStoreData> {
    JsonStoreData::new().set(JsonStoreData::RESOLUTION, Some(text.to_owned()))
}

async fn first_store(m: &Mig) -> JsonStoreData {
    JsonStoreData::query()
        .order(JsonStoreData::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("first: {e}"))
        .unwrap_or_else(|| panic!("no row"))
}

#[tokio::test]
async fn json_shared_test_cases__test_with_store_accessors() {
    let m = table().await;
    let x = with_resolution("320\u{d7}480");
    check(
        "L125",
        &x.attribute(JsonStoreData::settings).stored("resolution"),
    );
    x.create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let mut x = Tracked::new(first_store(&m).await);
    check("L129", &x.settings.stored("resolution"));
    x.set(JsonStoreData::RESOLUTION, Some("640\u{d7}1136".to_owned()));
    x.change()
        .update()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let x = first_store(&m).await;
    check("L135", &x.settings.stored("resolution"));
}

#[tokio::test]
async fn json_shared_test_cases__test_changes_in_place() {
    let m = table().await;
    let json = BmcJsonDataType::new();
    check("L157", &json.changes().is_empty());
    let json = json.set(
        BmcJsonDataType::payload,
        doc(serde_json::json!({ "one": "two" })),
    );
    check("L160", &!json.changes().is_empty());
    check("L161", &json.will_save_change_to(BmcJsonDataType::payload));
    let saved = json
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let mut json = Tracked::new(saved);
    check("L164", &!json.changed());
    json.payload.as_mut().unwrap().0["three"] = serde_json::json!("four");
    check("L167", &json.attribute_changed(BmcJsonDataType::payload));
    let saved = json
        .change()
        .update()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let json = Tracked::new(reload(&m, &saved).await);
    check("L172", &value(json.payload.clone()));
    check("L173", &!json.changed());
}

#[tokio::test]
async fn json_shared_test_cases__test_changes_in_place_ignores_key_order() {
    let m = table().await;
    let json = BmcJsonDataType::new();
    check("L178", &json.changes().is_empty());
    let json = json
        .set(
            BmcJsonDataType::payload,
            doc(serde_json::json!({ "three": "four", "one": "two" })),
        )
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let json = reload(&m, &json).await;
    let again = json.clone().change().set(
        BmcJsonDataType::payload,
        doc(serde_json::json!({ "three": "four", "one": "two" })),
    );
    check("L185", &!again.has_changes_to_save());
    let list = || serde_json::json!([{ "three": "four", "one": "two" }, { "seven": "eight", "five": "six" }]);
    let saved = json
        .change()
        .set(BmcJsonDataType::payload, doc(list()))
        .update()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let json = reload(&m, &saved).await;
    check(
        "L192",
        &!json
            .change()
            .set(BmcJsonDataType::payload, doc(list()))
            .has_changes_to_save(),
    );
}

#[tokio::test]
async fn json_shared_test_cases__test_assigning_string_literal() {
    let m = table().await;
    let json = create(&m, doc(serde_json::json!("foo"))).await;
    check("L208", &value(json.payload));
}

#[tokio::test]
async fn json_shared_test_cases__test_assigning_number() {
    let m = table().await;
    let json = create(&m, doc(serde_json::json!(1.234))).await;
    check("L213", &value(json.payload));
}

#[tokio::test]
async fn json_shared_test_cases__test_assigning_boolean() {
    let m = table().await;
    let json = create(&m, doc(serde_json::json!(true))).await;
    check("L218", &value(json.payload));
}

/// `serialize :settings, coder: MySettings`: a typed `Json<MySettings>` column. That the value is
/// a `MySettings` (`assert_instance_of`, L254) is the column's type; it has no runtime check.
#[tokio::test]
async fn json_shared_test_cases__test_json_with_serialized_attributes() {
    let m = table().await;
    let settings = |k: &str, v: &str| {
        Some(Json(BmcMySettings(
            std::iter::once((k.to_owned(), v.to_owned())).collect(),
        )))
    };
    BmcTypedJsonData::new()
        .set(BmcTypedJsonData::settings, settings("one", "two"))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let record = BmcTypedJsonData::query()
        .order(BmcTypedJsonData::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("first: {e}"))
        .unwrap_or_else(|| panic!("no row"));
    check(
        "L255",
        &record
            .settings
            .as_ref()
            .and_then(|j| serde_json::to_value(&j.0).ok()),
    );
    let saved = record
        .change()
        .set(BmcTypedJsonData::settings, settings("three", "four"))
        .update()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let again = BmcTypedJsonData::find(saved.id)
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    check(
        "L260",
        &again
            .settings
            .as_ref()
            .and_then(|j| serde_json::to_value(&j.0).ok()),
    );
}

#[tokio::test]
async fn json_shared_test_cases__test_schema_dumping() {
    let m = table().await;
    let out = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["json_data_type"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    // Rails `t.json "settings"`: PostgreSQL reflects the column as `jsonb` (`t.jsonb`), SQLite keeps `t.json`.
    check_match("L45", &out, r#"t\.jsonb?\("settings"\)"#);
}

// ---- adapters/{postgresql,sqlite3}/json_test.rb ------------------------------------------------

/// The default of the column `name` as the table declares it (`column.default`).
async fn default_text(m: &Mig, name: &str) -> Option<String> {
    let column = m.db().schema().column("json_data_type", name).await;
    let column = column.unwrap_or_else(|e| panic!("column: {e}"));
    column.and_then(|c| c.default_text().map(str::to_owned))
}

/// `json_data_type` with the column `test_default` adds.
#[model(table_name = "json_data_type")]
pub struct JsonPermissions {
    pub id: Id<JsonPermissions>,
    #[column(default)]
    pub permissions: Option<Json<serde_json::Value>>,
}

async fn permissions_default(m: &mut Mig, lines: [&str; 2]) {
    // `add_column "json_data_type", "permissions", :json, default: {...}`.
    let default = serde_json::json!({"users": "read", "posts": ["read", "write"]});
    m.apply(move |s| {
        s.add_column("json_data_type", "permissions", |c| {
            c.jsonb().default(default.clone()).null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    // `klass.column_defaults["permissions"]`, then `klass.new.permissions`.
    let default = default_text(m, "permissions").await;
    check(lines[0], &default.map(|text| read_back(&text)));
    let new = JsonPermissions::new()
        .new_record(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    check(
        lines[1],
        &new.get(JsonPermissions::permissions).map(|doc| doc.0),
    );
}

#[tokio::test]
async fn adapters__postgresql__json__test_default() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let mut m = table().await;
    permissions_default(&mut m, ["L25", "L26"]).await;
}

#[tokio::test]
async fn adapters__sqlite3__json__test_default() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let mut m = table().await;
    permissions_default(&mut m, ["L22", "L23"]).await;
}

/// `klass.new.with_defaults_before_type_cast` is the column's default as text. A new record holds the document read from it,
/// so the text is asked of the column.
#[tokio::test]
async fn adapters__postgresql__json__test_default_before_type_cast() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let m = table().await;
    let text = default_text(&m, "with_defaults").await;
    check("L30", &text.map(|text| text.replace(' ', "")));
}

/// The text is asked of the column, as in the PostgreSQL test above.
#[tokio::test]
async fn adapters__sqlite3__json__test_default_before_type_cast() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let m = table().await;
    check("L27", &default_text(&m, "with_defaults").await);
}

/// The record of `found`, and how many errors reading it reported.
async fn reported(
    found: impl std::future::IntoFuture<Output = loco_orm::Result<BmcLenientJsonData>>,
) -> (BmcLenientJsonData, usize) {
    let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = std::sync::Arc::clone(&count);
    let _subscription = loco_orm::error_reporter::subscribe(move |error, source| {
        if source == "application.active_record" && error.to_string().contains("invalid JSON") {
            seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    });
    let record = found.await.unwrap();
    (record, count.load(std::sync::atomic::Ordering::Relaxed))
}

#[tokio::test]
async fn adapters__sqlite3__json__test_invalid_json_can_be_updated() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let m = table().await;
    let model = BmcLenientJsonData::new().create().on(m.db()).await.unwrap();
    m.execute("UPDATE json_data_type SET payload = '---'")
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let (model, reports) = reported(BmcLenientJsonData::find(model.id).on(m.db())).await;
    let payload = model.payload.clone().unwrap();
    // `payload_before_type_cast`.
    check("L35", &payload.raw);
    // `assert_error_reported(JSON::ParserError) { assert_nil model.payload }`
    check("L36", &(payload.value.is_none() && reports == 1));
    let model = model
        .change()
        .set(
            BmcLenientJsonData::payload,
            LenientJson::new(serde_json::json!("no longer invalid")),
        )
        .update()
        .on(m.db())
        .await
        .unwrap();
    check("L41", &model.payload.unwrap().value.unwrap());
}

#[tokio::test]
async fn json_attribute__test_invalid_json_can_be_updated() {
    let m = text_table().await;
    let model = BmcLenientJsonData::new().create().on(m.db()).await.unwrap();
    m.execute("UPDATE json_data_type SET payload = '---'")
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let (model, reports) = reported(BmcLenientJsonData::find(model.id).on(m.db())).await;
    let payload = model.payload.clone().unwrap();
    // `assert_equal "---", model.payload_before_type_cast`
    check("L33", &payload.raw);
    // `assert_error_reported(JSON::ParserError) { assert_nil model.payload }`
    check_held(
        "L34",
        &["assert_nothing_raised"],
        payload.value.is_none() && reports == 1,
    );
    let model = model
        .change()
        .set(
            BmcLenientJsonData::payload,
            LenientJson::new(serde_json::json!("no longer invalid")),
        )
        .update()
        .on(m.db())
        .await
        .unwrap();
    check("L39", &model.payload.unwrap().value.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__json__test_noname_columns_of_different_types() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let m = table().await;
    m.execute(r#"INSERT INTO json_data_type (payload) VALUES ('{"a": {}, "b": "b"}')"#)
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    // `klass.pluck(Arel.sql("payload->'a'"), Arel.sql("payload->>'b'"))`
    let rows = BmcJsonDataType::query()
        .select((
            loco_orm::sql::raw_expr::<Json<serde_json::Value>>("payload->'a'"),
            loco_orm::sql::raw_expr::<String>("payload->>'b'"),
        ))
        .all()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("pluck: {e}"));
    let rows: Vec<_> = rows.into_iter().map(|(a, b)| (a.map(|a| a.0), b)).collect();
    check("L44", &rows);
}

/// `x = klass.new(objects: ['foo' => 'bar'])`: a `json[]` column holds an array of documents; the
/// attribute reads the same before saving, after saving and after a reload.
#[tokio::test]
async fn adapters__postgresql__json__test_deserialize_with_array() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let m = table().await;
    let objects = || vec![loco_orm::Json(serde_json::json!({"foo": "bar"}))];
    let read = |objects: &Option<Vec<loco_orm::Json<serde_json::Value>>>| {
        objects
            .as_ref()
            .map(|v| v.iter().map(|j| j.0.clone()).collect::<Vec<_>>())
    };
    let draft = BmcJsonArrayData::new().set(BmcJsonArrayData::objects, Some(objects()));
    check("L35", &read(&draft.attribute(BmcJsonArrayData::objects)));
    let saved = draft
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("save: {e}"));
    check("L37", &read(&saved.objects));
    let reloaded = BmcJsonArrayData::find(saved.id)
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check("L39", &read(&reloaded.objects));
}

/// `JsonDataTypeWithFilter`: `filter_attributes` with `:password`.
#[model(
    table_name = "json_data_type",
    filter_attributes = [AttrFilter::name_contains("password")]
)]
pub struct JsonDataTypeWithFilter {
    pub id: Id<JsonDataTypeWithFilter>,
    #[column(default)]
    pub payload: Option<Json<serde_json::Value>>,
    #[column(default)]
    pub with_defaults: Option<Json<serde_json::Value>>,
    pub settings: Option<Json<serde_json::Value>>,
}

/// `PP.pp(x)` after `x.payload[11] = "foo"`: the edited document is shown. The key of a JSON document is a string.
#[tokio::test]
async fn json_shared_test_cases__test_pretty_print() {
    let m = table().await;
    let mut x = JsonDataTypeWithFilter::new()
        .set(JsonDataTypeWithFilter::payload, doc(serde_json::json!({})))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    x.payload.as_mut().unwrap().0["11"] = serde_json::json!("foo");
    let out = x.pretty_print();
    check_passes(
        "L279",
        out.starts_with("#<JsonDataTypeWithFilter:0x")
            && out.contains("\n payload: {\"11\" => \"foo\"},\n"),
    );
}

/// `JSON.new.load("")`: a blank text reads as nil.
#[tokio::test]
async fn coders__json__test_returns_nil_if_empty_string_given() {
    let _cx = Cx::new(&[]).await;
    let loaded = loco_orm::JsonText::load(Some(""));
    check("L10", &loaded.unwrap_or_else(|e| panic!("load: {e}")));
}

/// `JSON.new(encode_options: { escape: true }).dump({ "k" => "<>&" })`: the HTML characters are `\u` escapes.
#[tokio::test]
async fn coders__json__test_dump_with_encode_options() {
    let _cx = Cx::new(&[]).await;
    check(
        "L30",
        &loco_orm::JsonEscaped::dump(&serde_json::json!({ "k": "<>&" })),
    );
}

// ---- include_root_in_json (D2622) ------------------------------------------------------------

#[allow(
    clippy::ref_option,
    reason = "call sites hand over a reference to the stored Option; test code"
)]
fn root_json<S: serde::Serializer>(
    v: &Option<Json<serde_json::Value>>,
    s: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(&v.as_ref().map(|j| &j.0), s)
}

macro_rules! contact_model {
    ($name:ident) => {
        #[derive(serde::Serialize)]
        #[model(table_name = "contacts")]
        pub struct $name {
            pub id: Id<$name>,
            pub name: Option<String>,
            pub age: Option<i32>,
            pub avatar: Option<Vec<u8>>,
            #[timestamp(none)]
            #[serde(serialize_with = "loco_orm::rails_time::serialize_opt")]
            pub created_at: Option<NaiveDateTime>,
            pub awesome: Option<bool>,
            #[serde(serialize_with = "root_json")]
            pub preferences: Option<Json<serde_json::Value>>,
        }
    };
}

contact_model!(Contact);
contact_model!(NamespacedContact);

/// `NamespacedContact.new(name: "whatever").to_json` with `include_root_in_json`: the root is the demodulized name.
#[tokio::test]
async fn json_serialization__test_should_demodulize_root_in_json() {
    let _cx = Cx::new(&[]).await;
    let contact = NamespacedContact {
        id: Id::new(0),
        name: Some("whatever".to_owned()),
        age: None,
        avatar: None,
        created_at: None,
        awesome: None,
        preferences: None,
    };
    let json = Serializable::new(&contact)
        .include_root()
        .to_json()
        .unwrap();
    check_match("L44", &json, r#"^\{"namespaced_contact":\{"#);
}

#[tokio::test]
async fn json_serialization__test_should_include_root_in_json() {
    let _cx = Cx::new(&[]).await;
    let contact = Contact {
        id: Id::new(0),
        name: Some("Konata Izumi".to_owned()),
        age: Some(16),
        avatar: Some(b"binarydata".to_vec()),
        created_at: Some(at_2006_08_01()),
        awesome: Some(true),
        preferences: Some(Json(serde_json::json!({ "shows": "anime" }))),
    };
    let json = Serializable::new(&contact)
        .include_root()
        .to_json()
        .unwrap();
    check_match("L52", &json, r#"^\{"contact":\{"#);
    check_match("L53", &json, r#""name":"Konata Izumi""#);
    check_match("L54", &json, r#""age":16"#);
    check_match("L55", &json, r#""created_at":"2006-08-01T00:00:00.000Z""#);
    check_match("L56", &json, r#""awesome":true"#);
    check_match("L57", &json, r#""preferences":\{"shows":"anime"\}"#);
}

// ---- coders/yaml_column_test.rb (D2622) ----------------------------------------------------------

/// `coder.load("--- ")`: an empty YAML document is nil.
#[tokio::test]
async fn coders__yaml_column__test_nil_is_ok() {
    let _cx = Cx::new(&[]).await;
    let loaded = <loco_orm::Yaml<Option<String>> as loco_orm::Codec>::load(Some("--- "));
    check("L40", &loaded.unwrap_or_else(|e| panic!("load: {e}")));
}

/// `coder.load("foo")`: text that is not a YAML document is the string itself.
#[tokio::test]
async fn coders__yaml_column__test_returns_string_unless_starts_with_dash() {
    let _cx = Cx::new(&[]).await;
    check(
        "L50",
        &<loco_orm::Yaml<String> as loco_orm::Codec>::load(Some("foo")).ok(),
    );
}

/// `coder.load("--- {")`: a syntax error is raised, not swallowed (`Psych::SyntaxError`, an `Error::Decode` when a model reads
/// the column).
#[tokio::test]
async fn coders__yaml_column__test_load_doesnt_swallow_yaml_exceptions() {
    use loco_orm_conformance::ar::assoc::xq::YamlTopic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    loco_orm::raw::execute("UPDATE topics SET content = '--- {' WHERE id = 1")
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L63", &YamlTopic::find(1).on(&tx).await.map(|_| true));
}

/// `to_json(include: :posts, methods: :favorite_quote)`: the computed key belongs to the author's level and is not
/// asked of the included posts (a method is a closure on one model's spec, so a post cannot be asked for it).
#[tokio::test]
async fn json_serialization__test_should_not_call_methods_on_associations_that_dont_respond() {
    let cx = Cx::new(JSON_FIXTURES).await;
    let tx = cx.tx().await;
    let david = SrAuthor::query()
        .includes(SrAuthor::posts)
        .find(Id::new(1))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let json = Serializable::<_, SrAuthor>::of(&david)
        .include(SrAuthor::posts, Spec::new())
        .computed("favorite_quote", |_| "Constraints are liberating")
        .to_json()
        .unwrap_or_else(|e| panic!("to_json: {e}"));
    unchecked(
        "L254",
        &["refute_respond_to"],
        "`computed` puts a closure on the spec, no method on a record; L256 checks the posts lack the key",
    );
    check_match(
        "L255",
        &json,
        r#""favorite_quote":"Constraints are liberating""#,
    );
    check("L256", &json.matches(r#""favorite_quote":"#).count());
}

/// `ActiveRecord::Base.include_root_in_json` is false: a record is rendered without a root unless asked.
#[tokio::test]
async fn serialization__test_include_root_in_json_is_false_by_default() {
    let _cx = Cx::new(&[]).await;
    let contact = Contact {
        id: Id::new(0),
        name: Some("Konata Izumi".to_owned()),
        age: None,
        avatar: None,
        created_at: None,
        awesome: None,
        preferences: None,
    };
    let json = Serializable::new(&contact).to_json().unwrap();
    check("L29", &json.starts_with(r#"{"contact":"#));
}

/// `klass.new(payload: { "string" => "foo", :symbol => :bar })`: a symbol is a string in the document.
#[tokio::test]
async fn json_shared_test_cases__test_cast_value_on_write() {
    let m = table().await;
    let draft = BmcJsonDataType::new().set(
        BmcJsonDataType::payload,
        doc(serde_json::json!({ "string": "foo", "symbol": "bar" })),
    );
    unchecked(
        "L50",
        &["assert_equal"],
        "the input is a Ruby Hash with a Symbol key and value; Rust has no Symbol, a document has string keys from the start",
    );
    check("L51", &value(draft.attribute(BmcJsonDataType::payload)));
    let x = draft
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check("L53", &value(reload(&m, &x).await.payload));
}

/// `x.dup.resolution`: a copy of the record holds the same `settings` document.
#[tokio::test]
async fn json_shared_test_cases__test_duplication_with_store_accessors() {
    let m = table().await;
    let resolution = |x: &loco_orm::Build<JsonStoreData>| {
        x.attribute(JsonStoreData::settings).stored("resolution")
    };
    let x = with_resolution("320\u{d7}480");
    check("L140", &resolution(&x));
    let y = x.clone();
    check("L143#0", &resolution(&y));
    // A stored record's copy holds it too.
    let x = x
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let y = JsonStoreData::new_from(&x);
    check("L143#0", &resolution(&y));
}

/// `YAML.dump(klass.new(resolution: ..))` then load: the `settings` document survives a YAML round trip.
#[tokio::test]
async fn json_shared_test_cases__test_yaml_round_trip_with_store_accessors() {
    let m = table().await;
    let x = with_resolution("320\u{d7}480")
        .unsaved(m.db())
        .await
        .unwrap_or_else(|e| panic!("new: {e}"));
    check("L148", &x.get(JsonStoreData::settings).stored("resolution"));
    let payload = RailsYaml::dump_unsaved(&x).unwrap_or_else(|e| panic!("dump: {e}"));
    let y =
        RailsYaml::load_unsaved::<JsonStoreData>(&payload).unwrap_or_else(|e| panic!("load: {e}"));
    check("L152", &y.get(JsonStoreData::settings).stored("resolution"));
}

/// `payload` holding a time: the document is the string it is written as.
#[model(table_name = "json_data_type")]
pub struct JsonTimeData {
    pub id: Id<JsonTimeData>,
    #[column(default)]
    pub payload: Option<Json<Timestamp>>,
}

/// `klass.create!(payload: Time.now.utc)`: the time read back is the one assigned, and assigning it again is no change.
#[tokio::test]
async fn json_shared_test_cases__test_changes_in_place_with_ruby_object() {
    let m = table().await;
    let time = chrono::Utc::now();
    let json = JsonTimeData::new()
        .set(JsonTimeData::payload, Json(time))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let json = JsonTimeData::find(json.id)
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    check("L200", &!json.change().has_changes_to_save());
    check(
        "L203",
        &!json
            .change()
            .set(JsonTimeData::payload, Json(time))
            .has_changes_to_save(),
    );
}

/// `YAMLColumn.new("tags", Array).load("--- foo")`: a stored document of the wrong class fails to read.
#[tokio::test]
async fn coders__yaml_column__test_type_mismatch_on_different_classes() {
    use loco_orm_conformance::ar::assoc::xg::TagsTopic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    loco_orm::raw::execute("UPDATE topics SET content = '--- foo' WHERE id = 1")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let read = TagsTopic::find(1).on(&tx).await.map(|_| true);
    check("L32", &read);
    unchecked(
        "L35",
        &["assert_equal"],
        "Rails' message names Ruby classes (\"supposed to be a Array, but was a String\") (D5057)",
    );
    let message = read.unwrap_err().to_string();
    let names_both = message.starts_with("cannot decode TagsTopic.content: ")
        && message.contains("expected a sequence");
    if !names_both {
        panic!("the error names neither the column nor the shape: {message}");
    }
}

/// `YAMLColumn.new("attr_name", SerializationTypeMismatch).load("--- ").class`: an empty document is
/// a new value of the coder's class, whatever that class is. The class is the type parameter here.
#[tokio::test]
async fn coders__yaml_column__test_returns_new_with_different_class() {
    use loco_orm::Codec;
    let _cx = Cx::new(&[]).await;
    let loaded: Result<Vec<String>, String> = loco_orm::Yaml::<Vec<String>>::load(Some("--- "));
    check_held("L45", &["assert_equal"], loaded == Ok(Vec::new()));
}

/// `serialize :payload, coder: JSON` over a `json` column: refused (`ColumnNotSerializableError`).
#[tokio::test]
async fn json_shared_test_cases__test_not_compatible_with_serialize_json() {
    let m = table().await;
    check(
        "L225",
        &m.db()
            .schema()
            .check_coded_columns::<loco_orm_conformance::ar::assoc::xg::CodedJsonPayload>()
            .await
            .map(|()| true),
    );
}

#[tokio::test]
async fn json_shared_test_cases__test_not_compatible_with_serialize_active_record_coders_json() {
    let m = table().await;
    check(
        "L234",
        &m.db()
            .schema()
            .check_coded_columns::<loco_orm_conformance::ar::assoc::xg::CodedJsonPayload>()
            .await
            .map(|()| true),
    );
}
