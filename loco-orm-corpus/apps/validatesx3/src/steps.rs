//! Validatesx3 steps V01..V09 (D2805): `allow_nil` and `allow_blank` across validators, a validator function with options, custom contexts,
//! `errors.add` forms, `strict`, `validates_associated`, `errors.delete` / `merge`, and revalidating.

use std::future::Future;
use std::pin::Pin;

use loco_orm::error::{Error as LocoError, ErrorKind, ValidationErrors};
use loco_orm::prelude::*;
use loco_orm::Graph;
use serde_json::{json, Map, Value};

use crate::schema::{Member, MemberContext, Strict, Team, Unique};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "V01" => v01, "V02" => v02, "V03" => v03, "V04" => v04, "V05" => v05, "V06" => v06, "V07" => v07, "V08" => v08, "V09" => v09, "V10" => v10, "V11" => v11 }

/// `[attribute, type]`: the kind's code, or the message of a text error (Rails' type is the text).
fn details(e: &ValidationErrors) -> Vec<Value> {
    e.details()
        .map(|(a, k, m)| json!([a, if *k == ErrorKind::Custom { m } else { k.code() }]))
        .collect()
}
fn show(r: Result<(), ValidationErrors>) -> Value {
    match r {
        Ok(()) => json!({"ok": true, "details": [], "full": []}),
        Err(e) => json!({"ok": false, "details": details(&e), "full": e.full_messages()}),
    }
}
/// A loaded record's `valid()` (Rails `valid?`, uniqueness included) as the failures it carries.
fn loaded(r: loco_orm::Result<()>) -> std::result::Result<(), ValidationErrors> {
    match r {
        Err(LocoError::Validation(e)) => Err(e),
        Err(e) => panic!("valid(): {e}"),
        Ok(()) => Ok(()),
    }
}
fn s(v: &str) -> Option<String> {
    Some(v.to_owned())
}

async fn v01(_: &Db) -> Value {
    let name = |v: Option<&str>| {
        show(
            Member::new()
                .set(Member::name, v.map(str::to_owned))
                .validate(),
        )
    };
    let role = |v: Option<&str>| {
        show(
            Member::new()
                .set(Member::role, v.map(str::to_owned))
                .validate(),
        )
    };
    let age = |v: Option<i32>| show(Member::new().set(Member::age, v).validate());
    json!({"nil": name(None), "empty": name(Some("")), "blank": name(Some(" ")), "short": name(Some("ab")), "ok": name(Some("abc")),
           "role_nil": role(None), "role_empty": role(Some("")), "age_nil": age(None), "age_zero": age(Some(0))})
}

async fn v02(_: &Db) -> Value {
    let nick = |v: Option<&str>| {
        show(
            Member::new()
                .set(Member::nick, v.map(str::to_owned))
                .validate(),
        )
    };
    let email = |v: Option<&str>| {
        show(
            Member::new()
                .set(Member::email, v.map(str::to_owned))
                .validate(),
        )
    };
    json!({"nil": nick(None), "empty": nick(Some("")), "blank": nick(Some("  ")), "short": nick(Some("ab")), "ok": nick(Some("abc")),
           "email_nil": email(None), "email_empty": email(Some("")), "email_blank": email(Some(" ")), "email_bad": email(Some("nope")), "email_ok": email(Some("a@b.c"))})
}

async fn v03(_: &Db) -> Value {
    let role = |v: Option<&str>| {
        show(
            Member::new()
                .set(Member::role, v.map(str::to_owned))
                .validate(),
        )
    };
    json!({"root": role(Some("root")), "admin": role(Some("admin")), "nil": role(None),
           "both": show(Member::new().set(Member::role, s("root")).set(Member::name, s("ab")).validate())})
}

