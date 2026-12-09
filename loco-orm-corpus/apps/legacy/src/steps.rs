//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("L01", |db| Box::pin(l01(db))),
    ("L02", |db| Box::pin(l02(db))),
    ("L03", |db| Box::pin(l03(db))),
    ("L04", |db| Box::pin(l04(db))),
    ("L05", |db| Box::pin(l05(db))),
    ("L06", |db| Box::pin(l06(db))),
    ("L07", |db| Box::pin(l07(db))),
    ("L08", |db| Box::pin(l08(db))),
    ("L09", |db| Box::pin(l09(db))),
    ("L10", |db| Box::pin(l10(db))),
    ("L11", |db| Box::pin(l11(db))),
    ("L12", |db| Box::pin(l12(db))),
    ("L13", |db| Box::pin(l13(db))),
    ("L14", |db| Box::pin(l14(db))),
    ("L15", |db| Box::pin(l15(db))),
    ("L16", |db| Box::pin(l16(db))),
    ("L17", |db| Box::pin(l17(db))),
    ("L18", |db| Box::pin(l18(db))),
    ("L19", |db| Box::pin(l19(db))),
    ("L20", |db| Box::pin(l20(db))),
    ("L21", |db| Box::pin(l21(db))),
    ("L22", |db| Box::pin(l22(db))),
    ("L23", |db| Box::pin(l23(db))),
    ("L24", |db| Box::pin(l24(db))),
    ("L25", |db| Box::pin(l25(db))),
    ("L26", |db| Box::pin(l26(db))),
    ("L27", |db| Box::pin(l27(db))),
];

fn trim(s: &str) -> &str {
    s.trim_end_matches(' ')
}

/// L01 find_customer_padded_key.
async fn l01(db: &Db) -> Value {
    let key = format!("{:<8}", "ACME");
    let c = Customer::find(key, db).await;
    match c {
        Ok(c) => json!({"CUSTNO": trim(&c.custno), "CUSTNAME": c.custname, "CITY": trim(&c.city),
            "CREDLIM": format!("{:.2}", c.credlim), "REP": c.rep, "OPENED": c.opened.map(|d| d.to_string())}),
        _ => json!({"error": "not_found"}),
    }
}

fn dec2(d: Decimal) -> String {
    format!("{d:.2}")
}
fn dec4(d: Decimal) -> String {
    format!("{d:.4}")
}
fn date(d: Date) -> String {
    d.to_string()
}

/// L02 find_customer_missing.
async fn l02(db: &Db) -> Value {
    match Customer::find("ZZZZ".to_owned(), db).await {
        Ok(_) => json!({"error": "unexpected"}),
        Err(Error::NotFound { .. }) => json!({"error": "not_found"}),
        Err(e) => json!({"error": e.to_string()}),
    }
}

