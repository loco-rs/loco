//! I18nerr steps I01..I18 (D2800): what a person reads for a failed write under translations, as Rails' I18n gives it.
//! Every step builds its own `Messages` (Rails: `I18n.backend.store_translations`) and prints the full messages and
//! `[attribute, message]` pairs of each record.

use std::future::Future;
use std::pin::Pin;

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::locale::Locales;
use loco_orm::messages::Messages;
use loco_orm::prelude::*;
use loco_orm::{Graph, Model};
use serde_json::{json, Value};

use crate::schema::{Comment, FeaturedPost, Memo, Post};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),* $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin(async move { $f(db).await }))),*];
    };
}

steps! {
    "I01" => i01, "I02" => i02, "I03" => i03, "I04" => i04, "I05" => i05, "I06" => i06, "I07" => i07, "I08" => i08,
    "I09" => i09, "I10" => i10, "I11" => i11, "I12" => i12, "I13" => i13, "I14" => i14, "I15" => i15, "I16" => i16,
    "I17" => i17, "I18" => i18,
}

/// `{ok, full, each}` of a validation under the messages.
fn show<M: Model>(m: &Messages, r: Result<(), ValidationErrors>) -> Value {
    match r {
        Ok(()) => json!({"ok": true, "full": [], "each": []}),
        Err(e) => {
            let t = m.translate::<M>(&e);
            let each: Vec<Value> = t.details().map(|(n, _, msg)| json!([n, msg])).collect();
            json!({"ok": false, "full": m.full_messages::<M>(&t), "each": each})
        }
    }
}

fn bad() -> Result<(), ValidationErrors> {
    Post::new()
        .set(Post::title, "")
        .set(Post::qty, 0)
        .set(Post::status, "x")
        .validate()
}
fn short() -> Result<(), ValidationErrors> {
    Post::new()
        .set(Post::title, "ab")
        .set(Post::qty, 1)
        .set(Post::status, "draft")
        .validate()
}
fn long() -> Result<(), ValidationErrors> {
    Post::new()
        .set(Post::title, "abcdefghijkl")
        .set(Post::qty, 1)
        .set(Post::status, "draft")
        .validate()
}
fn comment() -> Result<(), ValidationErrors> {
    Comment::new().set(Comment::body, "").validate()
}
fn fine() -> Result<(), ValidationErrors> {
    Post::new()
        .set(Post::title, "fine")
        .set(Post::qty, 1)
        .set(Post::status, "live")
        .validate()
}
fn title_only() -> Result<(), ValidationErrors> {
    Post::new()
        .set(Post::title, "")
        .set(Post::qty, 1)
        .set(Post::status, "live")
        .validate()
}

async fn i01(_: &Db) -> Value {
    let m = Messages::new();
    json!({"blank": show::<Post>(&m, bad()), "short": show::<Post>(&m, short()), "long": show::<Post>(&m, long()),
        "ok": show::<Post>(&m, fine()), "comment": show::<Comment>(&m, comment())})
}

async fn i02(_: &Db) -> Value {
    let a = Messages::new().default_message(&ErrorKind::Blank, "must be filled in");
    let b = Messages::new()
        .default_message(&ErrorKind::Blank, "must be filled in")
        .message(&ErrorKind::Blank, "is needed");
    json!({"errors_messages": show::<Post>(&a, bad()), "activerecord_messages": show::<Post>(&b, bad())})
}

async fn i03(_: &Db) -> Value {
    let m = Messages::new()
        .model_message::<Post>(&ErrorKind::Blank, "cannot be empty")
        .model_message::<Post>(&ErrorKind::Inclusion, "is not allowed");
    json!({"post": show::<Post>(&m, bad()), "comment": show::<Comment>(&m, comment())})
}

async fn i04(_: &Db) -> Value {
    let m = Messages::new()
        .attribute_message(Post::title, &ErrorKind::Blank, "needs a title")
        .attribute_message(
            Post::title,
            &ErrorKind::TooShort { count: 0 },
            "is too brief (%{count})",
        )
        .attribute_message(
            Post::qty,
            &ErrorKind::GreaterThan {
                count: String::new(),
            },
            "must be positive",
        );
    json!({"blank": show::<Post>(&m, bad()), "short": show::<Post>(&m, short())})
}

