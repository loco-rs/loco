// type/integer_test.rb:9 `test_casting_activerecord_models`: Rails' `Type::Integer.new.cast(firm)` of an
// ActiveRecord model is `nil`. An integer cast takes text (`cast::integer(&str)`), a typed integer, or
// an `AttributeInput`; a model record is none of them, so it cannot be passed.
use loco_orm::types::cast;
use loco_orm_conformance::ar::assoc::a2::Firm;

fn cast_a_model(firm: &Firm) -> Option<i64> {
    cast::integer(firm)
}

fn main() {}