/// L03 wide_row_read.
async fn l03(db: &Db) -> Value {
    let c = Customer::find("C0000001".to_owned(), db).await.unwrap();
    let mut m = serde_json::Map::new();
    m.insert("CUSTNO".into(), json!(trim(&c.custno)));
    m.insert("CUSTNAME".into(), json!(trim(&c.custname)));
    m.insert("ADDR1".into(), json!(trim(&c.addr1)));
    m.insert("ADDR2".into(), json!(c.addr2.as_deref().map(trim)));
    m.insert("CITY".into(), json!(trim(&c.city)));
    m.insert("STATE".into(), json!(trim(&c.state)));
    m.insert("ZIP".into(), json!(trim(&c.zip)));
    m.insert("COUNTRY".into(), json!(trim(&c.country)));
    m.insert("PHONE".into(), json!(c.phone.as_deref().map(trim)));
    m.insert("FAX".into(), json!(c.fax.as_deref().map(trim)));
    m.insert("CONTACT".into(), json!(c.contact.as_deref().map(trim)));
    m.insert("EMAIL".into(), json!(c.email.as_deref().map(trim)));
    m.insert("CREDLIM".into(), json!(format!("{:.2}", c.credlim)));
    m.insert("TERMS".into(), json!(trim(&c.terms)));
    m.insert("STATUS".into(), json!(trim(&c.status)));
    m.insert("PRICELVL".into(), json!(c.pricelvl));
    m.insert("REP".into(), json!(c.rep.as_deref().map(trim)));
    m.insert("OPENED".into(), json!(c.opened.map(|d| d.to_string())));
    m.insert("TAXEXEMPT".into(), json!(trim(&c.taxexempt)));
    m.insert("TAXID".into(), json!(c.taxid.as_deref().map(trim)));
    m.insert("BAL01".into(), json!(format!("{:.2}", c.bal01)));
    m.insert("BAL02".into(), json!(format!("{:.2}", c.bal02)));
    m.insert("BAL03".into(), json!(format!("{:.2}", c.bal03)));
    m.insert("BAL04".into(), json!(format!("{:.2}", c.bal04)));
    m.insert("BAL05".into(), json!(format!("{:.2}", c.bal05)));
    m.insert("BAL06".into(), json!(format!("{:.2}", c.bal06)));
    m.insert("BAL07".into(), json!(format!("{:.2}", c.bal07)));
    m.insert("BAL08".into(), json!(format!("{:.2}", c.bal08)));
    m.insert("BAL09".into(), json!(format!("{:.2}", c.bal09)));
    m.insert("BAL10".into(), json!(format!("{:.2}", c.bal10)));
    m.insert("BAL11".into(), json!(format!("{:.2}", c.bal11)));
    m.insert("BAL12".into(), json!(format!("{:.2}", c.bal12)));
    m.insert("PBAL01".into(), json!(format!("{:.2}", c.pbal01)));
    m.insert("PBAL02".into(), json!(format!("{:.2}", c.pbal02)));
    m.insert("PBAL03".into(), json!(format!("{:.2}", c.pbal03)));
    m.insert("PBAL04".into(), json!(format!("{:.2}", c.pbal04)));
    m.insert("PBAL05".into(), json!(format!("{:.2}", c.pbal05)));
    m.insert("PBAL06".into(), json!(format!("{:.2}", c.pbal06)));
    m.insert("PBAL07".into(), json!(format!("{:.2}", c.pbal07)));
    m.insert("PBAL08".into(), json!(format!("{:.2}", c.pbal08)));
    m.insert("PBAL09".into(), json!(format!("{:.2}", c.pbal09)));
    m.insert("PBAL10".into(), json!(format!("{:.2}", c.pbal10)));
    m.insert("PBAL11".into(), json!(format!("{:.2}", c.pbal11)));
    m.insert("PBAL12".into(), json!(format!("{:.2}", c.pbal12)));
    m.insert("SLS01".into(), json!(format!("{:.2}", c.sls01)));
    m.insert("SLS02".into(), json!(format!("{:.2}", c.sls02)));
    m.insert("SLS03".into(), json!(format!("{:.2}", c.sls03)));
    m.insert("SLS04".into(), json!(format!("{:.2}", c.sls04)));
    m.insert("SLS05".into(), json!(format!("{:.2}", c.sls05)));
    m.insert("SLS06".into(), json!(format!("{:.2}", c.sls06)));
    m.insert("SLS07".into(), json!(format!("{:.2}", c.sls07)));
    m.insert("SLS08".into(), json!(format!("{:.2}", c.sls08)));
    m.insert("SLS09".into(), json!(format!("{:.2}", c.sls09)));
    m.insert("SLS10".into(), json!(format!("{:.2}", c.sls10)));
    m.insert("SLS11".into(), json!(format!("{:.2}", c.sls11)));
    m.insert("SLS12".into(), json!(format!("{:.2}", c.sls12)));
    m.insert("PSLS01".into(), json!(format!("{:.2}", c.psls01)));
    m.insert("PSLS02".into(), json!(format!("{:.2}", c.psls02)));
    m.insert("PSLS03".into(), json!(format!("{:.2}", c.psls03)));
    m.insert("PSLS04".into(), json!(format!("{:.2}", c.psls04)));
    m.insert("PSLS05".into(), json!(format!("{:.2}", c.psls05)));
    m.insert("PSLS06".into(), json!(format!("{:.2}", c.psls06)));
    m.insert("PSLS07".into(), json!(format!("{:.2}", c.psls07)));
    m.insert("PSLS08".into(), json!(format!("{:.2}", c.psls08)));
    m.insert("PSLS09".into(), json!(format!("{:.2}", c.psls09)));
    m.insert("PSLS10".into(), json!(format!("{:.2}", c.psls10)));
    m.insert("PSLS11".into(), json!(format!("{:.2}", c.psls11)));
    m.insert("PSLS12".into(), json!(format!("{:.2}", c.psls12)));
    m.insert("UDF01".into(), json!(c.udf01.as_deref().map(trim)));
    m.insert("UDF02".into(), json!(c.udf02.as_deref().map(trim)));
    m.insert("UDF03".into(), json!(c.udf03.as_deref().map(trim)));
    m.insert("UDF04".into(), json!(c.udf04.as_deref().map(trim)));
    m.insert("UDF05".into(), json!(c.udf05.as_deref().map(trim)));
    m.insert("UDF06".into(), json!(c.udf06.as_deref().map(trim)));
    m.insert("UDF07".into(), json!(c.udf07.as_deref().map(trim)));
    m.insert("UDF08".into(), json!(c.udf08.as_deref().map(trim)));
    m.insert("UDF09".into(), json!(c.udf09.as_deref().map(trim)));
    m.insert("UDF10".into(), json!(c.udf10.as_deref().map(trim)));
    m.insert("UDF11".into(), json!(c.udf11.as_deref().map(trim)));
    m.insert("UDF12".into(), json!(c.udf12.as_deref().map(trim)));
    m.insert("UDF13".into(), json!(c.udf13.as_deref().map(trim)));
    m.insert("UDF14".into(), json!(c.udf14.as_deref().map(trim)));
    m.insert("UDF15".into(), json!(c.udf15.as_deref().map(trim)));
    m.insert("UDF16".into(), json!(c.udf16.as_deref().map(trim)));
    m.insert("UDF17".into(), json!(c.udf17.as_deref().map(trim)));
    m.insert("UDF18".into(), json!(c.udf18.as_deref().map(trim)));
    m.insert("UDF19".into(), json!(c.udf19.as_deref().map(trim)));
    m.insert("UDF20".into(), json!(c.udf20.as_deref().map(trim)));
    m.insert("UDF21".into(), json!(c.udf21.as_deref().map(trim)));
    m.insert("UDF22".into(), json!(c.udf22.as_deref().map(trim)));
    m.insert("UDF23".into(), json!(c.udf23.as_deref().map(trim)));
    m.insert("UDF24".into(), json!(c.udf24.as_deref().map(trim)));
    m.insert("UDF25".into(), json!(c.udf25.as_deref().map(trim)));
    m.insert("UDF26".into(), json!(c.udf26.as_deref().map(trim)));
    m.insert("UDF27".into(), json!(c.udf27.as_deref().map(trim)));
    m.insert("UDF28".into(), json!(c.udf28.as_deref().map(trim)));
    m.insert("UDF29".into(), json!(c.udf29.as_deref().map(trim)));
    m.insert("UDF30".into(), json!(c.udf30.as_deref().map(trim)));
    m.insert("UDF31".into(), json!(c.udf31.as_deref().map(trim)));
    m.insert("UDF32".into(), json!(c.udf32.as_deref().map(trim)));
    m.insert("UDF33".into(), json!(c.udf33.as_deref().map(trim)));
    m.insert("UDF34".into(), json!(c.udf34.as_deref().map(trim)));
    m.insert("UDF35".into(), json!(c.udf35.as_deref().map(trim)));
    m.insert("UDF36".into(), json!(c.udf36.as_deref().map(trim)));
    m.insert("UDF37".into(), json!(c.udf37.as_deref().map(trim)));
    m.insert("UDF38".into(), json!(c.udf38.as_deref().map(trim)));
    m.insert("UDF39".into(), json!(c.udf39.as_deref().map(trim)));
    m.insert("UDF40".into(), json!(c.udf40.as_deref().map(trim)));
    m.insert("FLAG01".into(), json!(c.flag01.as_deref().map(trim)));
    m.insert("FLAG02".into(), json!(c.flag02.as_deref().map(trim)));
    m.insert("FLAG03".into(), json!(c.flag03.as_deref().map(trim)));
    m.insert("FLAG04".into(), json!(c.flag04.as_deref().map(trim)));
    m.insert("FLAG05".into(), json!(c.flag05.as_deref().map(trim)));
    m.insert("FLAG06".into(), json!(c.flag06.as_deref().map(trim)));
    m.insert("FLAG07".into(), json!(c.flag07.as_deref().map(trim)));
    m.insert("FLAG08".into(), json!(c.flag08.as_deref().map(trim)));
    m.insert("FLAG09".into(), json!(c.flag09.as_deref().map(trim)));
    m.insert("FLAG10".into(), json!(c.flag10.as_deref().map(trim)));
    m.insert("FLAG11".into(), json!(c.flag11.as_deref().map(trim)));
    m.insert("FLAG12".into(), json!(c.flag12.as_deref().map(trim)));
    Value::Object(m)
}

