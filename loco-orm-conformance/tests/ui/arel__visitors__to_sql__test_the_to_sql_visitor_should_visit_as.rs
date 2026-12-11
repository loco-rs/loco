// to_sql_test.rb:331 `Nodes::As.new(Arel.sql("foo"), Arel.sql("bar"))` is `foo AS bar`, an alias that is raw text. An alias is a declared column (`Alias::as_`), so a text alias does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = loco_orm::sql::raw_expr::<String>("foo").as_("bar");
}
