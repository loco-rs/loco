// numeric_data_test.rb:73 `NumericData.new(bank_balance: BigDecimal("NaN"))`: a decimal column holds a number.
// `Decimal` has no NaN value (`rust_decimal` is a finite fixed-point number), so there is none to assign.

use loco_orm::types::Decimal;

fn main() {
    let _nan = Decimal::NAN;
}
