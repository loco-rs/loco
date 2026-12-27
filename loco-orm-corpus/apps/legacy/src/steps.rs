//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::error::{ErrorKind, ValidationErrors};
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
    ("L28", |db| Box::pin(l28(db))),
    ("L29", |db| Box::pin(l29(db))),
    ("L30", |db| Box::pin(l30(db))),
    ("L31", |db| Box::pin(l31(db))),
    ("L32", |db| Box::pin(l32(db))),
    ("L33", |db| Box::pin(l33(db))),
    ("L34", |db| Box::pin(l34(db))),
    ("L35", |db| Box::pin(l35(db))),
    ("L36", |db| Box::pin(l36(db))),
    ("L37", |db| Box::pin(l37(db))),
    ("L38", |db| Box::pin(l38(db))),
    ("L39", |db| Box::pin(l39(db))),
    ("L40", |db| Box::pin(l40(db))),
    ("L41", |db| Box::pin(l41(db))),
    ("L42", |db| Box::pin(l42(db))),
    ("L43", |db| Box::pin(l43(db))),
];

fn trim(s: &str) -> &str {
    s.trim_end_matches(' ')
}

/// L01 find_customer_padded_key.
async fn l01(_db: &Db) -> Value {
    let key = "ACME".to_owned();
    let c = Customer::find(key).await;
    match c {
        Ok(c) => json!({"CUSTNO": trim(&c.custno), "CUSTNAME": c.custname, "CITY": trim(&c.city),
            "CREDLIM": format!("{:.2}", c.credlim), "REP": c.rep, "OPENED": c.opened.map(|d| d.to_string())}),
        _ => json!({"error": "not_found"}),
    }
}

fn dec2(d: Decimal) -> String {
    // SQLite sums a decimal column as a float (`103.22999999999999`); round half-up like Rails' `round(2)`.
    let half = Decimal::new(5, 3);
    let r = if d.is_sign_negative() {
        (d - half).trunc_with_scale(2)
    } else {
        (d + half).trunc_with_scale(2)
    };
    format!("{r:.2}")
}
fn dec4(d: Decimal) -> String {
    format!("{d:.4}")
}
fn date(d: Date) -> String {
    d.to_string()
}

/// L02 find_customer_missing.
async fn l02(_db: &Db) -> Value {
    match Customer::find("ZZZZ".to_owned()).await {
        Ok(_) => json!({"error": "unexpected"}),
        Err(Error::NotFound { .. }) => json!({"error": "not_found"}),
        Err(e) => json!({"error": e.to_string()}),
    }
}

/// L03 wide_row_read.
async fn l03(_db: &Db) -> Value {
    let c = Customer::find("C0000001".to_owned()).await.unwrap();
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
async fn l04(_db: &Db) -> Value {
    let rows: Vec<(String, i64)> = Customer::filter(Customer::status.eq("A"))
        .group(Customer::state)
        .select((Customer::state, count()))
        .order(Customer::state)
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(s, n)| json!({"STATE": trim(&s), "count": n}))
            .collect(),
    )
}

/// L05 city_trimmed_equality.
async fn l05(_db: &Db) -> Value {
    let rows: Vec<String> = Customer::filter(rtrim(Customer::city).eq("SPRINGFIELD"))
        .select(Customer::custno)
        .order(Customer::custno)
        .all()
        .await
        .unwrap();
    Value::Array(rows.iter().map(|s| json!(trim(s))).collect())
}

/// L06 order_with_lines.
async fn l06(_db: &Db) -> Value {
    let o = Order::find(100001).await.unwrap();
    let lines = OrdLine::filter(OrdLine::order_no.eq(100001))
        .order(OrdLine::line_no)
        .all()
        .await
        .unwrap();
    let mut out = Vec::new();
    for l in lines {
        let it = Item::find(l.itemno.clone()).await.unwrap();
        out.push(json!({"LINE_NO": l.line_no, "ITEMNO": l.itemno, "DESCR": it.descr, "QTY": format!("{:.3}", l.qty),
            "PRICE": dec4(l.price), "EXT": dec2(l.ext), "from": l.from_whse.as_deref().map(trim)}));
    }
    json!({"order_no": o.order_no, "CustNo": o.cust_no.as_deref().map(trim), "OrderDate": date(o.order_date),
        "type": trim(&o.kind), "status": trim(&o.status), "desc": o.descr, "total": dec2(o.total), "lines": out})
}

