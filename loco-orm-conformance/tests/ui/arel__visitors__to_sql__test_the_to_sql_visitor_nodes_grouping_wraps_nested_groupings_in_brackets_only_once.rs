// to_sql_test.rb:214 `Grouping.new(Grouping.new(build_quoted("foo")))` is `('foo')`: a node tree built by hand. An expression is parenthesised where its operators need it; there is no grouping node to nest.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = loco_orm::sql::val("foo".to_owned()).grouping().grouping();
}
// probe-expects: E0599