/// L04 customers_by_state.
async fn l04(db: &Db) -> Value {
    let rows: Vec<(String, i64)> = Customer::filter(Customer::status.eq("A"))
        .group_by(Customer::state)
        .select((Customer::state, count()))
        .order_by(Customer::state)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(s, n)| json!({"STATE": trim(&s), "count": n}))
            .collect(),
    )
}

/// L05 city_trimmed_equality.
async fn l05(db: &Db) -> Value {
    let rows: Vec<String> = Customer::filter(rtrim(Customer::city).eq("SPRINGFIELD"))
        .select(Customer::custno)
        .order_by(Customer::custno)
        .all(db)
        .await
        .unwrap();
    Value::Array(rows.iter().map(|s| json!(trim(s))).collect())
}

/// L06 order_with_lines.
async fn l06(db: &Db) -> Value {
    let o = Order::find(100001, db).await.unwrap();
    let lines = OrdLine::filter(OrdLine::order_no.eq(100001))
        .order_by(OrdLine::line_no)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for l in lines {
        let it = Item::find(l.itemno.clone(), db).await.unwrap();
        out.push(json!({"LINE_NO": l.line_no, "ITEMNO": l.itemno, "DESCR": it.descr, "QTY": format!("{:.3}", l.qty),
            "PRICE": dec4(l.price), "EXT": dec2(l.ext), "from": l.from_whse.as_deref().map(trim)}));
    }
    json!({"order_no": o.order_no, "CustNo": o.cust_no.as_deref().map(trim), "OrderDate": date(o.order_date),
        "type": trim(&o.kind), "status": trim(&o.status), "desc": o.descr, "total": dec2(o.total), "lines": out})
}