async fn i05(_: &Db) -> Value {
    let k = ErrorKind::Blank;
    let title = |m: &Messages| -> Value {
        let e = title_only().expect_err("blank title");
        json!(m
            .translate::<Post>(&e)
            .details()
            .map(|(_, _, t)| t.to_owned())
            .collect::<Vec<_>>())
    };
    let all = Messages::new()
        .default_message(&k, "E")
        .message(&k, "A")
        .model_message::<Post>(&k, "M")
        .attribute_message(Post::title, &k, "T");
    let no_attribute = Messages::new()
        .default_message(&k, "E")
        .message(&k, "A")
        .model_message::<Post>(&k, "M");
    let no_model = Messages::new().default_message(&k, "E").message(&k, "A");
    let no_activerecord = Messages::new()
        .default_message(&k, "E")
        .global_attribute_message(Post::title, &k, "G");
    let no_attributes = Messages::new().default_message(&k, "E");
    json!({"all": title(&all), "no_attribute": title(&no_attribute), "no_model": title(&no_model),
        "no_activerecord": title(&no_activerecord), "no_attributes": title(&no_attributes), "none": title(&Messages::new())})
}

async fn i06(_: &Db) -> Value {
    let m = Messages::new()
        .attribute_name(Post::title, "Headline")
        .attribute_name(Post::qty, "Quantity");
    json!({"full": show::<Post>(&m, bad())["full"],
        "human": [m.human_attribute_name(Post::title), m.human_attribute_name(Post::qty), m.human_attribute_name(Post::status),
            m.human_attribute::<Post>("author_name", None), m.human_attribute::<Post>("title", Some("Fallback")),
            m.human_attribute::<Post>("unknown", Some("Fallback"))]})
}

async fn i07(_: &Db) -> Value {
    let m = Messages::new()
        .model_name_forms::<Post>("Article", "Articles")
        .model_name::<Comment>("Remark")
        .inherits::<FeaturedPost, Post>();
    json!({"post": [m.human_model_name::<Post>(), m.human_model_name_count::<Post>(1), m.human_model_name_count::<Post>(2),
            m.human_model_name_count::<Post>(0)],
        "comment": [m.human_model_name::<Comment>(), m.human_model_name_count::<Comment>(3)],
        "plain": m.human_model_name::<FeaturedPost>()})
}

async fn i08(_: &Db) -> Value {
    let global = Messages::new().format("%{message} (%{attribute})");
    let model = global
        .clone()
        .model_format::<Post>("%{attribute}: %{message}");
    let attribute = model.clone().attribute_format(Post::title, "!! %{message}");
    let on = |m: Messages| m.customize_full_message();
    json!({"global": show::<Post>(&global, bad())["full"], "customize_off": show::<Post>(&model, bad())["full"],
        "model": show::<Post>(&on(model), bad())["full"], "attribute": show::<Post>(&on(attribute), bad())["full"],
        "comment": show::<Comment>(&on(global), comment())["full"]})
}

async fn i09(_: &Db) -> Value {
    let m = Messages::new()
        .message(
            &ErrorKind::TooShort { count: 0 },
            "%{attribute} of %{model} needs %{count}+ (got %{value})",
        )
        .message(&ErrorKind::Inclusion, "%{value} is not a %{attribute}");
    json!({"short": show::<Post>(&m, short()), "bad": show::<Post>(&m, bad())})
}

async fn i10(_: &Db) -> Value {
    let m = Messages::new();
    json!({"string": show::<Memo>(&m, Memo::new().set(Memo::title, "").set(Memo::qty, 0).validate())})
}

async fn i11(_: &Db) -> Value {
    let m = Messages::new()
        .attribute_name(Post::title, "Headline")
        .model_name::<Post>("Article")
        .attribute_message(Post::title, &ErrorKind::Blank, "(post) empty")
        .inherits::<FeaturedPost, Post>();
    let rec = FeaturedPost::new()
        .set(FeaturedPost::title, "")
        .set(FeaturedPost::qty, 1)
        .set(FeaturedPost::status, "live")
        .validate();
    json!({"full": show::<FeaturedPost>(&m, rec),
        "human": [m.human_attribute_name(FeaturedPost::title), m.human_model_name::<FeaturedPost>()]})
}

async fn i12(_: &Db) -> Value {
    let mut e = ValidationErrors::new();
    e.add_base("base", "something is off");
    e.add_kind_named("base", ErrorKind::Invalid);
    e.add(Post::title, "custom text");
    let m = Messages::new();
    let each: Vec<Value> = e.details().map(|(n, _, msg)| json!([n, msg])).collect();
    json!({"each": each, "full": m.full_messages::<Post>(&e),
        "base": e.details().filter(|(n, _, _)| *n == "base").map(|(_, _, t)| t.to_owned()).collect::<Vec<_>>()})
}

fn de() -> Messages {
    Messages::new()
        .default_message(&ErrorKind::Blank, "darf nicht leer sein")
        .default_message(&ErrorKind::Inclusion, "ist kein gültiger Wert")
        .default_message(
            &ErrorKind::TooShort { count: 0 },
            "ist zu kurz (mindestens %{count})",
        )
        .default_message(
            &ErrorKind::GreaterThan {
                count: String::new(),
            },
            "muss größer als %{count} sein",
        )
        .format("%{attribute} %{message}")
        .attribute_name(Post::title, "Titel")
        .attribute_name(Post::status, "Zustand")
}

