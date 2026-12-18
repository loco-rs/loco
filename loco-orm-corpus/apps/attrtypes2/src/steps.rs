//! Attrtypes2 steps B01..B12 (D2803): the built-in attribute types Rails names, `:decimal` with precision and scale, `:boolean`, `:date`, `:json`:
//! what each input casts to, what the column stores, where, dirty tracking, defaults.

use std::future::Future;
use std::pin::Pin;

use loco_orm::cast::{BooleanAttr, DateAttr, DecimalAttr, JsonAttr};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use rust_decimal::Decimal;
use serde_json::{json, Map, Value};

use crate::schema::{Fresh, Thing};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "B01" => b01, "B02" => b02, "B03" => b03, "B04" => b04, "B05" => b05, "B06" => b06,
    "B07" => b07, "B08" => b08, "B09" => b09, "B10" => b10, "B11" => b11, "B12" => b12,
}

type D = DecimalAttr<5, 2>;

fn dec(v: &Option<Decimal>) -> Value {
    json!(v
        .as_ref()
        .and_then(rust_decimal::prelude::ToPrimitive::to_f64))
}
fn dd(v: Decimal) -> Value {
    dec(&Some(v))
}
fn cast<T: AttributeType>(i: impl Into<AttributeInput>) -> Option<Attr<T>> {
    Attr::<T>::cast(i).unwrap()
}
fn ymd(y: i32, m: u32, d: u32) -> Date {
    Date::from_ymd_opt(y, m, d).unwrap()
}
fn iso(d: Option<Date>) -> Value {
    json!(d.map(|d| d.to_string()))
}
async fn thing(db: &Db, id: i64) -> Thing {
    Thing::find(Id::new(id), db).await.unwrap()
}
async fn ids(db: &Db, q: Query<Thing>) -> Vec<i64> {
    q.order(Thing::id)
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect()
}
/// The stored `[price, flag, born, cfg]`, numbers as numbers.
async fn raw_row(db: &Db, id: i64) -> Value {
    let a = raw::query::<(Option<String>, Option<i64>, Option<String>, Option<String>)>(&format!(
        "SELECT CAST(price AS TEXT), CAST(flag AS INTEGER), CAST(born AS TEXT), CAST(cfg AS TEXT) FROM things WHERE id = {id}"
    ))
    .all(db)
    .await
    .unwrap();
    let r = &a[0];
    json!([
        r.0.as_ref().and_then(|t| t.parse::<f64>().ok()),
        r.1.map(|b| b != 0),
        r.2,
        r.3
    ])
}

async fn b01(_: &Db) -> Value {
    let mut out = Map::new();
    let mut put = |k: &str, i: AttributeInput| {
        out.insert(k.to_owned(), dec(&cast::<D>(i).map(|a| a.0)));
    };
    put("int", 7i64.into());
    put("str", "12.345".into());
    put("str_up", "12.355".into());
    put("neg", "-1.005".into());
    put("float", 1.005f64.into());
    put("float_long", 123.456_789f64.into());
    put("exp", "1e2".into());
    put("text", "abc".into());
    put("blank", "".into());
    put("nil", AttributeInput::Nil);
    put("big", Decimal::from_str_exact("1234.5678").unwrap().into());
    put("comma", "1,5".into());
    put("underscore", "1_000.5".into());
    put("int_big", 123_456i64.into());
    Value::Object(out)
}

async fn b02(db: &Db) -> Value {
    let t = Thing::new()
        .set(Thing::price, cast::<D>("99.999"))
        .create(db)
        .await
        .unwrap();
    let r = thing(db, t.id.into_inner()).await;
    let changed = r
        .clone()
        .change()
        .set(Thing::price, r.price.clone())
        .will_save_change_to(Thing::price);
    json!({"saved": dec(&t.price.as_ref().map(|a| a.0)), "read": dec(&r.price.as_ref().map(|a| a.0)),
           "raw": raw_row(db, t.id.into_inner()).await[0], "changed": changed})
}