/// L07 cash_sales_2025.
async fn l07(_db: &Db) -> Value {
    let lo = Date::from_ymd_opt(2025, 1, 1).unwrap();
    let hi = Date::from_ymd_opt(2025, 12, 31).unwrap();
    let q = Order::filter(Order::cust_no.is_null() & Order::order_date.between(lo, hi));
    let n = q.clone().count().await.unwrap();
    let total: Option<Decimal> = q.sum(Order::total).await.unwrap();
    json!({"count": n, "total": dec2(total.unwrap_or_default())})
}

/// L08 recent_orders_with_customer.
async fn l08(_db: &Db) -> Value {
    let orders = Order::query()
        .order(Order::order_date.desc())
        .order(Order::order_no.desc())
        .limit(20)
        .all()
        .await
        .unwrap();
    let mut out = Vec::new();
    for o in orders {
        let name = match &o.cust_no {
            Some(k) => Customer::find(k.clone()).await.ok().map(|c| c.custname),
            None => None,
        };
        out.push(
            json!({"order_no": o.order_no, "OrderDate": date(o.order_date), "CUSTNAME": name}),
        );
    }
    Value::Array(out)
}

/// L09 order_matrix_reserved.
async fn l09(_db: &Db) -> Value {
    let rows: Vec<(String, String, i64)> = Order::query()
        .group((Order::kind, Order::status))
        .select((Order::kind, Order::status, count()))
        .order(Order::kind)
        .order(Order::status)
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(t, s, n)| json!({"type": trim(&t), "status": trim(&s), "count": n}))
            .collect(),
    )
}

/// L10 desc_contains_literal_percent.
async fn l10(_db: &Db) -> Value {
    let rows: Vec<i32> = Order::filter(Order::descr.contains("50%"))
        .select(Order::order_no)
        .order(Order::order_no)
        .all()
        .await
        .unwrap();
    json!(rows)
}

fn stock_json(s: &WhseStock) -> Value {
    json!({"ITEMNO": s.itemno, "WHSE": trim(&s.whse), "BIN": trim(&s.bin), "QTY": format!("{:.3}", s.qty)})
}

/// L11 stock_by_triple.
async fn l11(_db: &Db) -> Value {
    let s = WhseStock::find((
        "BOLT-M6x20".to_owned(),
        "MAI".to_owned(),
        "A01-03".to_owned(),
    ))
    .await
    .unwrap();
    json!({"ITEMNO": s.itemno, "WHSE": trim(&s.whse), "BIN": trim(&s.bin), "QTY": format!("{:.3}", s.qty),
        "LASTCOUNT": s.lastcount.map(date)})
}

/// L12 stock_by_triple_list (row-value IN).
async fn l12(_db: &Db) -> Value {
    let k = |i: &str, w: &str, b: &str| (i.to_owned(), w.to_owned(), b.to_owned());
    let keys = vec![
        k("WIDGET-01", "MAI", "A01-01"),
        k("GADGET-10", "WST", "C04-02"),
        k("GADGET-10", "EST", "ZZZ-99"),
    ];
    let rows =
        WhseStock::filter((WhseStock::itemno, WhseStock::whse, WhseStock::bin).in_list(keys))
            .order(WhseStock::itemno)
            .order(WhseStock::whse)
            .order(WhseStock::bin)
            .all()
            .await
            .unwrap();
    Value::Array(rows.iter().map(stock_json).collect())
}

/// L13 group_subtree_items: items in the subtree under HARDWARE (G-TREE closed: `descendants_of`).
async fn l13(_db: &Db) -> Value {
    let tree = Query::<Group>::descendants_of(Group::code, Group::parent, "HARDWARE");
    let q =
        Item::filter(Item::active.eq("Y") & Item::group_code.in_query(tree.select(Group::code)));
    let count = q.clone().count().await.unwrap();
    let first: Vec<String> = q
        .select(Item::itemno)
        .order(Item::itemno)
        .limit(25)
        .all()
        .await
        .unwrap();
    json!({"count": count, "first": first})
}

