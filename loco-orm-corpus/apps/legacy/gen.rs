//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale, shape-set)`.
//! Anchors first (SPEC 5.1), then generated rows (SPEC 5.2, scale 1 sizes). No timestamps exist in
//! this app; dates are written as `YYYY-MM-DD`, money as plain decimal text.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

#[derive(Clone)]
pub enum V {
    T(String),
    I(i64),
    R(f64),
    N,
}

fn t(s: &str) -> V {
    V::T(s.to_owned())
}
fn pad(s: &str, n: usize) -> V {
    V::T(format!("{s:<n$}"))
}
fn opt(s: Option<&str>) -> V {
    s.map_or(V::N, t)
}

async fn ins(c: &mut SqliteConnection, table: &str, row: &[(&str, V)]) -> Result<(), sqlx::Error> {
    let cols: Vec<String> = row.iter().map(|(n, _)| format!("\"{n}\"")).collect();
    let marks = vec!["?"; row.len()].join(",");
    let sql = format!(
        "INSERT INTO \"{table}\" ({}) VALUES ({marks})",
        cols.join(",")
    );
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
    for (_, v) in row {
        q = match v {
            V::T(s) => q.bind(s.clone()),
            V::I(i) => q.bind(*i),
            V::R(r) => q.bind(*r),
            V::N => q.bind(None::<String>),
        };
    }
    q.execute(&mut *c).await?;
    Ok(())
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pct(&mut self, p: u64) -> bool {
        self.below(100) < p
    }
}

/// Days since 1970-01-01 to `YYYY-MM-DD` (proleptic Gregorian).
fn ymd(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `q` in thousandths, `p` in ten-thousandths: round(q*p, 2) half away from zero, as text.
pub fn ext_text(q: i64, p: i64) -> String {
    let prod = q * p; // units of 1e-7
    let half = 50_000;
    let cents = if prod >= 0 {
        (prod + half) / 100_000
    } else {
        -((-prod + half) / 100_000)
    };
    money(cents)
}
fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", cents.abs() / 100, cents.abs() % 100)
}
fn dec(units: i64, scale: u32) -> String {
    let div = 10_i64.pow(scale);
    let sign = if units < 0 { "-" } else { "" };
    if scale == 0 {
        return format!("{units}");
    }
    format!(
        "{sign}{}.{:0w$}",
        units.abs() / div,
        units.abs() % div,
        w = scale as usize
    )
}

const CITIES: &[&str] = &[
    "PORTLAND", "AUSTIN", "DENVER", "BOSTON", "SEATTLE", "ATLANTA", "CHICAGO", "DALLAS", "TULSA",
    "OMAHA", "RENO", "BOISE",
];
const STATES: &[&str] = &[
    "CA", "TX", "NY", "FL", "IL", "PA", "OH", "GA", "MO", "WA", "OR", "CO",
];
const NAMES: &[&str] = &[
    "Allied",
    "Brookline",
    "Central",
    "Dominion",
    "Everett",
    "Franklin",
    "Granite",
    "Harbor",
    "Iron",
    "Jasper",
    "Keystone",
    "Lakeside",
];

#[allow(
    clippy::too_many_arguments,
    reason = "one parameter per `CUSTOMER` column; a params struct would only rename them"
)]
async fn customer(
    c: &mut SqliteConnection,
    key: &str,
    name: &str,
    city: &str,
    state: &str,
    status: &str,
    rep: Option<&str>,
    lvl: Option<i64>,
    credlim: &str,
    opened: Option<&str>,
    extra: &[(&str, V)],
) -> Result<(), sqlx::Error> {
    let mut row: Vec<(&str, V)> = vec![
        ("CUSTNO", pad(key, 8)),
        ("CUSTNAME", t(name)),
        ("ADDR1", pad("1 MAIN ST", 30)),
        ("CITY", pad(city, 20)),
        ("STATE", t(state)),
        ("ZIP", pad("12345", 10)),
        ("CREDLIM", t(credlim)),
        ("STATUS", t(status)),
        ("REP", opt(rep)),
        ("PRICELVL", lvl.map_or(V::N, V::I)),
        ("OPENED", opt(opened)),
    ];
    for (n, v) in extra {
        row.retain(|(k, _)| k != n);
        row.push((n, v.clone()));
    }
    ins(c, "CUSTMAST", &row).await
}