async fn b03(db: &Db) -> Value {
    let q = |i: AttributeInput| Thing::filter(Thing::price.eq(cast::<D>(i).unwrap()));
    json!({
        "str": ids(db, q("12.34".into())).await,
        "dec": ids(db, q(Decimal::from_str_exact("0.5").unwrap().into())).await,
        "short": ids(db, q("12.340".into())).await,
        "rounded": ids(db, q("12.3400001".into())).await,
        "nil": ids(db, Thing::filter(Thing::price.is_null())).await,
    })
}

async fn b04(_: &Db) -> Value {
    let mut out = Map::new();
    let mut put = |k: &str, i: AttributeInput| {
        out.insert(k.to_owned(), json!(cast::<BooleanAttr>(i).map(|a| a.0)));
    };
    put("t", true.into());
    put("f", false.into());
    put("one", 1i64.into());
    put("zero", 0i64.into());
    put("two", 2i64.into());
    put("onef", 1.0f64.into());
    put("zerof", 0.0f64.into());
    for (k, v) in [
        ("s1", "1"),
        ("s0", "0"),
        ("st", "t"),
        ("sf", "f"),
        ("strue", "true"),
        ("sfalse", "false"),
        ("off", "off"),
        ("on", "on"),
        ("no", "no"),
        ("empty", ""),
        ("space", " "),
    ] {
        put(k, v.into());
    }
    put("nil", AttributeInput::Nil);
    Value::Object(out)
}

async fn b05(db: &Db) -> Value {
    let a = Thing::new()
        .set(Thing::flag, cast::<BooleanAttr>("f"))
        .create(db)
        .await
        .unwrap();
    let b = Thing::new()
        .set(Thing::flag, cast::<BooleanAttr>("1"))
        .create(db)
        .await
        .unwrap();
    let last = |v: Vec<i64>| v.last().map(|x| vec![*x]).unwrap_or_default();
    let changed = thing(db, a.id.into_inner())
        .await
        .change()
        .set(Thing::flag, cast::<BooleanAttr>(0i64))
        .will_save_change_to(Thing::flag);
    json!({
        "a": [a.flag.as_ref().map(|x| x.0), raw_row(db, a.id.into_inner()).await[1]],
        "b": [b.flag.as_ref().map(|x| x.0), raw_row(db, b.id.into_inner()).await[1]],
        "where_f": last(ids(db, Thing::filter(Thing::flag.eq(cast::<BooleanAttr>("f").unwrap()))).await),
        "where_true": last(ids(db, Thing::filter(Thing::flag.eq(cast::<BooleanAttr>(true).unwrap()))).await),
        "changed": changed,
    })
}

async fn b06(_: &Db) -> Value {
    let mut out = Map::new();
    let mut put = |k: &str, i: AttributeInput| {
        out.insert(k.to_owned(), iso(cast::<DateAttr>(i).map(|a| a.0)));
    };
    for (k, v) in [
        ("iso", "2026-03-04"),
        ("slash", "2026/03/04"),
        ("us", "03/04/2026"),
        ("text", "March 4, 2026"),
        ("bad", "2026-13-45"),
        ("blank", ""),
        ("ymd8", "20260304"),
        ("short", "2026-3-4"),
    ] {
        put(k, v.into());
    }
    put(
        "time",
        ymd(2026, 3, 4).and_hms_opt(23, 59, 0).unwrap().into(),
    );
    put("date", ymd(2026, 3, 4).into());
    put("nil", AttributeInput::Nil);
    Value::Object(out)
}

async fn b07(db: &Db) -> Value {
    let t = thing(db, 1).await;
    let c = t
        .clone()
        .change()
        .set(Thing::born, cast::<DateAttr>("2026-01-15"));
    let a = c.will_save_change_to(Thing::born);
    let c = c.set(Thing::born, cast::<DateAttr>("2026-01-16"));
    let ch = c
        .attribute_change(Thing::born)
        .map(|(x, y)| json!([iso(x.map(|v| v.0)), iso(y.map(|v| v.0))]));
    let b = json!([c.will_save_change_to(Thing::born), ch]);
    c.update(db).await.unwrap();
    json!({"same": a, "other": b, "raw": raw_row(db, 1).await[2], "read": iso(thing(db, 1).await.born.map(|d| d.0))})
}

