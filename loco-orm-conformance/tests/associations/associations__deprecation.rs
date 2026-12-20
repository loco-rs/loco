//! `associations/deprecation_test.rb` (unit Z1, D131).
//!
//! `ActiveRecord.deprecated_associations_options =` is `Db::set_deprecated_associations`; the
//! `:mode` is a `DeprecationMode`, the report goes to `Db::on_deprecated_association` (`:warn`,
//! `:notify`) or fails the statement with `Error::DeprecatedAssociation` (`:raise`). The call-site
//! location Rails appends to the message (`file:line:in ..`, `backtrace: true`) has no counterpart:
//! an async call chain has no caller frame to name. Not ported, because a typed enum or bool cannot
//! hold the value (R04): `not_a_hash`, `invalid_keys`, `invalid_mode`, `invalid_values` and the
//! `true/false` singleton of the backtrace flag.
use std::sync::{Arc, Mutex};

use loco_orm::load::RelationInfo;
use loco_orm::{AssociationUse, DeprecatedAssociations, DeprecationMode};
use loco_orm_conformance::ar::assoc::z1::*;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_match, check_relation_sql};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Sql;
use serde_json::{json, Value};

fn mode_sym(mode: DeprecationMode) -> Sym {
    Sym::new(match mode {
        DeprecationMode::Warn => "warn",
        DeprecationMode::Raise => "raise",
        DeprecationMode::Notify => "notify",
    })
}

#[tokio::test]
async fn associations__deprecation__test_valid_options_mode_only() {
    let cx = Cx::new(&[]).await;
    cx.db()
        .set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Warn));
    check("L45", &mode_sym(cx.db().deprecated_associations().mode));
    check("L46", &cx.db().deprecated_associations().backtrace);
}

#[tokio::test]
async fn associations__deprecation__test_valid_options_backtrace_only() {
    let cx = Cx::new(&[]).await;
    cx.db()
        .set_deprecated_associations(DeprecatedAssociations::default().backtrace(true));
    check("L51", &mode_sym(cx.db().deprecated_associations().mode));
    check("L52", &cx.db().deprecated_associations().backtrace);
}

#[tokio::test]
async fn associations__deprecation__test_valid_options_both() {
    let cx = Cx::new(&[]).await;
    cx.db().set_deprecated_associations(
        DeprecatedAssociations::mode(DeprecationMode::Notify).backtrace(true),
    );
    check("L60", &mode_sym(cx.db().deprecated_associations().mode));
    check("L61", &cx.db().deprecated_associations().backtrace);
}

#[tokio::test]
async fn associations__deprecation__test_valid_values() {
    let cx = Cx::new(&[]).await;
    for mode in [
        DeprecationMode::Warn,
        DeprecationMode::Raise,
        DeprecationMode::Notify,
    ] {
        cx.db()
            .set_deprecated_associations(DeprecatedAssociations::mode(mode));
        check("L90", &mode_sym(cx.db().deprecated_associations().mode));
    }
}

/// `DATS::Car.new.deprecated_tires` on a saved car: the relation is read, the use reported.
async fn read_deprecated_tires(tx: &Transaction<'_>) -> Result<Vec<Tire>> {
    let car = Car::query().order(Car::id).first().on(tx).await?.unwrap();
    car.related(Car::deprecated_tires).all().on(tx).await
}

#[tokio::test]
async fn associations__deprecation__test_report_does_not_assume_the_logger_is_present() {
    // `DATS::Car.new.deprecated_tires`: the unloaded, owner-less relation.
    let cx = Cx::new(&["cars"]).await;
    let relation = Car::new().related(Car::deprecated_tires);
    let text = relation.to_sql_inline(cx.db().dialect()).unwrap();
    let sql = Sql {
        statements: vec![text],
        binds: vec![Vec::new()],
    };
    check_relation_sql("L171", &sql);
}

#[tokio::test]
async fn associations__deprecation__test_report_raises_an_error_in_raise_mode() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    cx.db()
        .set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Raise));
    let result = read_deprecated_tires(&tx).await;
    check_err("L182", &result);
}

#[tokio::test]
async fn associations__deprecation__test_report_raises_an_error_in_raise_mode_2() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    cx.db().set_deprecated_associations(
        DeprecatedAssociations::mode(DeprecationMode::Raise).backtrace(true),
    );
    let result = read_deprecated_tires(&tx).await;
    check_err("L196", &result);
}

/// `{"__reflection": kind, "name": .., "active_record": "DATS::Model"}`.
struct Reflection(String, String, String);

impl Ser for Reflection {
    fn ser(&self) -> Value {
        json!({ "__reflection": self.0, "name": self.1, "active_record": format!("DATS::{}", self.2) })
    }
}

fn reflection(used: &AssociationUse, info: &RelationInfo) -> Reflection {
    Reflection(
        info.kind.to_owned(),
        used.association.to_owned(),
        used.model.to_owned(),
    )
}

fn notified(cx: &Cx) -> Arc<Mutex<Vec<AssociationUse>>> {
    cx.db()
        .set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Notify));
    let uses: Arc<Mutex<Vec<AssociationUse>>> = Arc::default();
    let sink = Arc::clone(&uses);
    cx.db()
        .on_deprecated_association(move |u, _| sink.lock().unwrap().push(*u));
    uses
}

#[tokio::test]
async fn associations__deprecation__test_report_publishes_an_active_support_notification_in_notify_mode(
) {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = notified(&cx);
    read_deprecated_tires(&tx).await.unwrap();
    let seen = uses.lock().unwrap().clone();
    check("L236", &seen.len());
    check(
        "L239",
        &reflection(&seen[0], &RelationInfo::describe(Car::deprecated_tires)),
    );
    // `payload[:location]` and `payload[:backtrace]` are Ruby caller frames (L243-L247).
}

