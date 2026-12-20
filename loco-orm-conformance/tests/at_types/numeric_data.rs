//! `numeric_data_test.rb`. `NumericData` declares `world_population` and
//! `my_house_population` as `:big_integer` over `decimal(.., 0)` columns: here they are
//! `Decimal(p, 0)`, and `assert_kind_of Integer` is a decimal with no fractional digits.
//! `test_numeric_fields_with_scale` assigns 1586.43122334 to a `decimal(10, 2)`: Rails rounds
//! on assignment, loco-orm never does (SPEC 9.2; R04). The NaN row reads `PgNumeric` (a `numeric` that may be NaN).
use loco_orm_conformance::models::NumericData;
use loco_orm_conformance::prelude::*;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

/// A class as the oracle records it (`assert_kind_of Integer, x`).
struct Kind(&'static str);
impl Ser for Kind {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": self.0 })
    }
}

/// The Ruby class of a numeric column value: a decimal with no fractional digits is an
/// Integer (`attribute :world_population, :big_integer`), any other is a `BigDecimal`.
const fn kind_of(d: Decimal) -> Kind {
    Kind(if d.scale() == 0 {
        "Integer"
    } else {
        "BigDecimal"
    })
}

#[tokio::test]
async fn numeric_data__test_big_decimal_conditions() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let saved = NumericData::new()
        .set(NumericData::bank_balance, Decimal::new(158_643, 2))
        .set(
            NumericData::big_bank_balance,
            Decimal::new(100_023_400_056_795, 2),
        )
        .set(
            NumericData::world_population,
            Decimal::from(6_000_000_000_i64),
        )
        .set(NumericData::my_house_population, Decimal::from(3))
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    // `assert m.save` records `true`: the row is stored with the values it was given.
    check(
        "L14",
        &(NumericData::filter(NumericData::id.eq(saved.id))
            .count()
            .on(&tx)
            .await
            .unwrap()
            == 1
            && saved.world_population == Some(Decimal::from(6_000_000_000_i64))),
    );
    // `where("bank_balance > ?", 2000.0).count`: a raw fragment in Rails, a typed
    // comparison here, so only the value is compared.
    let n = NumericData::filter(NumericData::bank_balance.gt(Decimal::from(2000)))
        .count()
        .on(&tx)
        .await;
    check("L15", &n);
}

#[tokio::test]
async fn numeric_data__test_numeric_fields() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let saved = NumericData::new()
        .set(NumericData::bank_balance, Decimal::new(158_643, 2))
        .set(
            NumericData::big_bank_balance,
            Decimal::new(100_023_400_056_795, 2),
        )
        .set(NumericData::world_population, Decimal::from(1_i64 << 62))
        .set(NumericData::my_house_population, Decimal::from(3))
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    // `assert m.save` records `true`: the row is stored with the values it was given.
    check(
        "L25",
        &(NumericData::filter(NumericData::id.eq(saved.id))
            .count()
            .on(&tx)
            .await
            .unwrap()
            == 1
            && saved.world_population == Some(Decimal::from(1_i64 << 62))),
    );
    let m1 = NumericData::find_by(
        NumericData::bank_balance.eq(Decimal::new(158_643, 2))
            & NumericData::big_bank_balance.eq(Decimal::new(100_023_400_056_795, 2)),
    )
    .on(&tx)
    .await
    .unwrap_or_else(|e| panic!("find_by: {e}"))
    .unwrap_or_else(|| panic!("no row"));
    let world = m1.world_population.unwrap_or_default();
    check("L32", &kind_of(world));
    check("L33", &world.to_i64());
    let house = m1.my_house_population.unwrap_or_default();
    check("L35", &kind_of(house));
    check("L36", &house.to_i64());
    let balance = m1.bank_balance.unwrap_or_default();
    check("L38", &kind_of(balance));
    check("L39", &balance);
    let big = m1.big_bank_balance.unwrap_or_default();
    check("L41", &kind_of(big));
    check("L42", &big);
}