async fn b08(_: &Db) -> Value {
    let mut out = Map::new();
    let mut put = |k: &str, i: AttributeInput| {
        let v = cast::<JsonAttr>(i).map(|a| a.0);
        let ser = v.as_ref().map(JsonAttr::serialize);
        out.insert(k.to_owned(), json!([v, ser]));
    };
    put("hash", json!({"a": 1, "b": [1, 2]}).into());
    put("sym", json!({"a": 1}).into());
    put("str", r#"{"x":1}"#.into());
    put("plain", "plain".into());
    put("int", 7i64.into());
    put("float", 1.5f64.into());
    put("arr", json!([1, "two", null]).into());
    put("true", true.into());
    put("nil", AttributeInput::Nil);
    put("empty", json!({}).into());
    Value::Object(out)
}

async fn b09(db: &Db) -> Value {
    let a = Thing::new()
        .set(Thing::cfg, cast::<JsonAttr>(json!({"k": [1, {"z": null}]})))
        .create(db)
        .await
        .unwrap();
    let cfg = |t: &Thing| t.cfg.as_ref().map(|c| c.0.clone());
    json!({"saved": cfg(&a), "raw": raw_row(db, a.id.into_inner()).await[3], "read": cfg(&thing(db, a.id.into_inner()).await),
           "bad": cfg(&thing(db, 2).await), "stored_bad": raw_row(db, 2).await[3], "existing": cfg(&thing(db, 1).await)})
}

async fn b10(db: &Db) -> Value {
    let t = thing(db, 1).await;
    let c = t
        .clone()
        .change()
        .set(Thing::cfg, cast::<JsonAttr>(json!({"b": [1, 2], "a": 1})));
    let a = c.will_save_change_to(Thing::cfg);
    let c = c.set(Thing::cfg, cast::<JsonAttr>(json!({"a": 1, "b": [2, 1]})));
    let ch = c
        .attribute_change(Thing::cfg)
        .map(|(x, y)| json!([x.map(|v| v.0), y.map(|v| v.0)]));
    let b = json!([c.will_save_change_to(Thing::cfg), ch]);
    let mut doc = t.cfg.clone().unwrap().0;
    doc["c"] = json!(3);
    let c = t.change().set(Thing::cfg, cast::<JsonAttr>(doc));
    json!({"reordered": a, "other": b, "in_place": c.will_save_change_to(Thing::cfg)})
}

async fn b11(_: &Db) -> Value {
    let n = Fresh::new();
    let ch = n.changes();
    let mut changed: Vec<String> = ch.iter().map(|c| c.column().name().to_owned()).collect();
    changed.sort();
    let now = |f: fn(&loco_orm::write::dirty::AttributeChange<Fresh>) -> Value| {
        ch.iter().map(f).collect::<Vec<_>>()
    };
    let _ = now;
    let find = |name: &str| ch.iter().find(|c| c.column().name() == name).unwrap();
    json!({"price": dec(&find("price").now(Fresh::price).map(|a| a.0)), "flag": find("flag").now(Fresh::flag).map(|a| a.0),
           "born": iso(find("born").now(Fresh::born).map(|a| a.0)), "cfg": find("cfg").now(Fresh::cfg).map(|a| a.0), "changed": changed})
}

async fn b12(db: &Db) -> Value {
    let t = thing(db, 3).await;
    let saved = t
        .change()
        .set(Thing::price, cast::<D>("5.555"))
        .set(Thing::flag, cast::<BooleanAttr>("t"))
        .set(Thing::born, cast::<DateAttr>("2026-06-07"))
        .set(Thing::cfg, cast::<JsonAttr>(json!([1, 2])))
        .update_saved(db)
        .await
        .unwrap();
    let mut names: Vec<String> = saved
        .saved_changes()
        .iter()
        .map(|c| c.column().name().to_owned())
        .collect();
    names.sort();
    let r = thing(db, 3).await;
    json!({"saved": names, "raw": raw_row(db, 3).await,
           "read": [dec(&r.price.map(|a| a.0)), r.flag.map(|a| a.0), iso(r.born.map(|a| a.0)), r.cfg.map(|a| a.0)]})
}
