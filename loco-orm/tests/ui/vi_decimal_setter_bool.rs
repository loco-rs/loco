// A decimal transient takes a float, text or decimal (`DecimalInput`); a bool is none of them.
use loco_orm::prelude::*;

#[model(table_name = "vi_prices")]
pub struct Price {
    pub id: Id<Price>,
    #[transient(decimal(precision = 4, scale = 2))]
    pub amount: Decimal,
}

fn main() {
    let _ = Price::new().set(Price::amount, true);
}