/// L14 group_path: `ancestors_of`, ordered root first in the app.
async fn l14(_db: &Db) -> Value {
    let rows: Vec<(String, Option<String>)> =
        Query::<Group>::ancestors_of(Group::code, Group::parent, "BOLTM6")
            .select((Group::code, Group::parent))
            .all()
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

/// L15 rep_hierarchy: everyone under JMS by `descendants_of`; depth is read off the parent links.
async fn l15(_db: &Db) -> Value {
    let rows: Vec<(String, Option<String>)> =
        Query::<SalesRep>::descendants_of(SalesRep::rep_code, SalesRep::manager, "JMS".to_owned())
            .select((SalesRep::rep_code, SalesRep::manager))
            .all()
            .await
            .unwrap();
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut frontier = vec!["JMS".to_owned()];
    let mut depth = 1;
    while !frontier.is_empty() && depth < 50 {
        let mut level: Vec<String> = rows
            .iter()
            .filter(|r| r.1.as_ref().is_some_and(|m| frontier.contains(m)) && trim(&r.0) != "JMS")
            .map(|r| r.0.clone())
            .collect();
        level.sort();
        out.extend(level.iter().map(|r| (depth, trim(r).to_owned())));
        frontier = level;
        depth += 1;
    }
    Value::Array(
        out.into_iter()
            .map(|(d, r)| json!({"RepCode": r, "depth": d}))
            .collect(),
    )
}

/// L16 customers_without_orders.
async fn l16(_db: &Db) -> Value {
    let q = Customer::filter(
        Customer::custno
            .not_in_query(Order::filter(Order::cust_no.is_not_null()).select(Order::cust_no)),
    );
    let count = q.clone().count().await.unwrap();
    let first: Vec<String> = q
        .select(Customer::custno)
        .order(Customer::custno)
        .limit(10)
        .all()
        .await
        .unwrap();
    json!({"count": count, "first": first.iter().map(|s| trim(s)).collect::<Vec<_>>()})
}

/// L17 view_over_credit.
async fn l17(_db: &Db) -> Value {
    let rows = CustOpen::filter(CustOpen::open_total.gt(CustOpen::credlim))
        .order(CustOpen::custno)
        .all()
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
async fn l18(_db: &Db) -> Value {
    let r = CustOpen::filter(CustOpen::custno.eq("ACME".to_owned()))
        .sole()
        .await
        .unwrap();
    json!({"CUSTNO": trim(&r.custno), "CUSTNAME": r.custname, "OPEN_TOTAL": dec2(r.open_total),
        "OPEN_ORDERS": r.open_orders, "STATUS": trim(&r.status)})
}

/// L19 notes_for_customer.
async fn l19(_db: &Db) -> Value {
    let rows = Note::filter(Note::note_type.eq("C") & Note::note_key.eq("ACME"))
        .order(Note::seq)
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|n| json!({"SEQ": n.seq, "TEXT": n.text, "NoteDate": date(n.note_date)}))
            .collect(),
    )
}

