//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1) for commerce.
//! Everything is generated in memory first (so counters, ledger sums and order totals are
//! consistent by construction), then inserted table by table in FK order.
//! Timestamps are written as `YYYY-MM-DD HH:MM:SS.ffffff` (the text form ActiveRecord reads);
//! decimals are bound as text so the NUMERIC column affinity converts them.

use chrono::{Duration, NaiveDate, NaiveDateTime};
use rust_decimal::{Decimal, RoundingStrategy};
use sqlx::{Connection, SqliteConnection};
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;

pub fn now() -> NaiveDateTime {
    dt(2025, 11, 28, 14, 0, 0, 0)
}

pub fn dt(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, us: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, mo, d)
        .unwrap()
        .and_hms_micro_opt(h, mi, s, us)
        .unwrap()
}

pub fn ts(t: NaiveDateTime) -> String {
    t.format(if t.and_utc().timestamp_subsec_micros() == 0 {
        "%Y-%m-%d %H:%M:%S"
    } else {
        "%Y-%m-%d %H:%M:%S%.6f"
    })
    .to_string()
}

pub fn dec(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

pub fn round2(d: Decimal) -> Decimal {
    d.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

pub fn d2(d: Decimal) -> String {
    let r = round2(d);
    if r.is_zero() {
        "0.00".to_string()
    } else {
        format!("{r:.2}")
    }
}

/// Discount of one order (pricing rule 4).
#[derive(Clone, Copy)]
pub enum Disc {
    Percent(Decimal),
    Fixed(Decimal),
}

/// Result of pricing one line (rules 3-5).
#[derive(Clone, Copy)]
pub struct Priced {
    pub gross: Decimal,
    pub discount: Decimal,
    pub total: Decimal,
    pub tax: Decimal,
}

/// `lines` = (quantity, unit_price, tax_rate) in line order.
pub fn price_lines(lines: &[(i64, Decimal, Decimal)], disc: Option<Disc>) -> Vec<Priced> {
    let gross: Vec<Decimal> = lines
        .iter()
        .map(|(q, u, _)| Decimal::from(*q) * *u)
        .collect();
    let subtotal: Decimal = gross.iter().copied().sum();
    let mut discs = vec![Decimal::ZERO; lines.len()];
    match disc {
        Some(Disc::Percent(p)) => {
            for (i, g) in gross.iter().enumerate() {
                discs[i] = round2(*g * p / Decimal::from(100));
            }
        }
        Some(Disc::Fixed(a)) if !subtotal.is_zero() => {
            let a = a.min(subtotal);
            let mut acc = Decimal::ZERO;
            for i in 0..lines.len() {
                if i + 1 == lines.len() {
                    discs[i] = a - acc;
                } else {
                    discs[i] = round2(a * gross[i] / subtotal);
                    acc += discs[i];
                }
            }
        }
        _ => {}
    }
    lines
        .iter()
        .enumerate()
        .map(|(i, (_, _, rate))| {
            let total = gross[i] - discs[i];
            Priced {
                gross: gross[i],
                discount: discs[i],
                total,
                tax: round2(total * *rate),
            }
        })
        .collect()
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as u64) as i64
    }
    fn pct(&mut self, p: u64) -> bool {
        self.below(100) < p
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[derive(Clone)]
enum Arg {
    I(i64),
    S(String),
    OI(Option<i64>),
    OS(Option<String>),
    B(bool),
}
fn i(v: i64) -> Arg {
    Arg::I(v)
}
fn s(v: &str) -> Arg {
    Arg::S(v.to_string())
}
fn st(v: String) -> Arg {
    Arg::S(v)
}
fn oi(v: Option<i64>) -> Arg {
    Arg::OI(v)
}
fn os(v: Option<&str>) -> Arg {
    Arg::OS(v.map(str::to_string))
}
fn ots(v: Option<NaiveDateTime>) -> Arg {
    Arg::OS(v.map(ts))
}
fn t(v: NaiveDateTime) -> Arg {
    Arg::S(ts(v))
}
fn dd(v: Decimal) -> Arg {
    Arg::S(d2(v))
}

type Row = Vec<Arg>;

#[derive(Default)]
struct Tables {
    warehouses: Vec<Row>,
    customers: Vec<CustomerRow>,
    addresses: Vec<Row>,
    products: Vec<Row>,
    variants: Vec<Row>,
    levels: Vec<(i64, i64, i64)>, // id, variant, warehouse
    codes: Vec<CodeRow>,
    orders: Vec<Row>,
    lines: Vec<Row>,
    payments: Vec<Row>,
    movs: Vec<Row>,
    order_discounts: Vec<Row>,
}

#[derive(Clone)]
struct Var {
    id: i64,
    sku: String,
    title: String, // product title (snapshot)
    price: Decimal,
}

#[derive(Clone)]
struct LineSpec {
    variant: Option<i64>,
    sku: String,
    title: String,
    qty: i64,
    unit: Decimal,
    rate: Decimal,
    level: Option<i64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Mv {
    None,
    Reserved,
    Shipped,
    Cancelled,
}

#[derive(Clone)]
struct PaySpec {
    kind: &'static str,
    status: &'static str,
    amount: Option<Decimal>, // None = order total
    error: Option<&'static str>,
}
fn pay(kind: &'static str, status: &'static str) -> PaySpec {
    PaySpec {
        kind,
        status,
        amount: None,
        error: None,
    }
}

#[derive(Clone)]
struct OrderSpec {
    id: i64,
    customer: Option<i64>,
    email: String,
    status: &'static str,
    number: String,
    placed: Option<NaiveDateTime>,
    created: NaiveDateTime,
    lines: Vec<LineSpec>,
    code: Option<i64>,
    shipping: Decimal,
    pays: Vec<PaySpec>,
    idem: Option<String>,
    ship_addr: Option<i64>,
    note: Option<String>,
    cancelled_at: Option<NaiveDateTime>,
    mode: Mv,
    event_at: Option<NaiveDateTime>, // ship / release instant
    refunded: Decimal,
}

struct Ctx {
    t: Tables,
    code_defs: HashMap<i64, Disc>,
    code_used: BTreeMap<i64, i64>,
    cust_stats: BTreeMap<i64, (i64, Decimal)>,
    line_id: i64,
    pay_id: i64,
    // phase movements: (level, delta, reason, order, note, at)
    phase_movs: Vec<PhaseMov>,
    // per-level sums (on_hand, reserved) from order movements of the phase
    sums: BTreeMap<i64, (i64, i64)>,
}

impl Ctx {
    fn mov(&mut self, level: i64, delta: i64, reason: &'static str, order: i64, at: NaiveDateTime) {
        let e = self.sums.entry(level).or_default();
        match reason {
            "reserve" | "release" => e.1 += delta,
            _ => e.0 += delta,
        }
        self.phase_movs
            .push((level, delta, reason, Some(order), None, at));
    }

    fn order(&mut self, o: OrderSpec) {
        let priced = price_lines(
            &o.lines
                .iter()
                .map(|l| (l.qty, l.unit, l.rate))
                .collect::<Vec<_>>(),
            o.code.and_then(|c| self.code_defs.get(&c).copied()),
        );
        let subtotal: Decimal = priced.iter().map(|p| p.gross).sum();
        let disc_total: Decimal = priced.iter().map(|p| p.discount).sum();
        let tax_total: Decimal = priced.iter().map(|p| p.tax).sum();
        let total = subtotal - disc_total + o.shipping + tax_total;
        let placed = o.placed;
        self.t.orders.push(vec![
            i(o.id),
            st(o.number.clone()),
            oi(o.customer),
            st(o.email.clone()),
            s(o.status),
            s("USD"),
            dd(subtotal),
            dd(disc_total),
            dd(o.shipping),
            dd(tax_total),
            dd(total),
            dd(o.refunded),
            Arg::OS(o.idem.clone()),
            oi(o.ship_addr),
            Arg::OS(o.note.clone()),
            ots(placed),
            ots(o.cancelled_at),
            i(0),
            t(o.created),
            t(o.created),
        ]);
        for (l, p) in o.lines.iter().zip(&priced) {
            self.line_id += 1;
            self.t.lines.push(vec![
                i(self.line_id),
                i(o.id),
                oi(l.variant),
                st(l.sku.clone()),
                st(l.title.clone()),
                i(l.qty),
                dd(l.unit),
                dd(p.discount),
                st(format!("{:.6}", l.rate)),
                dd(p.total),
                dd(p.tax),
                t(o.created),
                t(o.created),
            ]);
        }
        // payments
        let mut first_auth: Option<i64> = None;
        let mut last_capture: Option<i64> = None;
        let pay_at = o.placed.unwrap_or(o.created);
        for p in &o.pays {
            self.pay_id += 1;
            let id = self.pay_id;
            let parent = match p.kind {
                "capture" | "void" => first_auth,
                "refund" => last_capture,
                _ => None,
            };
            if p.kind == "authorization" && first_auth.is_none() && p.status == "succeeded" {
                first_auth = Some(id);
            }
            if p.kind == "capture" && p.status == "succeeded" {
                last_capture = Some(id);
            }
            let amount = p.amount.unwrap_or(total);
            let gref = if p.status == "failed" {
                None
            } else {
                Some(format!("ch_{id}"))
            };
            self.t.payments.push(vec![
                i(id),
                i(o.id),
                s(p.kind),
                s(p.status),
                dd(amount),
                s("stripe"),
                Arg::OS(gref),
                os(p.error),
                oi(parent),
                t(pay_at),
                t(pay_at),
            ]);
        }
        // discount use
        if let Some(c) = o.code {
            *self.code_used.entry(c).or_default() += 1;
            self.t
                .order_discounts
                .push(vec![i(o.id), i(c), dd(disc_total)]);
        }
        // movements
        if o.mode != Mv::None {
            let at = placed.unwrap_or(o.created);
            let later = o.event_at.unwrap_or(at + Duration::hours(1));
            for l in o.lines.iter().filter(|l| l.level.is_some()) {
                let lv = l.level.unwrap();
                self.mov(lv, l.qty, "reserve", o.id, at);
                match o.mode {
                    Mv::Shipped => {
                        self.mov(lv, -l.qty, "ship", o.id, later);
                        self.mov(lv, -l.qty, "release", o.id, later);
                    }
                    Mv::Cancelled => self.mov(lv, -l.qty, "release", o.id, later),
                    _ => {}
                }
            }
        }
        // customer counters (inv10)
        if let Some(c) = o.customer {
            let e = self.cust_stats.entry(c).or_default();
            if o.status != "cancelled" {
                e.0 += 1;
            }
            if matches!(
                o.status,
                "paid" | "fulfilled" | "partially_refunded" | "refunded"
            ) {
                e.1 += total - o.refunded;
            }
        }
    }

    /// Move the phase's movements into the table: `receives` (level, qty) first, then orders'.
    fn flush_movs(&mut self, base: i64, receives: &[(i64, i64)]) {
        let mut id = base;
        let at = dt(2025, 1, 1, 0, 0, 0, 0);
        for (lv, q) in receives {
            if *q != 0 {
                self.t.movs.push(vec![
                    i(id),
                    i(*lv),
                    i(*q),
                    s("receive"),
                    Arg::OI(None),
                    Arg::OS(None),
                    t(at),
                ]);
                id += 1;
            }
        }
        for (lv, d, reason, order, note, at) in std::mem::take(&mut self.phase_movs) {
            self.t.movs.push(vec![
                i(id),
                i(lv),
                i(d),
                s(reason),
                oi(order),
                Arg::OS(note),
                t(at),
            ]);
            id += 1;
        }
    }
}

pub fn lookup_title(sku: &str) -> String {
    sku.to_string()
}

type CustomerRow = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
    Option<i64>,
    NaiveDateTime,
);
type CodeRow = (
    i64,
    String,
    String,
    Option<Decimal>,
    Option<Decimal>,
    Option<Decimal>,
    Option<i64>,
    NaiveDateTime,
    Option<NaiveDateTime>,
    NaiveDateTime,
);
type PhaseMov = (
    i64,
    i64,
    &'static str,
    Option<i64>,
    Option<String>,
    NaiveDateTime,
);
type AnchorCust = (
    i64,
    &'static str,
    &'static str,
    Option<&'static str>,
    bool,
    Option<i64>,
);
type AnchorProd = (
    i64,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<i64>,
);
type AnchorVar = (
    i64,
    i64,
    &'static str,
    &'static str,
    i64,
    Option<&'static str>,
    Option<NaiveDateTime>,
);
type AnchorCode = (
    i64,
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
    Option<i64>,
    NaiveDateTime,
    Option<NaiveDateTime>,
);
type ShapeProd = (
    i64,
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    &'static str,
    Option<i64>,
);

struct Level {
    id: i64,
}

/// Seed `url` (a `sqlite:` URL whose schema Loco's migrations already created).
pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    let _ = scale;
    let mut rng = Rng(0x9E3779B97F4A7C15 ^ seed.wrapping_mul(0xD1B54A32D192ED03));
    let created_2023 = dt(2023, 1, 1, 0, 0, 0, 0);
    let mut c = Ctx {
        t: Tables::default(),
        code_defs: HashMap::new(),
        code_used: BTreeMap::new(),
        cust_stats: BTreeMap::new(),
        line_id: 0,
        pay_id: 0,
        phase_movs: vec![],
        sums: BTreeMap::new(),
    };
    let now = now();

    // ---- warehouses (anchors)
    let wh_created = dt(2020, 1, 1, 0, 0, 0, 0);
    for (id, code, name, active, prio) in [
        (1, "EWR", "Newark", true, 10),
        (2, "LAX", "Los Angeles", true, 20),
        (3, "OLD", "Old Depot", false, 5),
    ] {
        c.t.warehouses.push(vec![
            i(id),
            s(code),
            s(name),
            s("US"),
            Arg::B(active),
            i(prio),
            t(wh_created),
            t(wh_created),
        ]);
    }

    // ---- customers, addresses (anchors)
    let cust_created = |id: i64| dt(2021, 1, 1, 0, 0, 0, 0) + Duration::days(id);
    let anchor_custs: [AnchorCust; 5] = [
        (1, "alice@shop.test", "Alice", Some("Adams"), true, Some(1)),
        (2, "bob@shop.test", "Bob", Some("Brown"), false, Some(2)),
        (3, "carol@shop.test", "Carol", Some("Cruz"), false, Some(3)),
        (
            4,
            "Carol.Cruz@Shop.test",
            "Carol",
            Some("Cruz"),
            true,
            Some(4),
        ),
        (5, "zoe@shop.test", "Zoë", None, false, None),
    ];
    for (id, email, first, last, mk, def) in anchor_custs {
        c.t.customers.push((
            id,
            email.into(),
            Some(first.into()),
            last.map(Into::into),
            None,
            mk,
            def,
            cust_created(id),
        ));
    }
    let addr_created = dt(2021, 1, 1, 0, 0, 0, 0);
    let addr = |id: i64,
                cust: Option<i64>,
                name: &str,
                l1: &str,
                l2: Option<&str>,
                city: &str,
                region: &str,
                zip: &str,
                cc: &str|
     -> Row {
        vec![
            i(id),
            oi(cust),
            s(name),
            s(l1),
            os(l2),
            s(city),
            s(region),
            s(zip),
            s(cc),
            t(addr_created),
            t(addr_created),
        ]
    };
    c.t.addresses.push(addr(
        1,
        Some(1),
        "Alice Adams",
        "1 Market St",
        None,
        "Newark",
        "NJ",
        "07102",
        "US",
    ));
    c.t.addresses.push(addr(
        2,
        Some(2),
        "Bob Brown",
        "2 Sunset Blvd",
        None,
        "Los Angeles",
        "CA",
        "90001",
        "US",
    ));
    c.t.addresses.push(addr(
        3,
        Some(3),
        "Carol Cruz",
        "3 Congress Ave",
        None,
        "Austin",
        "TX",
        "78701",
        "US",
    ));
    c.t.addresses.push(addr(
        4,
        Some(4),
        "Carol Cruz",
        "3 Congress Ave",
        None,
        "Austin",
        "TX",
        "78701",
        "US",
    ));
    c.t.addresses.push(addr(
        5,
        None,
        "Guest Buyer",
        "5 Burnside St",
        None,
        "Portland",
        "OR",
        "97201",
        "US",
    ));
    c.t.addresses.push(addr(
        6,
        Some(4),
        "Carol Cruz",
        "6 Lamar Blvd",
        Some("Apt 4"),
        "Austin",
        "TX",
        "78701",
        "US",
    ));

    // ---- products / variants (anchors)
    let pub_at = dt(2023, 1, 1, 0, 0, 0, 0);
    // id, handle, title, status, vendor, price, compare
    let prods: [AnchorProd; 8] = [
        (
            1,
            "classic-tee",
            "Classic Tee",
            "active",
            "Acme Apparel",
            "25.00",
            Some(3000),
        ),
        (
            2,
            "coffee-mug",
            "Coffee Mug",
            "active",
            "Acme Home",
            "12.50",
            None,
        ),
        (
            3,
            "retired-hat",
            "Retired Hat",
            "archived",
            "Acme Apparel",
            "19.99",
            Some(1999),
        ),
        (
            4,
            "free-sticker",
            "Free Sticker",
            "active",
            "Acme Home",
            "0.00",
            None,
        ),
        (
            5,
            "golden-yacht",
            "Golden Yacht",
            "active",
            "Luxe",
            "9999999999.99",
            None,
        ),
        (
            6,
            "penny-candy",
            "Penny Candy",
            "active",
            "Sweets Co",
            "0.05",
            Some(6),
        ),
        (
            7,
            "draft-thing",
            "Draft Thing",
            "draft",
            "Acme Home",
            "10.00",
            None,
        ),
        (
            8,
            "sale-socks",
            "Sale Socks",
            "active",
            "Acme Apparel",
            "8.00",
            Some(1000),
        ),
    ];
    let mut prod_title: HashMap<i64, String> = HashMap::new();
    let mut prod_price: HashMap<i64, Decimal> = HashMap::new();
    for (id, handle, title, status, vendor, price, cmp) in prods {
        prod_title.insert(id, title.to_string());
        prod_price.insert(id, dec(price));
        let published = if status == "draft" {
            None
        } else {
            Some(pub_at)
        };
        c.t.products.push(vec![
            i(id),
            s(handle),
            s(title),
            Arg::OS(None),
            s(status),
            s(vendor),
            Arg::OS(None),
            s(price),
            oi(cmp),
            Arg::OS(None),
            Arg::OS(None),
            ots(published),
            i(0),
            t(created_2023),
            t(created_2023),
        ]);
    }
    // id, product, sku, title, position, price_override, discontinued
    let vars: [AnchorVar; 11] = [
        (1, 1, "TEE-S", "Small", 1, None, None),
        (2, 1, "TEE-M", "Medium", 2, None, None),
        (3, 1, "TEE-L", "Large", 3, Some("27.00"), None),
        (4, 2, "MUG-1", "Default", 1, None, None),
        (
            5,
            3,
            "HAT-1",
            "Default",
            1,
            None,
            Some(dt(2024, 1, 1, 0, 0, 0, 0)),
        ),
        (6, 4, "STICKER-1", "Default", 1, None, None),
        (7, 5, "YACHT-1", "Default", 1, None, None),
        (8, 6, "CANDY-1", "Default", 1, None, None),
        (9, 7, "DRAFT-1", "Default", 1, None, None),
        (
            10,
            1,
            "TEE-XL",
            "Extra Large",
            4,
            None,
            Some(dt(2025, 6, 1, 0, 0, 0, 0)),
        ),
        (11, 8, "SOCKS-1", "Default", 1, None, None),
    ];
    let mut var_by_sku: HashMap<String, Var> = HashMap::new();
    for (id, p, sku, title, pos, ov, disc) in vars {
        c.t.variants.push(vec![
            i(id),
            i(p),
            s(sku),
            s(title),
            Arg::OS(ov.map(str::to_string)),
            i(pos),
            Arg::OI(None),
            Arg::OS(None),
            ots(disc),
            t(created_2023),
            t(created_2023),
        ]);
        var_by_sku.insert(
            sku.to_string(),
            Var {
                id,
                sku: sku.into(),
                title: prod_title[&p].clone(),
                price: ov.map(dec).unwrap_or(prod_price[&p]),
            },
        );
    }

    // ---- inventory levels (anchors): id, variant, warehouse, target on_hand, target reserved
    let anchor_levels: [(i64, i64, i64, i64, i64); 12] = [
        (1, 1, 1, 10, 0),
        (2, 1, 2, 5, 2),
        (3, 2, 1, 50, 4),
        (4, 3, 2, 20, 0),
        (5, 4, 1, 100, 1),
        (6, 4, 2, 0, 0),
        (7, 6, 1, 1000, 4),
        (8, 7, 2, 3, 0),
        (9, 8, 1, 500, 0),
        (10, 1, 3, 99, 0),
        (11, 10, 1, 0, 0),
        (12, 11, 1, 40, 0),
    ];
    for (id, v, w, _, _) in anchor_levels {
        c.t.levels.push((id, v, w));
    }

    // ---- discount codes (anchors)
    let codes_created = dt(2024, 12, 1, 0, 0, 0, 0);
    let anchor_codes: [AnchorCode; 6] = [
        (
            1,
            "BlackFriday",
            "percent",
            Some("20.00"),
            None,
            None,
            None,
            dt(2025, 11, 28, 0, 0, 0, 0),
            Some(dt(2025, 12, 2, 0, 0, 0, 0)),
        ),
        (
            2,
            "TENOFF",
            "fixed",
            None,
            Some("10.00"),
            Some("50.00"),
            None,
            dt(2025, 1, 1, 0, 0, 0, 0),
            None,
        ),
        (
            3,
            "ONCE",
            "fixed",
            None,
            Some("5.00"),
            None,
            Some(1),
            dt(2025, 1, 1, 0, 0, 0, 0),
            None,
        ),
        (
            4,
            "SUMMER24",
            "percent",
            Some("15.00"),
            None,
            None,
            None,
            dt(2024, 6, 1, 0, 0, 0, 0),
            Some(dt(2024, 9, 1, 0, 0, 0, 0)),
        ),
        (
            5,
            "FUTURE",
            "fixed",
            None,
            Some("3.00"),
            None,
            None,
            dt(2025, 12, 25, 0, 0, 0, 0),
            None,
        ),
        (
            6,
            "MAXED",
            "fixed",
            None,
            Some("1.00"),
            None,
            Some(3),
            dt(2025, 1, 1, 0, 0, 0, 0),
            None,
        ),
    ];
    for (id, code, kind, pct, amt, min, lim, starts, ends) in anchor_codes {
        c.t.codes.push((
            id,
            code.into(),
            kind.into(),
            pct.map(dec),
            amt.map(dec),
            min.map(dec),
            lim,
            starts,
            ends,
            codes_created,
        ));
        c.code_defs.insert(
            id,
            if kind == "percent" {
                Disc::Percent(dec(pct.unwrap()))
            } else {
                Disc::Fixed(dec(amt.unwrap()))
            },
        );
    }

    // ---- anchor orders
    let rate = dec("0.088750");
    let vline = |sku: &str, qty: i64, level: Option<i64>| -> LineSpec {
        let v = &var_by_sku[sku];
        LineSpec {
            variant: Some(v.id),
            sku: v.sku.clone(),
            title: v.title.clone(),
            qty,
            unit: v.price,
            rate,
            level,
        }
    };
    let ord = |id: i64,
               cust: Option<i64>,
               email: &str,
               status: &'static str,
               placed: Option<NaiveDateTime>,
               lines: Vec<LineSpec>,
               code: Option<i64>,
               shipping: &str,
               pays: Vec<PaySpec>,
               mode: Mv| OrderSpec {
        id,
        customer: cust,
        email: email.into(),
        status,
        number: format!("#{}", 1000 + id),
        placed,
        created: placed.unwrap_or(dt(2019, 6, 1, 0, 0, 0, 0)),
        lines,
        code,
        shipping: dec(shipping),
        pays,
        idem: None,
        ship_addr: cust.filter(|&x| x <= 4),
        note: None,
        cancelled_at: None,
        mode,
        event_at: None,
        refunded: Decimal::ZERO,
    };
    let h = Duration::hours;
    c.order(ord(
        1,
        Some(1),
        "alice@shop.test",
        "pending",
        Some(now - h(2)),
        vec![vline("MUG-1", 1, Some(5)), vline("TEE-M", 2, Some(3))],
        None,
        "5.00",
        vec![pay("authorization", "succeeded")],
        Mv::Reserved,
    ));
    c.order(ord(
        2,
        Some(2),
        "bob@shop.test",
        "paid",
        Some(now - Duration::days(1)),
        vec![vline("TEE-M", 2, Some(3))],
        None,
        "0.00",
        vec![
            pay("authorization", "succeeded"),
            PaySpec {
                kind: "capture",
                status: "failed",
                amount: None,
                error: Some("gateway_timeout"),
            },
            pay("capture", "succeeded"),
        ],
        Mv::Reserved,
    ));
    let t3 = dt(2025, 11, 1, 10, 0, 0, 0);
    let mut o3 = ord(
        3,
        Some(1),
        "alice@shop.test",
        "fulfilled",
        Some(t3),
        vec![vline("TEE-L", 1, Some(4)), vline("TEE-XL", 1, Some(11))],
        Some(6),
        "5.00",
        vec![
            pay("authorization", "succeeded"),
            pay("capture", "succeeded"),
        ],
        Mv::Shipped,
    );
    o3.event_at = Some(t3 + Duration::days(1));
    c.order(o3);
    let t4 = dt(2025, 11, 2, 10, 0, 0, 0);
    let mut o4 = ord(
        4,
        Some(2),
        "bob@shop.test",
        "partially_refunded",
        Some(t4),
        vec![vline("MUG-1", 2, Some(5))],
        Some(6),
        "5.00",
        vec![
            pay("authorization", "succeeded"),
            pay("capture", "succeeded"),
            PaySpec {
                kind: "refund",
                status: "succeeded",
                amount: Some(dec("5.00")),
                error: None,
            },
        ],
        Mv::Shipped,
    );
    o4.event_at = Some(t4 + Duration::days(1));
    o4.refunded = dec("5.00");
    c.order(o4);
    let t5 = dt(2025, 11, 3, 10, 0, 0, 0);
    let mut o5 = ord(
        5,
        Some(1),
        "alice@shop.test",
        "cancelled",
        Some(t5),
        vec![vline("CANDY-1", 3, Some(9))],
        Some(6),
        "0.00",
        vec![pay("authorization", "succeeded"), pay("void", "succeeded")],
        Mv::Cancelled,
    );
    o5.cancelled_at = Some(dt(2025, 11, 3, 11, 0, 0, 0));
    o5.event_at = o5.cancelled_at;
    c.order(o5);
    let mut o6 = ord(
        6,
        Some(3),
        "carol@shop.test",
        "fulfilled",
        None,
        vec![LineSpec {
            variant: None,
            sku: "OLD-SKU-9".into(),
            title: "Vintage Cap".into(),
            qty: 1,
            unit: dec("19.99"),
            rate: Decimal::ZERO,
            level: None,
        }],
        None,
        "0.00",
        vec![],
        Mv::None,
    );
    o6.number = "IMP-000042".into();
    o6.ship_addr = None;
    c.order(o6);
    let mut o7 = ord(
        7,
        None,
        "guest@example.test",
        "paid",
        Some(now - h(5)),
        vec![vline("STICKER-1", 3, Some(7))],
        None,
        "2.00",
        vec![
            pay("authorization", "succeeded"),
            pay("capture", "succeeded"),
        ],
        Mv::Reserved,
    );
    o7.idem = Some("idem-abc".into());
    o7.ship_addr = Some(5);
    c.order(o7);
    c.order(ord(
        8,
        Some(1),
        "alice@shop.test",
        "pending",
        Some(now - Duration::days(8)),
        vec![vline("STICKER-1", 1, Some(7))],
        None,
        "0.00",
        vec![PaySpec {
            kind: "authorization",
            status: "failed",
            amount: None,
            error: Some("card_declined"),
        }],
        Mv::Reserved,
    ));
    c.order(ord(
        9,
        Some(2),
        "bob@shop.test",
        "pending",
        Some(now - h(3)),
        vec![vline("TEE-S", 2, Some(2))],
        None,
        "5.00",
        vec![pay("authorization", "succeeded")],
        Mv::Reserved,
    ));

    // anchor receives sized so the final on_hand matches the table
    let receives: Vec<(i64, i64)> = anchor_levels
        .iter()
        .map(|(id, _, _, oh, rs)| {
            let (soh, srs) = c.sums.get(id).copied().unwrap_or((0, 0));
            debug_assert_eq!(*rs, srs, "reserved mismatch on level {id}");
            (*id, *oh - soh)
        })
        .collect();
    c.flush_movs(1, &receives);
    c.sums.clear();

    // ================= shape rows (ids 100-999) =================
    c.line_id = 99;
    c.pay_id = 99;
    // shape products 100-109 (json, unicode, str, int/dec shapes)
    let shape_prods: [ShapeProd; 10] = [
        (
            100,
            "shape-json-null",
            "Zoë Mug",
            Some(""),
            None,
            "10.10",
            None,
        ),
        (
            101,
            "shape-json-nulltext",
            "Zoë Mug NFD",
            Some("   "),
            Some("null"),
            "0.01",
            Some(-1),
        ),
        (
            102,
            "shape-json-empty",
            "Tokyo 東京都 Tee",
            Some("50% off_deal"),
            Some("{}"),
            "0.00",
            None,
        ),
        (
            103,
            "shape-json-nested",
            "Party 🎉 Hat",
            Some("He said \"hi\" & O'Neil"),
            Some("{\"a\":{\"b\":[1,2,{\"c\":null}]},\"tags\":[\"x\",\"y\"]}"),
            "99.99",
            Some(2147483647),
        ),
        (
            104,
            "shape-json-bigint",
            "Plain Item",
            Some("C:\\temp\\x"),
            Some("{\"big\":9007199254740993}"),
            "1.00",
            None,
        ),
        (105, "shape-rtl", "פריט עברי", None, None, "5.50", None),
        (
            106,
            "shape-trailing-zero",
            "Trailing Zero",
            None,
            None,
            "10.10",
            None,
        ),
        (107, "shape-bounds", "Bounds Item", None, None, "0.01", None),
        (
            108,
            "shape-percent",
            "100% Cotton_Tee",
            Some("a%b_c"),
            None,
            "7.77",
            None,
        ),
        (
            109,
            "shape-quotes",
            "O'Reilly \"Guide\"",
            Some("it's"),
            None,
            "15.00",
            None,
        ),
    ];
    for (id, handle, title, desc, meta, price, cmp) in shape_prods {
        c.t.products.push(vec![
            i(id),
            s(handle),
            s(title),
            Arg::OS(desc.map(str::to_string)),
            s("active"),
            s("Shape Co"),
            Arg::OS(None),
            s(price),
            oi(cmp),
            Arg::OS(None),
            Arg::OS(meta.map(str::to_string)),
            t(pub_at + Duration::days(id)),
            i(0),
            t(created_2023),
            t(created_2023),
        ]);
        prod_title.insert(id, title.to_string());
        prod_price.insert(id, dec(price));
    }
    // variants 100-109: SKU-UP-00..09 on product 8; 110-119: one per shape product
    for n in 0..10i64 {
        c.t.variants.push(vec![
            i(100 + n),
            i(8),
            st(format!("SKU-UP-{n:02}")),
            st(format!("Upsert seed {n}")),
            Arg::OS(None),
            i(100 + n),
            Arg::OI(None),
            Arg::OS(None),
            Arg::OS(None),
            t(created_2023),
            t(created_2023),
        ]);
    }
    for n in 0..10i64 {
        let p = 100 + n;
        let sku = format!("SHP-{n:02}");
        c.t.variants.push(vec![
            i(110 + n),
            i(p),
            st(sku.clone()),
            s("Default"),
            Arg::OS(None),
            i(1),
            Arg::OI(None),
            Arg::OS(None),
            Arg::OS(None),
            t(created_2023),
            t(created_2023),
        ]);
        var_by_sku.insert(
            sku.clone(),
            Var {
                id: 110 + n,
                sku,
                title: prod_title[&p].clone(),
                price: prod_price[&p],
            },
        );
    }
    // level 100: on_hand 2147483647
    c.t.levels.push((100, 117, 1));
    let shape_receives = [(100i64, 2147483647i64)];
    // shape customers 100-119 (ties), 120-159 null heavy, 160-163 unicode
    for id in 100..=119 {
        c.t.customers.push((
            id,
            format!("tie-{id}@shape.test"),
            Some(format!("Tie{id}")),
            Some("Same".into()),
            None,
            false,
            None,
            cust_created(id),
        ));
    }
    for id in 120..=159i64 {
        let nul = (id - 120) % 5 < 3; // 60 %
        let (f, l, ph) = if nul {
            (None, None, None)
        } else {
            (
                Some(format!("N{id}")),
                Some(format!("L{id}")),
                Some(format!("555-{id}")),
            )
        };
        c.t.customers.push((
            id,
            format!("null-{id}@shape.test"),
            f,
            l,
            ph,
            false,
            None,
            cust_created(id),
        ));
        c.t.addresses.push(vec![
            i(100 + id - 120),
            oi(Some(id)),
            st(format!("Null Heavy {id}")),
            s("1 Null Way"),
            Arg::OS(None),
            s("Nowhere"),
            if nul { Arg::OS(None) } else { s("NA") },
            if nul { Arg::OS(None) } else { s("00000") },
            s("US"),
            t(addr_created),
            t(addr_created),
        ]);
    }
    let uni = [
        (160, "uni-nfc@shape.test", "Zo\u{eb}", "Nfc"),
        (161, "uni-nfd@shape.test", "Zoe\u{308}", "Nfd"),
        (162, "uni-cjk@shape.test", "東京都", "Cjk"),
        (163, "uni-emoji@shape.test", "🎉Party", "Emoji"),
        (164, "uni-rtl@shape.test", "שלום", "Rtl"),
        (165, "uni-bidi@shape.test", "a\u{202e}b\u{200b}c", "Bidi"),
    ];
    for (id, email, first, last) in uni {
        c.t.customers.push((
            id,
            email.into(),
            Some(first.into()),
            Some(last.into()),
            None,
            false,
            None,
            cust_created(id),
        ));
    }
    c.t.addresses.push(addr(
        200,
        Some(164),
        "שלום עולם",
        "רחוב הרצל 1",
        None,
        "תל אביב",
        "",
        "6100000",
        "IL",
    ));
    c.t.addresses.push(addr(
        201,
        Some(162),
        "山田 太郎",
        "東京都千代田区1-1",
        None,
        "東京都",
        "Tokyo",
        "100-0001",
        "JP",
    ));
    // shape orders
    let shared_at = dt(2025, 11, 20, 9, 30, 0, 0);
    let sline = |sku: &str, qty: i64, unit: &str, rate: &str| -> LineSpec {
        let v = &var_by_sku[sku];
        LineSpec {
            variant: Some(v.id),
            sku: v.sku.clone(),
            title: v.title.clone(),
            qty,
            unit: dec(unit),
            rate: dec(rate),
            level: None,
        }
    };
    let shape_order = |c: &mut Ctx,
                       id: i64,
                       cust: Option<i64>,
                       status: &'static str,
                       placed: NaiveDateTime,
                       lines: Vec<LineSpec>,
                       shipping: &str,
                       note: Option<&str>| {
        let email = cust
            .map(|x| format!("tie-{x}@shape.test"))
            .unwrap_or_else(|| format!("guest-{id}@shape.test"));
        let pays = match status {
            "paid" | "fulfilled" => vec![
                pay("authorization", "succeeded"),
                pay("capture", "succeeded"),
            ],
            _ => vec![pay("authorization", "succeeded")],
        };
        let mut o = ord(
            id,
            cust,
            &email,
            status,
            Some(placed),
            lines,
            None,
            shipping,
            pays,
            Mv::None,
        );
        o.ship_addr = None;
        o.note = note.map(str::to_string);
        c.order(o);
    };
    for id in 100..=119i64 {
        shape_order(
            &mut c,
            id,
            Some(id),
            "paid",
            shared_at,
            vec![sline("SOCKS-1", 2, "25.00", "0.000000")],
            "0.00",
            None,
        );
    }
    for id in 120..=129i64 {
        let note = match id {
            120 => Some(""),
            121 => Some("   "),
            122 => Some("50%_off"),
            123 => Some("quote ' \" back\\slash"),
            _ => None,
        };
        shape_order(
            &mut c,
            id,
            None,
            "paid",
            shared_at,
            vec![sline("SOCKS-1", 1, "8.00", "0.088750")],
            "0.00",
            note,
        );
    }
    // time-boundary orders: guests, paid
    let tb = [
        (130, dt(2025, 11, 14, 13, 59, 59, 999_999)),
        (131, dt(2025, 11, 14, 14, 0, 0, 0)),
        (132, dt(2025, 11, 20, 23, 59, 59, 999_999)),
        (133, dt(2025, 11, 21, 0, 0, 0, 1)),
        (134, dt(2025, 11, 2, 6, 0, 0, 0)), // US DST end (2025-11-02 06:00 UTC)
        (135, dt(2025, 3, 9, 7, 0, 0, 0)),  // US DST start
        (136, dt(2025, 11, 27, 23, 59, 59, 999_999)),
    ];
    for (id, at) in tb {
        shape_order(
            &mut c,
            id,
            None,
            "paid",
            at,
            vec![sline("SOCKS-1", 1, "8.00", "0.000000")],
            "0.00",
            None,
        );
    }
    // int bounds / dec precision orders
    shape_order(
        &mut c,
        140,
        None,
        "paid",
        now - Duration::days(40),
        vec![sline("STICKER-1", 2147483647, "0.00", "0.000000")],
        "0.00",
        None,
    );
    shape_order(
        &mut c,
        141,
        None,
        "paid",
        now - Duration::days(41),
        vec![
            sline("SHP-00", 1, "10.10", "0.000001"),
            sline("SHP-02", 3, "0.00", "0.999999"),
        ],
        "0.00",
        None,
    );
    shape_order(
        &mut c,
        142,
        None,
        "paid",
        now - Duration::days(42),
        vec![sline("SHP-03", 1, "99.99", "0.999999")],
        "0.00",
        None,
    );
    let _ = lookup_title;
    // shape movements: the level-100 receive only
    c.flush_movs(100, &shape_receives);
    c.sums.clear();

    // ================= bulk rows (ids from 1000) =================
    c.line_id = 999;
    c.pay_id = 999;
    let mut next_addr = 1000i64;
    let mut bulk_wh: Vec<(i64, bool)> = vec![];
    for n in 0..5i64 {
        let id = 1000 + n;
        let active = n != 4;
        bulk_wh.push((id, active));
        c.t.warehouses.push(vec![
            i(id),
            st(format!("BW{n}")),
            st(format!("Bulk WH {n}")),
            s("US"),
            Arg::B(active),
            i(30 + n * 10),
            t(wh_created),
            t(wh_created),
        ]);
    }
    let n_cust = 500i64;
    let countries = ["US", "CA", "GB", "DE", "JP"];
    for n in 0..n_cust {
        let id = 1000 + n;
        let cr = dt(2022, 1, 1, 0, 0, 0, 0) + Duration::hours(n);
        let mut def = None;
        let n_addr = rng.range(0, 3);
        for a in 0..n_addr {
            let r = rng.below(100);
            let cc = if r < 70 {
                "US"
            } else if r < 80 {
                "CA"
            } else if r < 90 {
                "GB"
            } else if r < 95 {
                "DE"
            } else {
                "JP"
            };
            let _ = countries;
            let aid = next_addr;
            next_addr += 1;
            if a == 0 && rng.pct(70) {
                def = Some(aid);
            }
            c.t.addresses.push(vec![
                i(aid),
                oi(Some(id)),
                st(format!("Bulk Customer {n}")),
                st(format!("{} Main St", n + a)),
                Arg::OS(None),
                st(format!("City{}", rng.below(50))),
                Arg::OS(None),
                st(format!("{:05}", rng.below(99999))),
                s(cc),
                t(cr),
                t(cr),
            ]);
        }
        c.t.customers.push((
            id,
            format!("bulk{n}@bulk.test"),
            Some(format!("First{n}")),
            Some(format!("Last{n}")),
            None,
            rng.pct(20),
            def,
            cr,
        ));
    }
    // products and variants
    let mut bulk_vars: Vec<(Var, Vec<Level>)> = vec![];
    let mut var_id = 1000i64;
    let mut lvl_id = 1000i64;
    let mut sku_n = 0i64;
    for n in 0..100i64 {
        let id = 1000 + n;
        let r = rng.below(100);
        let status = if r < 10 {
            "draft"
        } else if r < 90 {
            "active"
        } else {
            "archived"
        };
        let price = round2(
            Decimal::from_f64_retain((500f64).powf(rng.unit()))
                .unwrap()
                .max(dec("1.00")),
        );
        let cmp = if rng.pct(15) {
            Some(
                (price * Decimal::from(100))
                    .trunc()
                    .to_string()
                    .parse::<i64>()
                    .unwrap()
                    + 500,
            )
        } else {
            None
        };
        let published = if status == "draft" {
            None
        } else {
            Some(dt(2023, 1, 1, 0, 0, 0, 0) + Duration::hours(rng.range(0, 24 * 700)))
        };
        let title = format!("Bulk Product {n}");
        c.t.products.push(vec![
            i(id),
            st(format!("bulk-product-{n}")),
            st(title.clone()),
            Arg::OS(None),
            s(status),
            st(format!("Vendor{}", n % 7)),
            Arg::OS(None),
            dd(price),
            oi(cmp),
            Arg::OS(None),
            Arg::OS(None),
            ots(published),
            i(0),
            t(created_2023),
            t(created_2023),
        ]);
        for pos in 1..=rng.range(1, 6) {
            let ov = if rng.pct(30) {
                Some(round2(price * dec("0.75")))
            } else {
                None
            };
            let sku = format!("BULK-{sku_n:06}");
            sku_n += 1;
            c.t.variants.push(vec![
                i(var_id),
                i(id),
                st(sku.clone()),
                st(format!("Option {pos}")),
                Arg::OS(ov.map(d2)),
                i(pos),
                Arg::OI(None),
                Arg::OS(None),
                Arg::OS(None),
                t(created_2023),
                t(created_2023),
            ]);
            let n_lv = rng.range(1, 3);
            let mut lvls = vec![];
            for w in 0..n_lv {
                lvls.push(Level { id: lvl_id });
                c.t.levels.push((lvl_id, var_id, bulk_wh[w as usize].0));
                lvl_id += 1;
            }
            bulk_vars.push((
                Var {
                    id: var_id,
                    sku,
                    title: title.clone(),
                    price: ov.unwrap_or(price),
                },
                lvls,
            ));
            var_id += 1;
        }
    }
    // discount codes 1000..1019
    for n in 0..20i64 {
        let id = 1000 + n;
        let (kind, pct, amt) = if n % 2 == 0 {
            ("percent", Some(dec("10.00") + Decimal::from(n)), None)
        } else {
            ("fixed", None, Some(Decimal::from(2 + n)))
        };
        c.t.codes.push((
            id,
            format!("BULK{n:02}"),
            kind.into(),
            pct,
            amt,
            None,
            None,
            dt(2024, 1, 1, 0, 0, 0, 0),
            None,
            codes_created,
        ));
        c.code_defs.insert(
            id,
            if kind == "percent" {
                Disc::Percent(pct.unwrap())
            } else {
                Disc::Fixed(amt.unwrap())
            },
        );
    }
    // orders 1000..2999
    let rates = ["0.000000", "0.062500", "0.088750", "0.072500", "0.100000"];
    let span_secs = (now - dt(2023, 1, 1, 0, 0, 0, 0)).num_seconds();
    for n in 0..2000i64 {
        let id = 1000 + n;
        let r = rng.below(100);
        let status: &'static str = if r < 5 {
            "pending"
        } else if r < 20 {
            "paid"
        } else if r < 85 {
            "fulfilled"
        } else if r < 93 {
            "cancelled"
        } else if r < 96 {
            "refunded"
        } else {
            "partially_refunded"
        };
        let imported = rng.pct(2);
        let placed = if imported {
            None
        } else if rng.pct(5) {
            Some(now - Duration::seconds(rng.range(60, 7 * 86400 - 60)))
        } else {
            Some(
                dt(2023, 1, 1, 0, 0, 0, 0) + Duration::seconds(rng.range(0, span_secs - 8 * 86400)),
            )
        };
        let status = if imported { "fulfilled" } else { status };
        // lines
        let n_lines = (1 + rng.below(3) + rng.below(3)).min(8) as usize; // mean ~2.5 with 1..5
        let mut chosen: Vec<usize> = vec![];
        while chosen.len() < n_lines {
            let k = rng.below(bulk_vars.len() as u64) as usize;
            if !chosen.contains(&k) {
                chosen.push(k);
            }
        }
        chosen.sort_by(|a, b| bulk_vars[*a].0.sku.cmp(&bulk_vars[*b].0.sku));
        let r_idx = rng.below(5) as usize;
        let lines: Vec<LineSpec> = chosen
            .iter()
            .map(|k| {
                let (v, lv) = &bulk_vars[*k];
                let level = if imported {
                    None
                } else {
                    Some(lv[rng.below(lv.len() as u64) as usize].id)
                };
                if imported {
                    LineSpec {
                        variant: None,
                        sku: format!("OLD-{}", v.sku),
                        title: format!("Legacy {}", v.title),
                        qty: rng.range(1, 3),
                        unit: v.price,
                        rate: Decimal::ZERO,
                        level,
                    }
                } else {
                    LineSpec {
                        variant: Some(v.id),
                        sku: v.sku.clone(),
                        title: v.title.clone(),
                        qty: rng.range(1, 5),
                        unit: v.price,
                        rate: dec(rates[r_idx]),
                        level,
                    }
                }
            })
            .collect();
        let cust = if rng.pct(30) {
            None
        } else {
            Some(1000 + rng.below(n_cust as u64) as i64)
        };
        let email = cust
            .map(|x| format!("bulk{}@bulk.test", x - 1000))
            .unwrap_or_else(|| format!("guest{n}@bulk.test"));
        let code =
            if !imported && !matches!(status, "refunded" | "partially_refunded") && rng.pct(15) {
                Some(1000 + rng.below(20) as i64)
            } else {
                None
            };
        let shipping = if rng.pct(50) { "0.00" } else { "5.00" };
        let abandoned = status == "pending" && rng.pct(35);
        let mut pays: Vec<PaySpec> = vec![];
        if !imported {
            if rng.pct(3) {
                pays.push(PaySpec {
                    kind: "authorization",
                    status: "failed",
                    amount: None,
                    error: Some("card_declined"),
                });
            }
            if abandoned {
                pays.clear();
                pays.push(PaySpec {
                    kind: "authorization",
                    status: "failed",
                    amount: None,
                    error: Some("card_declined"),
                });
            } else {
                pays.push(pay("authorization", "succeeded"));
            }
            match status {
                "paid" | "fulfilled" => pays.push(pay("capture", "succeeded")),
                "cancelled" => pays.push(pay("void", "succeeded")),
                "refunded" => {
                    pays.push(pay("capture", "succeeded"));
                    pays.push(pay("refund", "succeeded"));
                }
                "partially_refunded" => pays.push(pay("capture", "succeeded")),
                _ => {}
            }
        }
        let mode = if imported {
            Mv::None
        } else {
            match status {
                "pending" | "paid" => Mv::Reserved,
                "cancelled" => Mv::Cancelled,
                _ => Mv::Shipped,
            }
        };
        let created = placed.unwrap_or(dt(2019, 6, 1, 0, 0, 0, 0));
        let mut o = OrderSpec {
            id,
            customer: cust,
            email,
            status,
            number: if imported {
                format!("IMP-{:06}", 100000 + n)
            } else {
                format!("#{}", 1000 + id)
            },
            placed,
            created,
            lines,
            code,
            shipping: dec(shipping),
            pays,
            idem: if !imported && rng.pct(60) {
                Some(format!("seed-{id}"))
            } else {
                None
            },
            ship_addr: None,
            note: None,
            cancelled_at: if status == "cancelled" {
                placed.map(|p| p + Duration::hours(1))
            } else {
                None
            },
            mode,
            event_at: None,
            refunded: Decimal::ZERO,
        };
        // refunds: need the order total; compute via pricing once
        if matches!(status, "refunded" | "partially_refunded") {
            let pr = price_lines(
                &o.lines
                    .iter()
                    .map(|l| (l.qty, l.unit, l.rate))
                    .collect::<Vec<_>>(),
                o.code.and_then(|cc| c.code_defs.get(&cc).copied()),
            );
            let total = pr
                .iter()
                .map(|p| p.gross - p.discount + p.tax)
                .sum::<Decimal>()
                + o.shipping;
            let refund = if status == "refunded" {
                total
            } else {
                round2(total / Decimal::from(2))
            };
            o.refunded = refund;
            if status == "partially_refunded" {
                o.pays.push(PaySpec {
                    kind: "refund",
                    status: "succeeded",
                    amount: Some(refund),
                    error: None,
                });
            } else if let Some(p) = o.pays.iter_mut().rev().find(|p| p.kind == "refund") {
                p.amount = Some(refund);
            }
        }
        c.order(o);
    }
    // bulk receives: every bulk level
    let bulk_levels: Vec<i64> = (1000..lvl_id).collect();
    let receives: Vec<(i64, i64)> = bulk_levels
        .iter()
        .map(|l| (*l, 200 + (*l * 7) % 300))
        .collect();
    c.flush_movs(1000, &receives);

    // ---------------- write ----------------
    let mut db = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut db)
        .await?;
    let mut tx = db.begin().await?;
    macro_rules! ins {
        ($sql:expr, $rows:expr) => {
            for row in $rows {
                let mut q = sqlx::query($sql);
                for a in row {
                    q = match a {
                        Arg::I(v) => q.bind(*v),
                        Arg::S(v) => q.bind(v.clone()),
                        Arg::OI(v) => q.bind(*v),
                        Arg::OS(v) => q.bind(v.clone()),
                        Arg::B(v) => q.bind(*v),
                    };
                }
                q.execute(&mut *tx).await?;
            }
        };
    }
    ins!("INSERT INTO warehouses (id, code, name, country_code, active, priority, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?)", &c.t.warehouses);
    // customers: counters from stats, default address NULL first
    let mut crow: Vec<Row> = vec![];
    for (id, email, first, last, phone, mk, _, cr) in &c.t.customers {
        let (cnt, spent) = c.cust_stats.get(id).copied().unwrap_or((0, Decimal::ZERO));
        crow.push(vec![
            i(*id),
            st(email.clone()),
            Arg::OS(first.clone()),
            Arg::OS(last.clone()),
            Arg::OS(phone.clone()),
            Arg::B(*mk),
            Arg::OI(None),
            i(cnt),
            dd(spent),
            t(*cr),
            t(*cr),
        ]);
    }
    ins!("INSERT INTO customers (id, email, first_name, last_name, phone, accepts_marketing, default_address_id, orders_count, total_spent, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)", &crow);
    ins!("INSERT INTO addresses (id, customer_id, name, line1, line2, city, region, postal_code, country_code, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)", &c.t.addresses);
    for (id, _, _, _, _, _, def, _) in &c.t.customers {
        if let Some(d) = def {
            sqlx::query("UPDATE customers SET default_address_id = ? WHERE id = ?")
                .bind(*d)
                .bind(*id)
                .execute(&mut *tx)
                .await?;
        }
    }
    ins!("INSERT INTO products (id, handle, title, description, status, vendor, product_type, price, compare_at_price_cents, tax_code, metadata, published_at, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)", &c.t.products);
    ins!("INSERT INTO variants (id, product_id, sku, title, price_override, position, weight_grams, barcode, discontinued_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)", &c.t.variants);
    // levels from the ledger
    let mut lsum: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
    for m in &c.t.movs {
        if let (Arg::I(lv), Arg::I(d), Arg::S(reason)) = (&m[1], &m[2], &m[3]) {
            let e = lsum.entry(*lv).or_default();
            if reason == "reserve" || reason == "release" {
                e.1 += d;
            } else {
                e.0 += d;
            }
        }
    }
    let lrow: Vec<Row> =
        c.t.levels
            .iter()
            .map(|(id, v, w)| {
                let (oh, rs) = lsum.get(id).copied().unwrap_or((0, 0));
                vec![i(*id), i(*v), i(*w), i(oh), i(rs), t(now)]
            })
            .collect();
    ins!("INSERT INTO inventory_levels (id, variant_id, warehouse_id, on_hand, reserved, updated_at) VALUES (?,?,?,?,?,?)", &lrow);
    let mut drow: Vec<Row> = vec![];
    for (id, code, kind, pct, amt, min, lim, starts, ends, cr) in &c.t.codes {
        drow.push(vec![
            i(*id),
            st(code.clone()),
            st(kind.clone()),
            Arg::OS(pct.map(d2)),
            Arg::OS(amt.map(d2)),
            Arg::OS(min.map(d2)),
            oi(*lim),
            i(c.code_used.get(id).copied().unwrap_or(0)),
            t(*starts),
            ots(*ends),
            t(*cr),
            t(*cr),
        ]);
    }
    ins!("INSERT INTO discount_codes (id, code, kind, percent_off, amount_off, minimum_subtotal, usage_limit, times_used, starts_at, ends_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)", &drow);
    ins!("INSERT INTO orders (id, number, customer_id, email, status, currency, subtotal, discount_total, shipping_total, tax_total, total, refunded_total, idempotency_key, shipping_address_id, note, placed_at, cancelled_at, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)", &c.t.orders);
    ins!("INSERT INTO line_items (id, order_id, variant_id, sku, title, quantity, unit_price, discount_amount, tax_rate, line_total, tax_amount, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)", &c.t.lines);
    ins!("INSERT INTO payments (id, order_id, kind, status, amount, gateway, gateway_ref, error_code, parent_payment_id, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)", &c.t.payments);
    ins!("INSERT INTO stock_movements (id, inventory_level_id, delta, reason, order_id, note, created_at) VALUES (?,?,?,?,?,?,?)", &c.t.movs);
    ins!(
        "INSERT INTO order_discounts (order_id, discount_code_id, amount) VALUES (?,?,?)",
        &c.t.order_discounts
    );
    tx.commit().await?;
    Ok(())
}