async fn i13(_: &Db) -> Value {
    let locales = Locales::new()
        .locale("en", Messages::new())
        .locale("de", de())
        .default_locale("en");
    let de = locales.in_locale("de").expect("de");
    let en = locales.in_locale("en").expect("en");
    json!({"de": show::<Post>(&de, bad()), "en": show::<Post>(&en, bad()), "human_de": de.human_attribute_name(Post::title)})
}

async fn i14(_: &Db) -> Value {
    let locales = Locales::new()
        .locale(
            "en",
            Messages::new().default_message(&ErrorKind::Blank, "en blank"),
        )
        .locale(
            "en-US",
            Messages::new().default_message(&ErrorKind::Inclusion, "us inclusion"),
        )
        .locale(
            "de",
            Messages::new()
                .default_message(&ErrorKind::Blank, "de leer")
                .default_message(&ErrorKind::Inclusion, "de falsch"),
        )
        .locale("de-AT", Messages::new())
        .fallback("en-US", "en")
        .fallback("de-AT", "de")
        .default_locale("en");
    let each =
        |tag: &str| show::<Post>(&locales.in_locale(tag).expect("locale"), bad())["each"].clone();
    json!({"en_us": each("en-US"), "de_at": each("de-AT")})
}

async fn i15(_: &Db) -> Value {
    let e = bad().expect_err("invalid");
    let m = Messages::new();
    let names: Vec<&str> = {
        let mut seen: Vec<&str> = Vec::new();
        for (n, _, _) in e.details() {
            if !seen.contains(&n) {
                seen.push(n);
            }
        }
        seen
    };
    let mut details = serde_json::Map::new();
    for n in &names {
        details.insert(
            (*n).to_owned(),
            json!(e
                .details()
                .filter(|(x, _, _)| x == n)
                .map(|(_, k, _)| k.code())
                .collect::<Vec<_>>()),
        );
    }
    json!({"messages_for": e.on(Post::title).to_vec(), "full_for": m.full_messages_for::<Post, _>(&e, Post::title),
        "added": [e.has_kind(Post::title, &ErrorKind::Blank), e.has_kind(Post::title, &ErrorKind::TooShort { count: 3 }),
            e.has_kind(Post::title, &ErrorKind::TooShort { count: 4 }), e.has_kind(Post::qty, &ErrorKind::Blank)],
        "where": e.kinds_on(Post::title).map(ErrorKind::code).collect::<Vec<_>>(), "details": details,
        "include": [!e.on(Post::title).is_empty(), names.contains(&"comments")], "count": [e.len(), e.len()], "keys": names})
}

async fn i16(_: &Db) -> Value {
    let m = Messages::new().attribute_message(Post::title, &ErrorKind::Blank, "needs a title");
    json!({"blank": m.generate_message(Post::title, &ErrorKind::Blank, None, None),
        "too_short": m.generate_message(Post::title, &ErrorKind::TooShort { count: 3 }, None, None),
        "other": m.generate_message(Post::qty, &ErrorKind::GreaterThan { count: "0".into() }, None, None)})
}

async fn i17(_: &Db) -> Value {
    let m = Messages::new()
        .relation_name(Post::comments, "Remarks")
        .nested_attribute_name(Post::comments, "body", "Text");
    let mut e = Graph::create(
        Post::new()
            .set(Post::title, "fine")
            .set(Post::qty, 1)
            .set(Post::status, "live"),
    )
    .has_many(Post::comments, Comment::new().set(Comment::body, ""))
    .validate()
    .expect_err("invalid child");
    // `validates_associated :comments`, declared after the autosave.
    e.associated(Post::comments, [comment()]);
    let t = m.translate_in(Post::comments, &e);
    let each: Vec<Value> = t.details().map(|(n, _, msg)| json!([n, msg])).collect();
    json!({"full": m.full_messages_in(Post::comments, &t), "each": each})
}

async fn i18(db: &Db) -> Value {
    let invalid = || {
        Post::new()
            .set(Post::title, "")
            .set(Post::qty, 0)
            .set(Post::status, "x")
    };
    let text = |m: &Messages, r: Result<Post>| match r {
        Err(Error::Validation(e)) => m.record_invalid_message_of::<Post>(&m.translate::<Post>(&e)),
        other => format!("{other:?}"),
    };
    let default = Messages::new();
    let custom = Messages::new().record_invalid("Not saved: %{errors}");
    json!({"default": text(&default, invalid().create(db).await),
        "errors_scope": text(&default, invalid().create(db).await),
        "activerecord_scope": text(&custom, invalid().create(db).await)})
}