/// L20 notes_for_customer_orders.
async fn l20(_db: &Db) -> Value {
    let orders: Vec<i32> = Order::filter(Order::cust_no.eq("ACME".to_owned()))
        .select(Order::order_no)
        .order(Order::order_no)
        .all()
        .await
        .unwrap();
    let notes = Note::filter(
        Note::note_type.eq("O") & Note::note_key.in_list(orders.iter().map(|o| o.to_string())),
    )
    .order(Note::note_key)
    .order(Note::seq)
    .all()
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
async fn l21(_db: &Db) -> Value {
    let rows = AuditLog::filter(AuditLog::table_name.eq("CUSTMAST") & AuditLog::keyval.eq("ACME"))
        .all()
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
async fn l22(_db: &Db) -> Value {
    let (n, z, l, h): (i64, i64, i64, i64) = Item::query()
        .select((
            count().filter(Item::weight.is_null()),
            count().filter(Item::weight.eq(0.0)),
            count().filter(Item::weight.gt(0.0) & Item::weight.le(10.0)),
            count().filter(Item::weight.gt(10.0)),
        ))
        .one()
        .await
        .unwrap();
    json!({"null_weight": n, "zero": z, "light": l, "heavy": h})
}

/// L23 customer_prices.
async fn l23(_db: &Db) -> Value {
    let c = Customer::find("ACME".to_owned()).await.unwrap();
    let disc = PriceLevel::find(c.pricelvl.unwrap())
        .await
        .unwrap()
        .discount;
    let ids: Vec<String> = OrdLine::filter(OrdLine::order_no.eq(100001))
        .select(OrdLine::itemno)
        .all()
        .await
        .unwrap();
    let items = Item::filter(Item::itemno.in_list(ids))
        .order(Item::itemno)
        .all()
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
async fn l24(_db: &Db) -> Value {
    let s: Vec<String> = Customer::query()
        .select(Customer::state)
        .distinct()
        .order(Customer::state)
        .all()
        .await
        .unwrap();
    json!(s.iter().map(|s| trim(s)).collect::<Vec<_>>())
}

/// L25 items_by_group_nulls_first.
async fn l25(_db: &Db) -> Value {
    let rows: Vec<(Option<String>, i64)> = Item::query()
        .group(Item::group_code)
        .select((Item::group_code, count()))
        .order(Item::group_code.asc().nulls_first())
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(g, n)| json!({"group": g, "count": n}))
            .collect(),
    )
}

/// L26 late_shipments_2025 (G2 closed: `days_between` is the typed day difference).
async fn l26(_db: &Db) -> Value {
    let lo = Date::from_ymd_opt(2025, 1, 1).unwrap();
    let hi = Date::from_ymd_opt(2025, 12, 31).unwrap();
    let late: Vec<i32> = Order::filter(
        Order::order_date.between(lo, hi)
            & days_between(Order::ship_date, Order::order_date).gt(14),
    )
    .order(Order::order_no)
    .select(Order::order_no)
    .all()
    .await
    .unwrap();
    json!({"count": late.len(), "first": late.iter().take(10).collect::<Vec<_>>()})
}

/// L27 rep_sales_ytd.
async fn l27(_db: &Db) -> Value {
    let reps: Vec<(String, Option<Decimal>)> = SalesRep::query()
        .left_join_on::<Customer, _, _>(Customer::rep.eq(SalesRep::rep_code))
        .filter(SalesRep::active.eq("Y"))
        .group(SalesRep::rep_code)
        .select((SalesRep::rep_code, sum(Customer::sls01 + Customer::sls02)))
        .order(SalesRep::rep_code)
        .all()
        .await
        .unwrap();
    Value::Array(
        reps.into_iter()
            .map(|(r, y)| json!({"RepCode": trim(&r), "ytd": dec2(y.unwrap_or(Decimal::ZERO))}))
            .collect(),
    )
}

// ---- writes ----

fn today() -> Date {
    Date::from_ymd_opt(2026, 3, 1).unwrap()
}
fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}
/// EXT = round(qty * price, 2), half away from zero.
fn ext(q: Decimal, p: Decimal) -> Decimal {
    let x = q * p;
    let half = Decimal::new(5, 3);
    if x.is_sign_negative() {
        (x - half).trunc_with_scale(2)
    } else {
        (x + half).trunc_with_scale(2)
    }
}
fn wkey(item: &str, w: &str, b: &str) -> (String, String, String) {
    (item.to_owned(), w.to_owned(), b.to_owned())
}
fn stock_cond(item: &str, w: &str, b: &str) -> Cond<WhseStock> {
    let (i, w, b) = wkey(item, w, b);
    WhseStock::itemno.eq(i) & WhseStock::whse.eq(w) & WhseStock::bin.eq(b)
}

/// L28 create_order_with_counter.
async fn l28(db: &Db) -> Value {
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        let ctr = NextNum::query().lock().find("ORDER".to_owned()).on(tx).await?;
        let no = ctr.value_n;
        ctr.change().set(NextNum::value_n, no + 1).update().on(tx).await?;
        let lines = [(1i16, "WIDGET-01", d("3.000"), d("12.3450")), (2, "BOLT-M6x20", d("100.000"), d("0.0725"))];
        let total: Decimal = lines.iter().map(|l| ext(l.2, l.3)).sum();
        Order::new().set(Order::order_no, no).set(Order::cust_no, "C0000001".to_owned()).set(Order::order_date, today()).set(Order::total, total).set(Order::entered_by, "JSMITH")
            .create().on(tx).await?;
        for (n, item, q, p) in &lines {
            OrdLine::new().set(OrdLine::order_no, no).set(OrdLine::line_no, *n).set(OrdLine::itemno, *item).set(OrdLine::qty, *q).set(OrdLine::price, *p).set(OrdLine::ext, ext(*q, *p)).create().on(tx).await?;
        }
        AuditLog::new().set(AuditLog::ts_date, today()).set(AuditLog::ts_time, "120000").set(AuditLog::user_id, "JSMITH").set(AuditLog::table_name, "order").set(AuditLog::action, "A")
            .set(AuditLog::keyval, no.to_string()).insert().on(tx).await?;
        Ok(json!({"order_no": no, "total": dec2(total),
            "lines": lines.iter().map(|l| json!({"LINE_NO": l.0, "EXT": dec2(ext(l.2, l.3))})).collect::<Vec<_>>(),
            "next_value": no + 1}))
    })
    .await
    .unwrap()
}

