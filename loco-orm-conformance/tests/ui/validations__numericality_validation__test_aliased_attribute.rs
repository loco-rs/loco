// validations/numericality_validation_test.rb:160 `model_class.new(new_bank_balance: "abcd")` then
// `validates_numericality_of`: the text is kept raw and the validator reports it as not a number. A decimal
// column's builder takes a `Decimal`, so text for it is not accepted: there is no raw text to validate.

use loco_orm_conformance::ar::*;

fn main() {
    let _ = BalancedNumeric::new().set(BalancedNumeric::bank_balance, "abcd");
}