async fn v04(_db: &Db) -> Value {
    let none = show(Member::new().validate());
    let ctx = show(Member::new().context(MemberContext::Ctx).validate());
    let other = show(Member::new().context(MemberContext::Other).validate());
    let named = show(
        Member::new()
            .set(Member::name, s("abc"))
            .context(MemberContext::Ctx)
            .validate(),
    );
    let update = show(loaded(
        Member::find(Id::new(1)).await.unwrap().valid().await,
    ));
    json!({"none": none, "ctx": ctx, "other": other, "named": named, "create": none, "array": ctx, "update": update})
}

async fn v05(_: &Db) -> Value {
    let mut e = ValidationErrors::new();
    e.add_kind(Member::name, ErrorKind::TooShort { count: 3 });
    e.add_kind(Member::name, ErrorKind::Blank);
    e.add_kind_with(Member::nick, ErrorKind::Invalid, "is odd");
    e.add_base("base", "whole thing");
    e.add(Member::age, "plain text");
    json!({"full": e.full_messages(), "details": details(&e),
           "added": [e.has_kind(Member::name, &ErrorKind::Blank), e.has_kind(Member::name, &ErrorKind::TooShort { count: 3 }), e.has_kind(Member::name, &ErrorKind::TooShort { count: 4 })],
           "of_kind": [e.has_kind(Member::name, &ErrorKind::Blank), e.has_kind(Member::nick, &ErrorKind::Invalid), e.added_message(Member::age, "plain text")],
           "messages": {"age": ["plain text"], "base": ["whole thing"], "name": e.on(Member::name).to_vec(), "nick": ["is odd"]}})
}

async fn v06(_db: &Db) -> Value {
    let try_it = |r: Result<(), ValidationErrors>| match r {
        Ok(()) => json!({"raised": null}),
        Err(e) => match e.strict_failure() {
            Some(m) => json!({"raised": "StrictValidationFailed", "message": m}),
            None => json!({"raised": null}),
        },
    };
    let name_blank = try_it(Strict::new().set(Strict::name, None::<String>).validate());
    let name_ok = try_it(Strict::new().set(Strict::name, s("x")).validate());
    let bio_long = try_it(
        Strict::new()
            .set(Strict::name, s("x"))
            .set(Strict::bio, s("toolong"))
            .validate(),
    );
    let bio_ok = try_it(
        Strict::new()
            .set(Strict::name, s("x"))
            .set(Strict::bio, s("ok"))
            .validate(),
    );
    let both = try_it(
        Strict::new()
            .set(Strict::name, None::<String>)
            .set(Strict::bio, s("toolong"))
            .validate(),
    );
    let write = |r: Result<Strict>| match r {
        Err(LocoError::StrictValidation { message, .. }) => {
            json!(["StrictValidationFailed", message])
        }
        other => json!(format!("{:?}", other.map(|_| ()))),
    };
    let save = write(
        Strict::new()
            .set(Strict::name, None::<String>)
            .create()
            .await,
    );
    let rows = Member::query().count().await.unwrap();
    json!({"name_blank": name_blank, "name_ok": name_ok, "bio_long": bio_long, "bio_ok": bio_ok, "both": both, "save": save, "create_bang": save, "rows": rows})
}

async fn v07(_db: &Db) -> Value {
    let team = |name: &str, member: &str| {
        let mut e = Graph::create(Team::new().set(Team::name, name))
            .has_many(Team::members, Member::new().set(Member::name, member))
            .validate();
        if let Err(ref mut errs) = e {
            let bad = Member::new().set(Member::name, member).validate();
            errs.associated(Team::members, [bad]);
        }
        e
    };
    let bad_child = show(team("green", "ab").map_err(|e| e));
    let ok = show(team("green", "abc"));
    let both = show(team("", "ab"));
    let loaded = show(loaded(Team::find(Id::new(1)).await.unwrap().valid().await));
    let child = Member::new()
        .set(Member::name, s("ab"))
        .validate()
        .err()
        .map(|e| e.full_messages())
        .unwrap_or_default();
    json!({"bad_child": bad_child, "ok": ok, "both": both, "loaded": loaded, "child_errors": child})
}