async fn recompute_total(tx: &impl loco_orm::exec::Primary, order_no: i32) -> Result<Decimal> {
    let t = OrdLine::filter(OrdLine::order_no.eq(order_no))
        .sum(OrdLine::ext)
        .on(tx)
        .await?
        .unwrap_or(Decimal::ZERO);
    let t = ext(t, Decimal::ONE); // SQLite sums as float: round to the column scale before storing
    Order::find(order_no)
        .on(tx)
        .await?
        .change()
        .set(Order::total, t)
        .update()
        .on(tx)
        .await?;
    Ok(t)
}

/// L29 add_line_next_number.
async fn l29(db: &Db) -> Value {
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        let m: Option<i16> = OrdLine::filter(OrdLine::order_no.eq(100003))
            .select(max(OrdLine::line_no))
            .one()
            .on(tx)
            .await?;
        let n = m.unwrap_or(0) + 1;
        let (q, p) = (d("1.000"), d("9.9950"));
        OrdLine::new()
            .set(OrdLine::order_no, 100003)
            .set(OrdLine::line_no, n)
            .set(OrdLine::itemno, "WIDGET-01")
            .set(OrdLine::qty, q)
            .set(OrdLine::price, p)
            .set(OrdLine::ext, ext(q, p))
            .create()
            .on(tx)
            .await?;
        let total = recompute_total(tx, 100003).await?;
        Ok(json!({"LINE_NO": n, "EXT": dec2(ext(q, p)), "total": dec2(total)}))
    })
    .await
    .unwrap()
}

/// L30 update_line_by_composite_key.
async fn l30(db: &Db) -> Value {
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        let l = OrdLine::find((100001, 2i16)).on(tx).await?;
        let e = ext(d("7.500"), l.price);
        l.change()
            .set(OrdLine::qty, d("7.500"))
            .set(OrdLine::ext, e)
            .update()
            .on(tx)
            .await?;
        let total = recompute_total(tx, 100001).await?;
        Ok(json!({"EXT": dec2(e), "total": dec2(total)}))
    })
    .await
    .unwrap()
}

/// L31 delete_line_by_composite_key.
async fn l31(db: &Db) -> Value {
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        OrdLine::find((100001, 3i16))
            .on(tx)
            .await?
            .destroy()
            .on(tx)
            .await?;
        let total = recompute_total(tx, 100001).await?;
        let lines: Vec<i16> = OrdLine::filter(OrdLine::order_no.eq(100001))
            .select(OrdLine::line_no)
            .order(OrdLine::line_no)
            .all()
            .on(tx)
            .await?;
        Ok(json!({"lines": lines, "total": dec2(total)}))
    })
    .await
    .unwrap()
}

async fn stock_row(_db: &Db, item: &str, w: &str, b: &str) -> Value {
    let s = WhseStock::find(wkey(item, w, b)).await.unwrap();
    json!({"ITEMNO": s.itemno, "WHSE": trim(&s.whse), "BIN": trim(&s.bin), "QTY": format!("{:.3}", s.qty),
        "LASTCOUNT": s.lastcount.map(date)})
}

/// L32 upsert_stock_triple.
async fn l32(db: &Db) -> Value {
    let row = |w: &str, b: &str, q: &str| {
        let (i, w, b) = wkey("WIDGET-01", w, b);
        WhseStock::new()
            .set(WhseStock::itemno, i)
            .set(WhseStock::whse, w)
            .set(WhseStock::bin, b)
            .set(WhseStock::qty, d(q))
            .set(WhseStock::lastcount, today())
    };
    WhseStock::upsert_all([
        row("MAI", "A01-01", "55.000"),
        row("WST", "C01-01", "5.000"),
    ])
    .on_conflict((WhseStock::itemno, WhseStock::whse, WhseStock::bin))
    .update((WhseStock::qty, WhseStock::lastcount))
    .run()
    .await
    .unwrap();
    json!([
        stock_row(db, "WIDGET-01", "MAI", "A01-01").await,
        stock_row(db, "WIDGET-01", "WST", "C01-01").await
    ])
}

