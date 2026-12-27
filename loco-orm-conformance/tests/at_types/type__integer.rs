//! `type/integer_test.rb`.
use loco_orm::prelude::*;
use loco_orm_conformance::prelude::*;

/// `Class.new(ActiveRecord::Base) { self.table_name = "posts"; attribute :foo, :integer }`.
#[model(table_name = "posts")]
pub struct IntegerFoo {
    pub id: Id<IntegerFoo>,
    #[transient]
    pub foo: Option<i64>,
}

#[tokio::test]
async fn type__integer__test_values_which_are_out_of_range_can_be_re_assigned() {
    let _cx = Cx::new(&[]).await;
    // `model.foo = 2147483648; model.foo = 1`: the second assignment replaces the first.
    let model = IntegerFoo::new()
        .set(IntegerFoo::foo, 2_147_483_648_i64)
        .set(IntegerFoo::foo, 1);
    check("L25", &model.attribute(IntegerFoo::foo));
}