pub async fn seed(url: &str, seed: u64, _scale: u32) -> Result<(), sqlx::Error> {
    seed_base(url, seed, _scale).await?;
    seedvary::vary_tables(
        url,
        &[
            "PriceLevel",
            "SalesRep",
            "user",
            "group",
            "WHSE",
            "ITEM",
            "CUSTMAST",
            "ORDLINE",
            "WHSE_STOCK",
            "NEXTNUM",
            "NOTES",
            "AUDITLOG",
        ],
    )
    .await
}

async fn seed_base(url: &str, seed: u64, _scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    sqlx::query("BEGIN").execute(&mut c).await?;
    let mut rng = Rng(seed ^ 0x1994);

    // Reference data.
    for (lvl, d) in [
        (1, "0.0000"),
        (2, "0.0500"),
        (3, "0.1250"),
        (4, "0.1500"),
        (5, "0.2000"),
    ] {
        ins(
            &mut c,
            "PriceLevel",
            &[
                ("Level", V::I(lvl)),
                ("Descr", t(&format!("LEVEL {lvl}"))),
                ("Discount", t(d)),
            ],
        )
        .await?;
    }
    for lvl in 6..=9 {
        ins(
            &mut c,
            "PriceLevel",
            &[
                ("Level", V::I(lvl)),
                ("Descr", t(&format!("LEVEL {lvl}"))),
                ("Discount", t("0.2500")),
            ],
        )
        .await?;
    }
    for (code, name, mgr, act) in [
        ("JMS", "J M Stone", None, "Y"),
        ("KLT", "K L Tran", Some("JMS"), "Y"),
        ("RDB", "R D Bell", Some("JMS"), "Y"),
        ("ANN", "Ann Nguyen", Some("KLT"), "Y"),
        ("OLD", "Retiring House", Some("JMS"), "N"),
    ] {
        ins(
            &mut c,
            "SalesRep",
            &[
                ("RepCode", t(code)),
                ("RepName", t(name)),
                ("Manager", opt(mgr)),
                ("Active", t(act)),
            ],
        )
        .await?;
    }
    for i in 0..20 {
        let code = format!("R{i:02}");
        let mgr = if i == 0 {
            "JMS".to_owned()
        } else {
            format!("R{:02}", (i - 1) / 2)
        };
        ins(
            &mut c,
            "SalesRep",
            &[
                ("RepCode", t(&code)),
                ("RepName", t(&format!("Rep {i}"))),
                ("Manager", t(&mgr)),
                ("Active", t(if i % 7 == 6 { "N" } else { "Y" })),
            ],
        )
        .await?;
    }
    for (u, n) in [
        ("ADMIN", "Administrator"),
        ("JSMITH", "J Smith"),
        ("KTAYLOR", "K Taylor"),
    ] {
        ins(
            &mut c,
            "user",
            &[
                ("UserID", t(u)),
                ("FullName", t(n)),
                ("PwHash", t("0123456789abcdef0123456789abcdef")),
                ("LastLogin", V::N),
            ],
        )
        .await?;
    }
    for i in 0..37 {
        ins(
            &mut c,
            "user",
            &[
                ("UserID", t(&format!("USER{i:02}"))),
                ("FullName", t(&format!("User {i}"))),
                ("PwHash", t("fedcba9876543210fedcba9876543210")),
                ("LastLogin", t("2026-01-15")),
            ],
        )
        .await?;
    }
    let groups: &[(&str, &str, Option<&str>)] = &[
        ("ALL", "All items", None),
        ("HARDWARE", "Hardware", Some("ALL")),
        ("FASTENER", "Fasteners", Some("HARDWARE")),
        ("BOLT", "Bolts", Some("FASTENER")),
        ("BOLTMET", "Metric bolts", Some("BOLT")),
        ("BOLTM6", "M6 bolts", Some("BOLTMET")),
        ("ELECTRIC", "Electrical", Some("ALL")),
        ("CABLE", "Cable", Some("ELECTRIC")),
    ];
    for (code, name, parent) in groups {
        ins(
            &mut c,
            "group",
            &[
                ("code", t(code)),
                ("Name", t(name)),
                ("parent", opt(*parent)),
            ],
        )
        .await?;
    }
    let mut gcodes: Vec<String> = groups.iter().map(|g| g.0.to_owned()).collect();
    for i in 0..52 {
        let code = format!("G{i:02}");
        let parent = gcodes[(rng.below(8)) as usize].clone();
        ins(
            &mut c,
            "group",
            &[
                ("code", t(&code)),
                ("Name", t(&format!("Group {i}"))),
                ("parent", t(&parent)),
            ],
        )
        .await?;
        gcodes.push(code);
    }
    for (w, n) in [("MAI", "Main"), ("EST", "East"), ("WST", "West")] {
        ins(&mut c, "WHSE", &[("WHSE", pad(w, 3)), ("NAME", t(n))]).await?;
    }

    // Items.
    type AnchorItem<'a> = (
        &'a str,
        &'a str,
        Option<&'a str>,
        &'a str,
        &'a str,
        Option<f64>,
    );
    let anchor_items: &[AnchorItem] = &[
        (
            "WIDGET-01",
            "Widget",
            Some("HARDWARE"),
            "5.0000",
            "12.3450",
            Some(1.5),
        ),
        (
            "GADGET-10",
            "Gadget",
            Some("ELECTRIC"),
            "20.0000",
            "35.5000",
            Some(2.25),
        ),
        (
            "BOLT-M6x20",
            "Bolt M6x20",
            Some("BOLT"),
            "0.0300",
            "0.0725",
            Some(0.012),
        ),
        ("ORPHAN-1", "Orphan", None, "1.0000", "2.0000", None),
        (
            "HEAVY-1",
            "Heavy",
            Some("HARDWARE"),
            "90.0000",
            "199.9500",
            Some(55.5),
        ),
    ];
    for (no, d, g, cost, list, w) in anchor_items {
        ins(
            &mut c,
            "ITEM",
            &[
                ("ITEMNO", t(no)),
                ("DESCR", t(d)),
                ("group", opt(*g)),
                ("UNITCOST", t(cost)),
                ("LISTPRICE", t(list)),
                ("WEIGHT", w.map_or(V::N, V::R)),
                ("UOM", t("EA")),
                ("ACTIVE", t("Y")),
                ("key", V::N),
            ],
        )
        .await?;
    }
    let specials: [f64; 4] = [0.0, -0.0, 5e-324, 1e308];
    let mut items: Vec<String> = anchor_items.iter().map(|i| i.0.to_owned()).collect();
    for i in 0..1495 {
        let no = format!("IT-{i:05}x{}", i % 7);
        let g = if rng.pct(4) {
            V::N
        } else {
            t(&gcodes[rng.below(gcodes.len() as u64) as usize])
        };
        let w = if i < 4 {
            V::R(specials[i as usize])
        } else if rng.pct(30) {
            V::N
        } else {
            V::R((rng.below(900) as f64) / 10.0 + 0.1)
        };
        let key = if rng.pct(50) {
            V::N
        } else {
            t(&format!("BC{i:08}"))
        };
        ins(
            &mut c,
            "ITEM",
            &[
                ("ITEMNO", t(&no)),
                ("DESCR", t(&format!("Item number {i}"))),
                ("group", g),
                ("UNITCOST", t(&dec(100_000 + rng.below(900_000) as i64, 4))),
                (
                    "LISTPRICE",
                    t(&dec(200_000 + rng.below(1_800_000) as i64, 4)),
                ),
                ("WEIGHT", w),
                ("UOM", t("EA")),
                ("ACTIVE", t(if rng.pct(6) { "N" } else { "Y" })),
                ("key", key),
            ],
        )
        .await?;
        items.push(no);
    }

    // Customers.
    customer(
        &mut c,
        "ACME",
        "Acme Industrial",
        "SPRINGFIELD",
        "IL",
        "A",
        Some("JMS"),
        Some(3),
        "25000.00",
        None,
        &[("UDF17", t("ROUTE-7")), ("EMAIL", t("ap@acme.example"))],
    )
    .await?;
    let mut extra1: Vec<(&str, V)> = vec![];
    for (p, i) in [("BAL", 12), ("PBAL", 12), ("SLS", 12), ("PSLS", 12)] {
        for k in 1..=i {
            extra1.push((
                Box::leak(format!("{p}{k:02}").into_boxed_str()),
                t(&format!("{}.25", 100 * k)),
            ));
        }
    }
    extra1.push(("UDF03", V::N));
    customer(
        &mut c,
        "C0000001",
        "Oldrep Supply",
        "DENVER",
        "CO",
        "A",
        Some("OLD"),
        None,
        "10000.00",
        Some("1999-04-01"),
        &extra1,
    )
    .await?;
    customer(
        &mut c,
        "C0000002",
        "Norders Inc",
        "RENO",
        "NV",
        "A",
        Some("KLT"),
        Some(1),
        "5000.00",
        Some("2010-01-01"),
        &[],
    )
    .await?;
    customer(
        &mut c,
        "C9999999",
        "Held Co",
        "TULSA",
        "OK",
        "H",
        Some("RDB"),
        Some(2),
        "1000.00",
        Some("2015-06-01"),
        &[],
    )
    .await?;
    customer(
        &mut c,
        "C0000003",
        "Springfield MO Supply",
        "SPRINGFIELD",
        "MO",
        "A",
        Some("ANN"),
        Some(1),
        "7500.00",
        Some("2005-03-03"),
        &[],
    )
    .await?;
    customer(
        &mut c,
        "C0000004",
        "Springfields Ltd",
        "SPRINGFIELDS",
        "MO",
        "A",
        None,
        None,
        "500.00",
        Some("2020-01-01"),
        &[],
    )
    .await?;
    customer(
        &mut c,
        "C0000005",
        "Société Générale Ltée",
        "MONTREAL",
        "QC",
        "A",
        Some("KLT"),
        Some(2),
        "9000.00",
        Some("2012-12-12"),
        &[("COUNTRY", t("CA"))],
    )
    .await?;
    // NFD form of an accented name (S.uni.normalization).
    customer(
        &mut c,
        "C0000006",
        "Socie\u{301}te\u{301} Ge\u{301}ne\u{301}rale Lte\u{301}e",
        "MONTREAL",
        "QC",
        "I",
        None,
        None,
        "0.00",
        None,
        &[("COUNTRY", t("CA"))],
    )
    .await?;
    let mut custs: Vec<(String, String)> = vec![]; // (trimmed key, status)
    for i in 0..1993 {
        let alpha = i < 40;
        let key = if alpha {
            format!(
                "AL{}{}",
                (b'A' + (i / 26) as u8) as char,
                (b'A' + (i % 26) as u8) as char
            )
        } else {
            format!("C{:07}", 100 + i)
        };
        let status = match rng.below(100) {
            0..=69 => "A",
            70..=74 => "H",
            _ => "I",
        };
        let rep = if rng.pct(20) {
            None
        } else {
            Some(format!("R{:02}", rng.below(20)))
        };
        let n = rng.below(NAMES.len() as u64) as usize;
        let ci = rng.below(CITIES.len() as u64) as usize;
        let mut extra: Vec<(&str, V)> = vec![];
        if rng.pct(10) {
            extra.push(("UDF05", t("BRANCH-1")));
        }
        if rng.pct(70) {
            extra.push(("PHONE", pad("(555) 555-0100", 14)));
        }
        if rng.pct(30) {
            extra.push(("CONTACT", V::N));
        }
        customer(
            &mut c,
            &key,
            &format!("{} {} Co {i}", NAMES[n], CITIES[ci]),
            CITIES[ci],
            STATES[ci],
            status,
            rep.as_deref(),
            if rng.pct(10) {
                None
            } else {
                Some(1 + rng.below(5) as i64)
            },
            "15000.00",
            if rng.pct(10) {
                None
            } else {
                Some("2003-05-05")
            },
            &extra,
        )
        .await?;
        custs.push((key, status.to_owned()));
    }

    // Stock: anchors and generated.
    for (item, w, bin, q) in [
        ("WIDGET-01", "MAI", "A01-01", "40.000"),
        ("BOLT-M6x20", "MAI", "A01-03", "1200.000"),
        ("GADGET-10", "MAI", "B01-01", "15.000"),
        ("GADGET-10", "WST", "C04-02", "8.000"),
    ] {
        ins(
            &mut c,
            "WHSE_STOCK",
            &[
                ("ITEMNO", t(item)),
                ("WHSE", pad(w, 3)),
                ("BIN", pad(bin, 6)),
                ("QTY", t(q)),
                ("LASTCOUNT", t("2026-01-10")),
            ],
        )
        .await?;
    }
    for (i, item) in items.iter().enumerate().skip(5) {
        for k in 0..(1 + (i % 2)) {
            let w = ["MAI", "EST", "WST"][(i + k) % 3];
            ins(
                &mut c,
                "WHSE_STOCK",
                &[
                    ("ITEMNO", t(item)),
                    ("WHSE", pad(w, 3)),
                    ("BIN", pad(&format!("A{:02}-{:02}", i % 20, k + 1), 6)),
                    ("QTY", t(&dec(rng.below(500_000) as i64, 3))),
                    ("LASTCOUNT", V::N),
                ],
            )
            .await?;
        }
    }

    // Orders. Anchors first, then generated in date order.
    let mut next_no = 100_001_i64;
    #[allow(
        clippy::too_many_arguments,
        reason = "one parameter per `ORDERS` column; a params struct would only rename them"
    )]
    async fn order(
        c: &mut SqliteConnection,
        no: i64,
        cust: Option<&str>,
        date: &str,
        ship: Option<&str>,
        kind: &str,
        status: &str,
        desc: Option<&str>,
        rep: Option<&str>,
        by: Option<&str>,
        lines: &[(i64, String, i64, i64, Option<String>)],
    ) -> Result<(), sqlx::Error> {
        let total: i64 = lines
            .iter()
            .map(|l| {
                let e = ext_text(l.2, l.3);
                let neg = e.starts_with('-');
                let digits: String = e.chars().filter(char::is_ascii_digit).collect();
                let v: i64 = digits.parse().unwrap();
                if neg {
                    -v
                } else {
                    v
                }
            })
            .sum();
        ins(
            c,
            "order",
            &[
                ("order_no", V::I(no)),
                ("CustNo", cust.map_or(V::N, |k| pad(k, 8))),
                ("OrderDate", t(date)),
                ("ShipDate", opt(ship)),
                ("type", t(kind)),
                ("status", t(status)),
                ("desc", opt(desc)),
                ("total", t(&money(total))),
                ("Rep", opt(rep)),
                ("EnteredBy", opt(by)),
            ],
        )
        .await?;
        for (ln, item, q, p, from) in lines {
            ins(
                c,
                "ORDLINE",
                &[
                    ("order_no", V::I(no)),
                    ("LINE_NO", V::I(*ln)),
                    ("ITEMNO", t(item)),
                    ("QTY", t(&dec(*q, 3))),
                    ("PRICE", t(&dec(*p, 4))),
                    ("UOM", t("EA")),
                    ("EXT", t(&ext_text(*q, *p))),
                    ("from", from.as_deref().map_or(V::N, |f| pad(f, 3))),
                ],
            )
            .await?;
        }
        Ok(())
    }
    let l = |n: i64, i: &str, q: i64, p: i64| (n, i.to_owned(), q, p, None::<String>);
    order(
        &mut c,
        100_001,
        Some("ACME"),
        "2025-11-03",
        None,
        "S",
        "OP",
        Some("rush"),
        Some("JMS"),
        Some("JSMITH"),
        &[
            l(1, "WIDGET-01", 2_000, 123_450),
            l(2, "GADGET-10", 1_000, 355_000),
            l(3, "BOLT-M6x20", 100_000, 725),
        ],
    )
    .await?;
    order(
        &mut c,
        100_002,
        None,
        "2025-06-14",
        Some("2025-06-15"),
        "S",
        "IN",
        None,
        None,
        Some("ADMIN"),
        &[l(1, "HEAVY-1", 1_000, 1_999_500)],
    )
    .await?;
    order(
        &mut c,
        100_003,
        Some("C0000001"),
        "2026-02-02",
        None,
        "S",
        "OP",
        Some("50% off_sale"),
        Some("OLD"),
        Some("ADMIN"),
        &[
            l(1, "WIDGET-01", 5_000, 123_450),
            l(2, "GADGET-10", 1_000, 355_000),
            l(5, "ORPHAN-1", 3_000, 20_000),
        ],
    )
    .await?;
    order(
        &mut c,
        100_004,
        Some("ACME"),
        "2025-12-01",
        None,
        "R",
        "OP",
        None,
        Some("JMS"),
        Some("JSMITH"),
        &[l(1, "WIDGET-01", -2_000, 123_450)],
    )
    .await?;
    order(
        &mut c,
        100_005,
        Some("ACME"),
        "2025-10-01",
        None,
        "Q",
        "OP",
        None,
        Some("JMS"),
        Some("JSMITH"),
        &[l(1, "GADGET-10", 4_000, 355_000)],
    )
    .await?;
    order(
        &mut c,
        100_006,
        Some("C9999999"),
        "2026-01-20",
        None,
        "S",
        "HD",
        None,
        Some("RDB"),
        Some("ADMIN"),
        &[l(1, "WIDGET-01", 1_000, 123_450)],
    )
    .await?;
    next_no = next_no.max(100_007);
    let start = days(1994, 1, 3);
    let end = days(2026, 3, 1);
    // Pareto customer choice: low index = busy.
    let shape_days = [
        days(2000, 2, 29),
        days(2024, 2, 29),
        days(1999, 12, 31),
        days(2000, 1, 1),
    ];
    let mut dates: Vec<i64> = (0..29_800)
        .map(|_| start + rng.below((end - start) as u64) as i64)
        .collect();
    dates[..200].fill(days(2025, 12, 31));
    for (k, d) in shape_days.iter().enumerate() {
        dates[200 + k] = *d;
    }
    dates.sort_unstable();
    for (idx, d) in dates.iter().enumerate() {
        let no = next_no;
        next_no += 1;
        let tied = *d == days(2025, 12, 31);
        let cash = rng.pct(3);
        let ci = ((rng.below(1993) * rng.below(1993)) / 1993) as usize;
        let (ck, cs) = &custs[ci];
        let kind = match rng.below(100) {
            0..=3 => "R",
            4..=5 => "Q",
            _ => "S",
        };
        let recent = *d > days(2025, 6, 1);
        let mut status = if recent && rng.pct(30) {
            if rng.pct(50) {
                "OP"
            } else {
                "BO"
            }
        } else if kind == "Q" {
            "OP"
        } else {
            "IN"
        };
        if cs == "H" && status == "OP" {
            status = "HD";
        }
        if kind == "Q" && status == "IN" {
            status = "CX";
        }
        let ship_ok = status == "SH" || status == "IN";
        let ship = if ship_ok {
            Some(ymd((*d + 1 + rng.below(25) as i64).min(end)))
        } else {
            None
        };
        let nlines = if tied {
            1
        } else {
            1 + (rng.below(7) as i64) * (rng.below(2) as i64 + 1) / 2
        };
        let mut lines = vec![];
        for n in 0..nlines {
            let item = if tied {
                items[10].clone()
            } else {
                items[rng.below(items.len() as u64) as usize].clone()
            };
            let q = if tied {
                3_000
            } else {
                (1 + rng.below(50) as i64) * 1_000 + (rng.below(3) as i64) * 250
            };
            let q = if kind == "R" { -q } else { q };
            let p = if tied {
                100_005
            } else {
                10_005 + (rng.below(300_000) as i64) / 5 * 5
            };
            let ln = if idx == 5 && n == 0 {
                32_767
            } else if idx % 20 == 0 && n > 0 {
                n + 1 + 2
            } else {
                n + 1
            };
            lines.push((
                ln,
                item,
                q,
                p,
                if rng.pct(40) {
                    Some(["MAI", "EST", "WST"][rng.below(3) as usize].to_owned())
                } else {
                    None
                },
            ));
        }
        let desc = match rng.below(40) {
            0 => Some("100% rush_job".to_owned()),
            1 => Some("it's \"quoted\" \\ slash".to_owned()),
            2 => Some(String::new()),
            3 => Some("   ".to_owned()),
            _ => None,
        };
        let (cust, rep) = if cash {
            (None, None)
        } else {
            (Some(ck.as_str()), Some(format!("R{:02}", rng.below(20))))
        };
        let ship_s = ship.as_deref();
        order(
            &mut c,
            no,
            cust,
            &ymd(*d),
            ship_s,
            kind,
            status,
            desc.as_deref(),
            rep.as_deref(),
            Some("USER01"),
            &lines,
        )
        .await?;
    }
    let max_no = next_no - 1;
    ins(
        &mut c,
        "NEXTNUM",
        &[("key", t("ORDER")), ("value", V::I(max_no + 1))],
    )
    .await?;
    ins(
        &mut c,
        "NEXTNUM",
        &[("key", t("INVOICE")), ("value", V::I(500_000))],
    )
    .await?;
    ins(
        &mut c,
        "NEXTNUM",
        &[("key", t("RMA")), ("value", V::I(9_001))],
    )
    .await?;

    // Notes.
    let note = |ty: &str, key: String, seq: i64, text: String| -> Vec<(&'static str, V)> {
        vec![
            ("NOTE_TYPE", t(ty)),
            ("NOTE_KEY", V::T(key)),
            ("SEQ", V::I(seq)),
            ("TEXT", V::T(text)),
            ("EnteredBy", t("ADMIN")),
            ("NoteDate", t("2026-01-05")),
        ]
    };
    for s in 1..=3 {
        ins(
            &mut c,
            "NOTES",
            &note("C", "ACME".into(), s, format!("acme note {s}")),
        )
        .await?;
    }
    ins(
        &mut c,
        "NOTES",
        &note("C", "C0000002".into(), 1, "first".into()),
    )
    .await?;
    ins(
        &mut c,
        "NOTES",
        &note("C", "C0000002".into(), 2, "second".into()),
    )
    .await?;
    ins(
        &mut c,
        "NOTES",
        &note("O", "100001".into(), 1, "ship early".into()),
    )
    .await?;
    ins(
        &mut c,
        "NOTES",
        &note("O", "100001".into(), 2, "call first \u{1F4E6}".into()),
    )
    .await?;
    ins(
        &mut c,
        "NOTES",
        &note("O", "100004".into(), 1, "damaged".into()),
    )
    .await?;
    ins(
        &mut c,
        "NOTES",
        &note("I", "WIDGET-01".into(), 1, "discontinue 2027".into()),
    )
    .await?;
    ins(
        &mut c,
        "NOTES",
        &note("I", "GADGET-10".into(), 1, "gadget note".into()),
    )
    .await?;
    ins(
        &mut c,
        "NOTES",
        &note("C", "C0000003".into(), 32_767, "max seq".into()),
    )
    .await?;
    for i in 0..400 {
        let ci = 7 + rng.below(1900) as usize;
        let key = custs[ci].0.clone();
        ins(
            &mut c,
            "NOTES",
            &note("C", key, 1 + (i / 400), format!("cust {i} 100%_x 'q'")),
        )
        .await
        .ok();
        let no = 100_007 + rng.below((max_no - 100_007) as u64) as i64;
        ins(
            &mut c,
            "NOTES",
            &note("O", no.to_string(), 1, format!("order note {i}")),
        )
        .await
        .ok();
    }

    // Audit.
    let audit = |d: &str,
                 tm: &str,
                 who: Option<&str>,
                 tbl: &str,
                 a: &str,
                 k: &str|
     -> Vec<(&'static str, V)> {
        vec![
            ("TS_DATE", t(d)),
            ("TS_TIME", t(tm)),
            ("UserID", opt(who)),
            ("TABLE_NAME", t(tbl)),
            ("ACTION", t(a)),
            ("KEYVAL", t(k)),
        ]
    };
    ins(
        &mut c,
        "AUDITLOG",
        &audit(
            "2019-05-02",
            "090000",
            Some("ADMIN"),
            "CUSTMAST",
            "A",
            "ACME",
        ),
    )
    .await?;
    ins(
        &mut c,
        "AUDITLOG",
        &audit(
            "2019-05-02",
            "101500",
            Some("JSMITH"),
            "CUSTMAST",
            "C",
            "ACME",
        ),
    )
    .await?;
    ins(
        &mut c,
        "AUDITLOG",
        &audit(
            "2019-05-02",
            "103015",
            Some("JSMITH"),
            "CUSTMAST",
            "C",
            "ACME",
        ),
    )
    .await?;
    ins(
        &mut c,
        "AUDITLOG",
        &audit(
            "2019-05-02",
            "103015",
            Some("JSMITH"),
            "CUSTMAST",
            "C",
            "ACME",
        ),
    )
    .await?;
    for i in 0..5 {
        ins(
            &mut c,
            "AUDITLOG",
            &audit(
                "1997-06-01",
                &format!("1{i}0000"),
                None,
                "ITEM",
                "C",
                "OLD-1",
            ),
        )
        .await?;
    }
    ins(
        &mut c,
        "AUDITLOG",
        &audit("1998-12-31", "235959", None, "ITEM", "D", "WIDGET-01"),
    )
    .await?;
    for i in 0..49_000 {
        let d = ymd(days(1999, 1, 1) + rng.below(9_000) as i64);
        let tm = format!(
            "{:02}{:02}{:02}",
            rng.below(24),
            rng.below(60),
            rng.below(60)
        );
        let row = audit(
            &d,
            &tm,
            Some("USER01"),
            "order",
            "C",
            &(100_007 + (i % 20_000)).to_string(),
        );
        ins(&mut c, "AUDITLOG", &row).await?;
        if i % 100 == 0 {
            ins(&mut c, "AUDITLOG", &row).await?;
        }
    }
    sqlx::query("COMMIT").execute(&mut c).await?;
    Ok(())
}