/// L07 cash_sales_2025.
async fn l07(db: &Db) -> Value {
    let lo = Date::from_ymd_opt(2025, 1, 1).unwrap();
    let hi = Date::from_ymd_opt(2025, 12, 31).unwrap();
    let q = Order::filter(Order::cust_no.is_null() & Order::order_date.between(lo, hi));
    let n = q.clone().count(db).await.unwrap();
    let total: Option<Decimal> = q.sum(Order::total, db).await.unwrap();
    json!({"count": n, "total": dec2(total.unwrap_or_default())})
}

/// L08 recent_orders_with_customer.
async fn l08(db: &Db) -> Value {
    let orders = Order::query()
        .order_by(Order::order_date.desc())
        .order_by(Order::order_no.desc())
        .limit(20)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for o in orders {
        let name = match &o.cust_no {
            Some(k) => Some(Customer::find(k.clone(), db).await.unwrap().custname),
            None => None,
        };
        out.push(
            json!({"order_no": o.order_no, "OrderDate": date(o.order_date), "CUSTNAME": name}),
        );
    }
    Value::Array(out)
}

/// L09 order_matrix_reserved.
async fn l09(db: &Db) -> Value {
    let rows: Vec<(String, String, i64)> = Order::query()
        .group_by((Order::kind, Order::status))
        .select((Order::kind, Order::status, count()))
        .order_by(Order::kind)
        .order_by(Order::status)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(t, s, n)| json!({"type": trim(&t), "status": trim(&s), "count": n}))
            .collect(),
    )
}

