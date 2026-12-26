// quoting_test.rb:199 `quote(30.minutes)` raises `TypeError: can't quote
// ActiveSupport::Duration`. A duration has no literal: it is no SQL value, whatever the column.

use loco_orm::prelude::*;
use loco_orm::sql::val;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

fn quote(dialect: loco_orm::Dialect) -> Result<String> {
    let thirty_minutes = std::time::Duration::from_secs(30 * 60);
    Topic::query().select(val(thirty_minutes)).to_sql_inline(dialect)
}

fn main() {}
