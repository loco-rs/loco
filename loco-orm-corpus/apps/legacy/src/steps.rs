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
    Value::Array(rows.into_iter().map(|(s, n)| json!({"STATE": trim(&s), "count": n})).collect())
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
    let lines = OrdLine::filter(OrdLine::order_no.eq(100001)).order_by(OrdLine::line_no).all(db).await.unwrap();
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
        out.push(json!({"order_no": o.order_no, "OrderDate": date(o.order_date), "CUSTNAME": name}));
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
    Value::Array(rows.into_iter().map(|(t, s, n)| json!({"type": trim(&t), "status": trim(&s), "count": n})).collect())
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