/// L10 desc_contains_literal_percent.
async fn l10(db: &Db) -> Value {
    let rows: Vec<i32> = Order::filter(Order::descr.contains("50%"))
        .select(Order::order_no)
        .order_by(Order::order_no)
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

fn stock_json(s: &WhseStock) -> Value {
    json!({"ITEMNO": s.itemno, "WHSE": trim(&s.whse), "BIN": trim(&s.bin), "QTY": format!("{:.3}", s.qty)})
}

/// L11 stock_by_triple.
async fn l11(db: &Db) -> Value {
    let s = WhseStock::find(
        (
            "BOLT-M6x20".to_owned(),
            format!("{:<3}", "MAI"),
            format!("{:<6}", "A01-03"),
        ),
        db,
    )
    .await
    .unwrap();
    json!({"ITEMNO": s.itemno, "WHSE": trim(&s.whse), "BIN": trim(&s.bin), "QTY": format!("{:.3}", s.qty),
        "LASTCOUNT": s.lastcount.map(date)})
}

/// L12 stock_by_triple_list (row-value IN).
async fn l12(db: &Db) -> Value {
    let k = |i: &str, w: &str, b: &str| (i.to_owned(), format!("{w:<3}"), format!("{b:<6}"));
    let keys = vec![
        k("WIDGET-01", "MAI", "A01-01"),
        k("GADGET-10", "WST", "C04-02"),
        k("GADGET-10", "EST", "ZZZ-99"),
    ];
    let rows =
        WhseStock::filter((WhseStock::itemno, WhseStock::whse, WhseStock::bin).in_list(keys))
            .order_by(WhseStock::itemno)
            .order_by(WhseStock::whse)
            .order_by(WhseStock::bin)
            .all(db)
            .await
            .unwrap();
    Value::Array(rows.iter().map(stock_json).collect())
}

/// L13 group_subtree_items: recursive CTE of the subtree, then items in it.
async fn l13(db: &Db) -> Value {
    let walk = Query::<GroupWalk>::recursive_cte_distinct(
        Group::filter(Group::code.eq("HARDWARE")).select((Group::code, Group::parent)),
        |w| {
            w.join_on::<Group, _, _>(Group::parent.eq(GroupWalk::code))
                .select((Group::code, Group::parent))
        },
    );
    let q = Item::filter(
        Item::active.eq("Y")
            & Item::group_code.in_query(GroupWalk::query().select(GroupWalk::code)),
    )
    .with_cte(&walk);
    let count = q.clone().count(db).await.unwrap();
    let first: Vec<String> = q
        .select(Item::itemno)
        .order_by(Item::itemno)
        .limit(25)
        .all(db)
        .await
        .unwrap();
    json!({"count": count, "first": first})
}

/// L14 group_path: ancestors by recursive CTE, ordered root first in the app.
async fn l14(db: &Db) -> Value {
    let up = Query::<GroupWalk>::recursive_cte_distinct(
        Group::filter(Group::code.eq("BOLTM6")).select((Group::code, Group::parent)),
        |w| {
            w.join_on::<Group, _, _>(Group::code.eq(GroupWalk::parent))
                .select((Group::code, Group::parent))
        },
    );
    let rows: Vec<(String, Option<String>)> = GroupWalk::query()
        .with_cte(&up)
        .select((GroupWalk::code, GroupWalk::parent))
        .all(db)
        .await
        .unwrap();
    let mut path = Vec::new();
    let mut cur = rows.iter().find(|r| r.1.is_none()).map(|r| r.0.clone());
    while let Some(c) = cur {
        path.push(c.clone());
        cur = rows
            .iter()
            .find(|r| r.1.as_deref() == Some(c.as_str()))
            .map(|r| r.0.clone());
    }
    json!(path)
}

/// L15 rep_hierarchy: breadth-first, one typed query per level (no tree helper; see gap G-TREE).
async fn l15(db: &Db) -> Value {
    let mut out = Vec::new();
    let mut frontier = vec![format!("{:<3}", "JMS")];
    let mut depth = 1;
    while !frontier.is_empty() && depth < 50 {
        let mut reps: Vec<String> = SalesRep::filter(SalesRep::manager.in_list(frontier.clone()))
            .select(SalesRep::rep_code)
            .order_by(SalesRep::rep_code)
            .all(db)
            .await
            .unwrap();
        reps.retain(|r| trim(r) != "JMS");
        for r in &reps {
            out.push(json!({"RepCode": trim(r), "depth": depth}));
        }
        frontier = reps;
        depth += 1;
    }
    Value::Array(out)
}

/// L16 customers_without_orders.
async fn l16(db: &Db) -> Value {
    let q = Customer::filter(
        Customer::custno
            .not_in_query(Order::filter(Order::cust_no.is_not_null()).select(Order::cust_no)),
    );
    let count = q.clone().count(db).await.unwrap();
    let first: Vec<String> = q
        .select(Customer::custno)
        .order_by(Customer::custno)
        .limit(10)
        .all(db)
        .await
        .unwrap();
    json!({"count": count, "first": first.iter().map(|s| trim(s)).collect::<Vec<_>>()})
}

/// L17 view_over_credit.
async fn l17(db: &Db) -> Value {
    let rows = CustOpen::filter(CustOpen::open_total.gt(CustOpen::credlim))
        .order_by(CustOpen::custno)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|r| {
                json!({"CUSTNO": trim(&r.custno), "OPEN_TOTAL": dec2(r.open_total),
        "CREDLIM": dec2(r.credlim), "OPEN_ORDERS": r.open_orders})
            })
            .collect(),
    )
}