async fn transfer(db: &Db, n: Decimal) -> Result<()> {
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        let moved =
            WhseStock::filter(stock_cond("WIDGET-01", "MAI", "A01-01") & WhseStock::qty.ge(n))
                .change()
                .set(WhseStock::qty, WhseStock::qty - n)
                .update_all()
                .on(tx)
                .await?;
        if moved == 0 {
            let mut v = ValidationErrors::new();
            v.add_kind_named("qty", ErrorKind::Custom);
            return Err(Error::Validation(v));
        }
        let (i, w, b) = wkey("WIDGET-01", "EST", "B02-01");
        WhseStock::upsert(
            WhseStock::new()
                .set(WhseStock::itemno, i)
                .set(WhseStock::whse, w)
                .set(WhseStock::bin, b)
                .set(WhseStock::qty, n),
        )
        .on_conflict((WhseStock::itemno, WhseStock::whse, WhseStock::bin))
        .set(WhseStock::qty, WhseStock::qty + excluded(WhseStock::qty))
        .run()
        .on(tx)
        .await?;
        Ok(())
    })
    .await
}

async fn qty_of(_db: &Db, w: &str, b: &str) -> String {
    format!(
        "{:.3}",
        WhseStock::find(wkey("WIDGET-01", w, b)).await.unwrap().qty
    )
}

/// L33 transfer_stock.
async fn l33(db: &Db) -> Value {
    transfer(db, d("10.000")).await.unwrap();
    let a = json!({"source_qty": qty_of(db, "MAI", "A01-01").await, "dest_qty": qty_of(db, "EST", "B02-01").await});
    let b = match transfer(db, d("9999.000")).await {
        Err(Error::Validation(_)) => json!({"error": "validation:insufficient_stock"}),
        Ok(()) => json!({"error": "unexpected"}),
        Err(e) => json!({"error": e.to_string()}),
    };
    json!({"a": a, "b": b, "source_after_b": qty_of(db, "MAI", "A01-01").await})
}

/// L34 retire_rep.
async fn l34(db: &Db) -> Value {
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        let customers = Customer::filter(Customer::rep.eq("OLD"))
            .change()
            .set(Customer::rep, None::<String>)
            .update_all()
            .on(tx)
            .await?;
        let orders = Order::filter(Order::rep.eq("OLD"))
            .change()
            .set(Order::rep, None::<String>)
            .update_all()
            .on(tx)
            .await?;
        SalesRep::find("OLD".to_owned())
            .on(tx)
            .await?
            .destroy()
            .on(tx)
            .await?;
        Ok(json!({"customers": customers, "orders": orders, "deleted": 1}))
    })
    .await
    .unwrap()
}

/// L35 delete_customer_restricted.
async fn l35(_db: &Db) -> Value {
    let c = Customer::find("ACME".to_owned()).await.unwrap();
    match c.destroy().await {
        Err(Error::ForeignKeyViolation(_)) => json!({"error": "foreign_key_violation"}),
        Ok(_) => json!({"error": "unexpected"}),
        Err(e) => json!({"error": e.to_string()}),
    }
}

/// L36 delete_customer_with_notes.
async fn l36(db: &Db) -> Value {
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        let notes = Note::filter(Note::note_type.eq("C") & Note::note_key.eq("C0000002"))
            .delete_all()
            .on(tx)
            .await?;
        Customer::find("C0000002".to_owned())
            .on(tx)
            .await?
            .destroy()
            .on(tx)
            .await?;
        Ok(json!({"notes_deleted": notes, "customer_deleted": 1}))
    })
    .await
    .unwrap()
}