// A row that was `na(R04)` (unit XN, D3302): the float and the long decimal are cast by the
// column's precision and scale (`DecimalAttr`) as they are assigned.
#[tokio::test]
async fn numeric_data__test_numeric_fields_with_scale() {
    use loco_orm::types::cast::DecimalAttr;
    use loco_orm::types::{AttributeInput, AttributeType};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let bank = DecimalAttr::<10, 2>::cast(AttributeInput::Float(1_586.431_223_340))
        .unwrap()
        .unwrap();
    let big = DecimalAttr::<15, 2>::cast(AttributeInput::Decimal(Decimal::new(
        234_000_567_952_344,
        6,
    )))
    .unwrap()
    .unwrap();
    let saved = NumericData::new()
        .set(NumericData::bank_balance, bank)
        .set(NumericData::big_bank_balance, big)
        .set(NumericData::world_population, Decimal::from(1_i64 << 62))
        .set(NumericData::my_house_population, Decimal::from(3))
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check(
        "L52",
        &(NumericData::filter(NumericData::id.eq(saved.id))
            .count()
            .on(&tx)
            .await
            .unwrap()
            == 1),
    );
    // `find_by(bank_balance: 1586.43122334, big_bank_balance: BigDecimal("234000567.952344"))`:
    // the same casts apply to the conditions.
    let m1 = NumericData::find_by(
        NumericData::bank_balance.eq(bank) & NumericData::big_bank_balance.eq(big),
    )
    .on(&tx)
    .await
    .unwrap_or_else(|e| panic!("find_by: {e}"))
    .unwrap_or_else(|| panic!("no row"));
    let world = m1.world_population.unwrap_or_default();
    check("L59", &kind_of(world));
    check("L60", &world.to_i64());
    let house = m1.my_house_population.unwrap_or_default();
    check("L62", &kind_of(house));
    check("L63", &house.to_i64());
    let balance = m1.bank_balance.unwrap_or_default();
    check("L65", &kind_of(balance));
    check("L66", &balance);
    let big = m1.big_bank_balance.unwrap_or_default();
    check("L68", &kind_of(big));
    check("L69", &big);
}

/// `NumericData` with the two balances as `numeric` values that may be `NaN`
/// (`loco_orm::pg::PgNumeric`).
#[model(table_name = "numeric_data")]
pub struct NumericNan {
    pub id: Id<NumericNan>,
    pub bank_balance: Option<loco_orm::pg::PgNumeric>,
    pub big_bank_balance: Option<loco_orm::pg::PgNumeric>,
    #[column(decimal(20, 0))]
    pub world_population: Option<Decimal>,
    #[column(decimal(2, 0))]
    pub my_house_population: Option<Decimal>,
}
loco_orm_conformance::ser_model!(NumericNan);

#[tokio::test]
async fn numeric_data__test_numeric_fields_with_nan() {
    use loco_orm::pg::PgNumeric;
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `BigDecimal("NaN")` in both balances, `2**62` and 3.
    let m = NumericNan::new()
        .set(NumericNan::bank_balance, PgNumeric::NaN)
        .set(NumericNan::big_bank_balance, PgNumeric::NaN)
        .set(NumericNan::world_population, Decimal::from(1_i64 << 62))
        .set(NumericNan::my_house_population, Decimal::from(3));
    check(
        "L80",
        &m.attribute(NumericNan::bank_balance).unwrap().is_nan(),
    );
    check(
        "L81",
        &m.attribute(NumericNan::big_bank_balance).unwrap().is_nan(),
    );
    let saved = m.create().on(&tx).await;
    check("L82", &saved.is_ok());
    let m1 = NumericNan::find_by(
        NumericNan::bank_balance.eq(PgNumeric::NaN)
            & NumericNan::big_bank_balance.eq(PgNumeric::NaN),
    )
    .on(&tx)
    .await
    .unwrap_or_else(|e| panic!("find_by: {e}"))
    .expect("the row");
    check("L89", &m1.bank_balance.unwrap().is_nan());
    check("L90", &m1.big_bank_balance.unwrap().is_nan());
}