/// L18 view_single.
async fn l18(db: &Db) -> Value {
    let r = CustOpen::filter(CustOpen::custno.eq(format!("{:<8}", "ACME")))
        .one(db)
        .await
        .unwrap();
    json!({"CUSTNO": trim(&r.custno), "CUSTNAME": r.custname, "OPEN_TOTAL": dec2(r.open_total),
        "OPEN_ORDERS": r.open_orders, "STATUS": trim(&r.status)})
}

/// L19 notes_for_customer.
async fn l19(db: &Db) -> Value {
    let rows = Note::filter(Note::note_type.eq("C") & Note::note_key.eq("ACME"))
        .order_by(Note::seq)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|n| json!({"SEQ": n.seq, "TEXT": n.text, "NoteDate": date(n.note_date)}))
            .collect(),
    )
}

/// L20 notes_for_customer_orders.
async fn l20(db: &Db) -> Value {
    let orders: Vec<i32> = Order::filter(Order::cust_no.eq(format!("{:<8}", "ACME")))
        .select(Order::order_no)
        .order_by(Order::order_no)
        .all(db)
        .await
        .unwrap();
    let notes = Note::filter(
        Note::note_type.eq("O") & Note::note_key.in_list(orders.iter().map(|o| o.to_string())),
    )
    .order_by(Note::note_key)
    .order_by(Note::seq)
    .all(db)
    .await
    .unwrap();
    let mut out = Vec::new();
    for o in orders {
        let ns: Vec<Value> = notes
            .iter()
            .filter(|n| n.note_key == o.to_string())
            .map(|n| json!({"SEQ": n.seq, "TEXT": n.text}))
            .collect();
        if !ns.is_empty() {
            out.push(json!({"order_no": o, "notes": ns}));
        }
    }
    Value::Array(out)
}