/// L37 rename_item_key.
async fn l37(db: &Db) -> Value {
    let r = db
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let old = Item::find("GADGET-10".to_owned()).on(tx).await?;
            Item::new()
                .set(Item::itemno, "GADGET-010")
                .set(Item::descr, old.descr.clone())
                .set(Item::group_code, old.group_code.clone())
                .set(Item::unitcost, old.unitcost)
                .set(Item::listprice, old.listprice)
                .set(Item::weight, old.weight)
                .set(Item::uom, old.uom.clone())
                .set(Item::active, old.active.clone())
                .set(Item::key_text, old.key_text.clone())
                .create()
                .on(tx)
                .await?;
            let lines = OrdLine::filter(OrdLine::itemno.eq("GADGET-10"))
                .change()
                .set(OrdLine::itemno, "GADGET-010")
                .update_all()
                .on(tx)
                .await?;
            let stock = WhseStock::filter(WhseStock::itemno.eq("GADGET-10"))
                .change()
                .set(WhseStock::itemno, "GADGET-010")
                .update_all()
                .on(tx)
                .await?;
            Note::filter(Note::note_type.eq("I") & Note::note_key.eq("GADGET-10"))
                .change()
                .set(Note::note_key, "GADGET-010")
                .update_all()
                .on(tx)
                .await?;
            old.destroy().on(tx).await?;
            AuditLog::new()
                .set(AuditLog::ts_date, today())
                .set(AuditLog::ts_time, "120000")
                .set(AuditLog::user_id, "ADMIN")
                .set(AuditLog::table_name, "ITEM")
                .set(AuditLog::action, "C")
                .set(AuditLog::keyval, "GADGET-10/GADGET-010")
                .insert()
                .on(tx)
                .await?;
            Ok((lines, stock))
        })
        .await
        .unwrap();
    json!({"lines_moved": r.0, "stock_moved": r.1,
        "old_exists": Item::filter(Item::itemno.eq("GADGET-10")).count().await.unwrap() > 0,
        "new_exists": Item::filter(Item::itemno.eq("GADGET-010")).count().await.unwrap() > 0})
}

/// L38 audit_append_and_purge.
async fn l38(_db: &Db) -> Value {
    let rows = ["120001", "120002", "120003"].map(|t| {
        AuditLog::new()
            .set(AuditLog::ts_date, today())
            .set(AuditLog::ts_time, t)
            .set(AuditLog::user_id, "ADMIN")
            .set(AuditLog::table_name, "ITEM")
            .set(AuditLog::action, "C")
            .set(AuditLog::keyval, "WIDGET-01")
    });
    let inserted = rows.len();
    AuditLog::insert_all(rows).run().await.unwrap();
    let purged = AuditLog::filter(AuditLog::ts_date.lt(Date::from_ymd_opt(1999, 1, 1).unwrap()))
        .delete_all()
        .await
        .unwrap();
    let remaining =
        AuditLog::filter(AuditLog::table_name.eq("ITEM") & AuditLog::keyval.eq("WIDGET-01"))
            .count()
            .await
            .unwrap();
    json!({"inserted": inserted, "purged": purged, "remaining_for_widget": remaining})
}

/// L39 hold_customer_orders.
async fn l39(db: &Db) -> Value {
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        Customer::find("C0000001".to_owned())
            .on(tx)
            .await?
            .change()
            .set(Customer::status, "H")
            .update()
            .on(tx)
            .await?;
        let updated = Order::filter(
            Order::status.eq("OP")
                & Order::cust_no
                    .in_query(Customer::filter(Customer::status.eq("H")).select(Customer::custno)),
        )
        .change()
        .set(Order::status, "HD")
        .update_all()
        .on(tx)
        .await?;
        let st: Vec<String> = Order::filter(Order::cust_no.eq("C0000001".to_owned()))
            .select(Order::status)
            .order(Order::order_no)
            .all()
            .on(tx)
            .await?;
        Ok(json!({"updated": updated, "statuses": st.iter().map(|s| trim(s)).collect::<Vec<_>>()}))
    })
    .await
    .unwrap()
}

/// L40 user_login.
async fn l40(_db: &Db) -> Value {
    let u = User::find("ADMIN".to_owned())
        .await
        .unwrap()
        .change()
        .set(User::last_login, today())
        .update()
        .await
        .unwrap();
    let orders = Order::filter(Order::entered_by.eq("ADMIN"))
        .count()
        .await
        .unwrap();
    json!({"UserID": u.user_id, "LastLogin": u.last_login.map(date), "orders": orders})
}

/// L41 update_one_wide_column.
async fn l41(_db: &Db) -> Value {
    let c = Customer::find("C0000001".to_owned())
        .await
        .unwrap()
        .change()
        .set(Customer::bal03, d("1234.56"))
        .set(Customer::udf17, "ROUTE-9")
        .update()
        .await
        .unwrap();
    // UDF17 is char(10): PG hands the RETURNING row back blank-padded, SQLite as written.
    json!({"BAL03": dec2(c.bal03), "UDF17": c.udf17.as_deref().map(str::trim_end)})
}