async fn v08(_: &Db) -> Value {
    let mut e = Member::new()
        .set(Member::name, s("ab"))
        .set(Member::role, s("x"))
        .set(Member::age, -1)
        .validate()
        .unwrap_err();
    let before = e.full_messages();
    let deleted = e.delete(Member::role);
    let after = e.full_messages();
    // `valid?` again: the errors are recomputed, not added to.
    let mut e = Member::new()
        .set(Member::name, s("abc"))
        .set(Member::role, s("x"))
        .set(Member::age, -1)
        .validate()
        .unwrap_err();
    let again = show(Err(e.clone()));
    let other = Member::new()
        .set(Member::nick, s("ab"))
        .validate()
        .unwrap_err();
    e.merge(&other);
    let merged = e.full_messages();
    let cleared = ValidationErrors::new();
    json!({"before": before, "deleted": deleted, "after": after, "again": again, "merged": merged, "cleared": [cleared.is_empty(), cleared.len()]})
}

async fn v09(_db: &Db) -> Value {
    let first_try = Member::find(Id::new(1))
        .await
        .unwrap()
        .change()
        .set(Member::name, s("x"))
        .validate();
    let first = show(first_try);
    let saved = Member::find(Id::new(1))
        .await
        .unwrap()
        .change()
        .set(Member::name, s("x"))
        .update()
        .await
        .is_ok();
    let second = show(
        Member::find(Id::new(1))
            .await
            .unwrap()
            .change()
            .set(Member::name, s("xyz"))
            .validate(),
    );
    let stored = Member::find(Id::new(1)).await.unwrap().name;
    let update_false = Member::find(Id::new(2))
        .await
        .unwrap()
        .change()
        .set(Member::age, -5)
        .update()
        .await
        .is_ok();
    let update_ok = Member::find(Id::new(2))
        .await
        .unwrap()
        .change()
        .set(Member::age, 6)
        .update()
        .await
        .is_ok();
    let _ = Map::<String, Value>::new();
    json!({"first": first, "saved": saved, "second": second, "stored": stored, "update_false": update_false, "update_ok": update_ok})
}

async fn v10(_db: &Db) -> Value {
    let email = |v: Option<&str>| Unique::new().set(Unique::email, v.map(str::to_owned));
    let r = |q: loco_orm::Result<()>| match q {
        Ok(()) => json!({"ok": true, "details": [], "full": []}),
        Err(LocoError::Validation(e)) => {
            json!({"ok": false, "details": details(&e), "full": e.full_messages()})
        }
        Err(other) => json!({"ok": false, "error": other.label()}),
    };
    json!({"dup": r(email(Some("a@x.io")).validate_with().await), "nil": r(email(None).validate_with().await),
           "empty": r(email(Some("")).validate_with().await), "blank": r(email(Some(" ")).validate_with().await),
           "fresh": r(email(Some("z@x.io")).validate_with().await),
           "self": show(loaded(Unique::find(Id::new(1)).await.unwrap().valid().await))})
}

async fn v11(_: &Db) -> Value {
    json!({
        "named_short": show(Unique::new().set(Unique::name, s("n")).set(Unique::bio, s("ab")).validate()),
        "named_blank": show(Unique::new().set(Unique::name, s("n")).set(Unique::bio, s(" ")).validate()),
        "unnamed_short": show(Unique::new().set(Unique::bio, s("ab")).validate()),
        "role_root_named": show(Unique::new().set(Unique::name, s("n")).set(Unique::role, s("root")).validate()),
        "role_root_unnamed": show(Unique::new().set(Unique::role, s("root")).validate()),
        "role_nil": show(Unique::new().set(Unique::name, s("n")).set(Unique::role, None::<String>).validate()),
    })
}