#[tokio::test]
async fn associations__deprecation__test_has_many_receives_the_user_facing_reflection_in_the_payload(
) {
    let cx = Cx::new(&["authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = notified(&cx);
    let author = Author::query()
        .order(Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    author
        .related(Author::deprecated_posts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = uses.lock().unwrap().clone();
    check("L223", &seen.len());
    check(
        "L224",
        &reflection(&seen[0], &RelationInfo::describe(Author::deprecated_posts)),
    );
}

#[tokio::test]
async fn associations__deprecation__test_has_one_receives_the_user_facing_reflection_in_the_payload(
) {
    let cx = Cx::new(&["authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = notified(&cx);
    let author = Author::query()
        .order(Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    author
        .related(Author::deprecated_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let seen = uses.lock().unwrap().clone();
    check("L223", &seen.len());
    check(
        "L224",
        &reflection(&seen[0], &RelationInfo::describe(Author::deprecated_post)),
    );
}

#[tokio::test]
async fn associations__deprecation__test_belongs_to_receives_the_user_facing_reflection_in_the_payload(
) {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = Car::query()
        .order(Car::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let bulb = car
        .assoc(Car::bulb)
        .create(Bulb::new())
        .on(&tx)
        .await
        .unwrap();
    let uses = notified(&cx);
    bulb.related(Bulb::deprecated_car)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let seen = uses.lock().unwrap().clone();
    check("L223", &seen.len());
    check(
        "L224",
        &reflection(&seen[0], &RelationInfo::describe(Bulb::deprecated_car)),
    );
}

/// The recorder holds an opaque `ActiveRecord::Reflection::ThroughReflection` for the two
/// `:through` rows; only the count is compared.
#[tokio::test]
async fn associations__deprecation__test_has_many_through_receives_the_user_facing_reflection_in_the_payload(
) {
    let cx = Cx::new(&["authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = notified(&cx);
    let author = Author::query()
        .order(Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    author
        .related(Author::deprecated_has_many_through)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = uses.lock().unwrap().clone();
    check("L223", &seen.len());
    check(
        "L224",
        &Opaque("ActiveRecord::Reflection::ThroughReflection"),
    );
}

#[tokio::test]
async fn associations__deprecation__test_has_one_through_receives_the_user_facing_reflection_in_the_payload(
) {
    let cx = Cx::new(&["authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = notified(&cx);
    let author = Author::query()
        .order(Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    author
        .related(Author::deprecated_has_one_through)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let seen = uses.lock().unwrap().clone();
    check("L223", &seen.len());
    check(
        "L224",
        &Opaque("ActiveRecord::Reflection::ThroughReflection"),
    );
}

struct Opaque(&'static str);

impl Ser for Opaque {
    fn ser(&self) -> Value {
        json!({ "__opaque": self.0 })
    }
}

#[tokio::test]
async fn associations__deprecation__test_habtm_receives_the_user_facing_reflection_in_the_payload()
{
    let cx = Cx::new(&["categories"]).await;
    let tx = cx.tx().await;
    let uses = notified(&cx);
    let category = Category::query()
        .order(Category::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let Some(category) = category else {
        // No `categories` fixture rows: build one.
        let made = Category::new()
            .set(Category::name, "c".to_owned())
            .create()
            .on(&tx)
            .await
            .unwrap();
        made.related(Category::deprecated_posts)
            .all()
            .on(&tx)
            .await
            .unwrap();
        let seen = uses.lock().unwrap().clone();
        check("L223", &seen.len());
        check(
            "L224",
            &reflection(
                &seen[0],
                &RelationInfo::describe(Category::deprecated_posts),
            ),
        );
        return;
    };
    category
        .related(Category::deprecated_posts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = uses.lock().unwrap().clone();
    check("L223", &seen.len());
    check(
        "L224",
        &reflection(
            &seen[0],
            &RelationInfo::describe(Category::deprecated_posts),
        ),
    );
}

/// `:warn` mode with a logger (`Db::on_deprecated_association` stands for the logger): the messages the report
/// wrote for `DATS::Car.new.deprecated_tires`.
async fn warned(cx: &Cx, backtrace: bool) -> Vec<String> {
    let config = DeprecatedAssociations::mode(DeprecationMode::Warn);
    cx.db().set_deprecated_associations(if backtrace {
        config.backtrace(true)
    } else {
        config
    });
    let messages: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = Arc::clone(&messages);
    cx.db()
        .on_deprecated_association(move |_, message| sink.lock().unwrap().push(message.to_owned()));
    let tx = cx.tx().await;
    read_deprecated_tires(&tx).await.unwrap();

    messages.lock().unwrap().clone()
}

const WARNING: &str = r"The association (DATS::)?Car#deprecated_tires is deprecated, the method deprecated_tires was invoked";

#[tokio::test]
async fn associations__deprecation__test_report_warns_in_warn_mode() {
    let cx = Cx::new(&["cars"]).await;
    let messages = warned(&cx, false).await;
    // the call-site `(file:line:in ..` that follows is a Ruby caller frame
    check_match("L38", &messages[0], WARNING);
}

#[tokio::test]
async fn associations__deprecation__test_report_warns_in_warn_mode_2() {
    let cx = Cx::new(&["cars"]).await;
    // `backtrace: true`: the message, then the caller's frames (`\tfile:line:in ..`, L152: Ruby frames).
    let messages = warned(&cx, true).await;
    check_match("L38", &messages[0], WARNING);
}