/// L21 audit_trail_no_pk (multiset: sorted by its JSON text).
async fn l21(db: &Db) -> Value {
    let rows = AuditLog::filter(AuditLog::table_name.eq("CUSTMAST") & AuditLog::keyval.eq("ACME"))
        .all(db)
        .await
        .unwrap();
    let mut out: Vec<Value> = rows
        .iter()
        .map(|r| json!({"TS_DATE": date(r.ts_date), "TS_TIME": trim(&r.ts_time), "UserID": r.user_id, "ACTION": trim(&r.action)}))
        .collect();
    out.sort_by_key(|v| v.to_string());
    Value::Array(out)
}

/// L22 weight_buckets.
async fn l22(db: &Db) -> Value {
    let (n, z, l, h): (i64, i64, i64, i64) = Item::query()
        .select((
            count().filter(Item::weight.is_null()),
            count().filter(Item::weight.eq(0.0)),
            count().filter(Item::weight.gt(0.0) & Item::weight.le(10.0)),
            count().filter(Item::weight.gt(10.0)),
        ))
        .one(db)
        .await
        .unwrap();
    json!({"null_weight": n, "zero": z, "light": l, "heavy": h})
}

/// L23 customer_prices.
async fn l23(db: &Db) -> Value {
    let c = Customer::find(format!("{:<8}", "ACME"), db).await.unwrap();
    let disc = PriceLevel::find(c.pricelvl.unwrap(), db)
        .await
        .unwrap()
        .discount;
    let ids: Vec<String> = OrdLine::filter(OrdLine::order_no.eq(100001))
        .select(OrdLine::itemno)
        .all(db)
        .await
        .unwrap();
    let items = Item::filter(Item::itemno.in_list(ids))
        .order_by(Item::itemno)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        items
            .iter()
            .map(|i| {
                let net =
                    (i.listprice * (Decimal::ONE - disc) + Decimal::new(5, 5)).trunc_with_scale(4);
                json!({"ITEMNO": i.itemno, "LISTPRICE": dec4(i.listprice), "net": dec4(net)})
            })
            .collect(),
    )
}

/// L24 distinct_states.
async fn l24(db: &Db) -> Value {
    let s: Vec<String> = Customer::query()
        .select(Customer::state)
        .distinct()
        .order_by(Customer::state)
        .all(db)
        .await
        .unwrap();
    json!(s.iter().map(|s| trim(s)).collect::<Vec<_>>())
}

/// L25 items_by_group_nulls_first.
async fn l25(db: &Db) -> Value {
    let rows: Vec<(Option<String>, i64)> = Item::query()
        .group_by(Item::group_code)
        .select((Item::group_code, count()))
        .order_by(Item::group_code.asc().nulls_first())
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(g, n)| json!({"group": g, "count": n}))
            .collect(),
    )
}

/// L26 late_shipments_2025 (gap G2: day difference computed in the application, as the step allows).
async fn l26(db: &Db) -> Value {
    let lo = Date::from_ymd_opt(2025, 1, 1).unwrap();
    let hi = Date::from_ymd_opt(2025, 12, 31).unwrap();
    let rows = Order::filter(Order::order_date.between(lo, hi) & Order::ship_date.is_not_null())
        .order_by(Order::order_no)
        .all(db)
        .await
        .unwrap();
    let late: Vec<i32> = rows
        .iter()
        .filter(|o| (o.ship_date.unwrap() - o.order_date).num_days() > 14)
        .map(|o| o.order_no)
        .collect();
    json!({"count": late.len(), "first": late.iter().take(10).collect::<Vec<_>>()})
}

/// L27 rep_sales_ytd.
async fn l27(db: &Db) -> Value {
    let reps: Vec<(String, Option<Decimal>)> = SalesRep::query()
        .left_join_on::<Customer, _, _>(Customer::rep.eq(SalesRep::rep_code))
        .filter(SalesRep::active.eq("Y"))
        .group_by(SalesRep::rep_code)
        .select((SalesRep::rep_code, sum(Customer::sls01 + Customer::sls02)))
        .order_by(SalesRep::rep_code)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        reps.into_iter()
            .map(|(r, y)| json!({"RepCode": trim(&r), "ytd": dec2(y.unwrap_or(Decimal::ZERO))}))
            .collect(),
    )
}