/// L42 counter_race: 8 concurrent order creations through the NEXTNUM counter.
async fn l42(db: &Db) -> Value {
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let db = db.clone();
        tasks.push(tokio::spawn(async move {
            for attempt in 0..5 {
                let r = db
                    .transaction_with::<_, _, loco_orm::Error>(
                        TxOptions::new().immediate(),
                        async |tx| {
                            let ctr = NextNum::query()
                                .lock()
                                .find("ORDER".to_owned())
                                .on(tx)
                                .await?;
                            let no = ctr.value_n;
                            ctr.change()
                                .set(NextNum::value_n, no + 1)
                                .update()
                                .on(tx)
                                .await?;
                            Order::new()
                                .set(Order::order_no, no)
                                .set(Order::cust_no, "C0000003".to_owned())
                                .set(Order::order_date, today())
                                .set(Order::total, d("1.00"))
                                .set(Order::entered_by, "JSMITH")
                                .create()
                                .on(tx)
                                .await?;
                            OrdLine::new()
                                .set(OrdLine::order_no, no)
                                .set(OrdLine::line_no, 1)
                                .set(OrdLine::itemno, "WIDGET-01")
                                .set(OrdLine::qty, d("1.000"))
                                .set(OrdLine::price, d("1.0000"))
                                .set(OrdLine::ext, d("1.00"))
                                .create()
                                .on(tx)
                                .await?;
                            Ok(no)
                        },
                    )
                    .await;
                match r {
                    Ok(no) => return no,
                    Err(e) if e.is_retryable() && attempt < 4 => continue,
                    Err(e) => panic!("{e}"),
                }
            }
            unreachable!()
        }));
    }
    let mut nos = Vec::new();
    for t in tasks {
        nos.push(t.await.unwrap());
    }
    nos.sort();
    let next = NextNum::find("ORDER".to_owned()).await.unwrap().value_n;
    json!({"order_nos": nos, "next_value": next})
}

/// L43 stock_transfer_race: deadlock victim retry. SQLite has no row locks (writers serialize on the
/// database lock): dialect skip here; the real PostgreSQL deadlock is `loco-orm/tests/sr_deadlock.rs` (D789). So the step reports the outcome of two opposing transfers run one after another.
async fn l43(db: &Db) -> Value {
    let (i, w, b) = wkey("WIDGET-01", "EST", "B02-01");
    WhseStock::upsert(
        WhseStock::new()
            .set(WhseStock::itemno, i)
            .set(WhseStock::whse, w)
            .set(WhseStock::bin, b)
            .set(WhseStock::qty, d("5.000")),
    )
    .on_conflict((WhseStock::itemno, WhseStock::whse, WhseStock::bin))
    .set(WhseStock::qty, excluded(WhseStock::qty))
    .run()
    .await
    .unwrap();
    let mv = |from: (&'static str, &'static str), to: (&'static str, &'static str)| {
        let db = db.clone();
        async move {
            for attempt in 0..5 {
                let r = db
                    .transaction_with::<_, _, loco_orm::Error>(
                        TxOptions::new().immediate(),
                        async |tx| {
                            let one = d("1.000");
                            WhseStock::filter(stock_cond("WIDGET-01", from.0, from.1))
                                .change()
                                .set(WhseStock::qty, WhseStock::qty - one)
                                .update_all()
                                .on(tx)
                                .await?;
                            WhseStock::filter(stock_cond("WIDGET-01", to.0, to.1))
                                .change()
                                .set(WhseStock::qty, WhseStock::qty + one)
                                .update_all()
                                .on(tx)
                                .await?;
                            Ok(())
                        },
                    )
                    .await;
                match r {
                    Ok(()) => return,
                    Err(e) if (e.is_retryable() || matches!(e, Error::Deadlock)) && attempt < 4 => {
                        continue
                    }
                    Err(e) => panic!("{e}"),
                }
            }
        }
    };
    let (a, b2) = tokio::join!(
        mv(("MAI", "A01-01"), ("EST", "B02-01")),
        mv(("EST", "B02-01"), ("MAI", "A01-01"))
    );
    let _ = (a, b2);
    json!({"MAI_qty": qty_of(db, "MAI", "A01-01").await, "EST_qty": qty_of(db, "EST", "B02-01").await})
}
