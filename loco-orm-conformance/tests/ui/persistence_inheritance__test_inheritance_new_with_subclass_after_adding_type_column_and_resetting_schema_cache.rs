// inheritance_test.rb:569 renames `companies.type` away and back and calls `reset_column_information`:
// `Firm.new.type` is "Firm" once the column returns. A model's columns are the fields of its struct,
// fixed when it compiles, so a table that gains or loses a column at run time has no model to follow
// it: a field the table does not have is not a name.

use loco_orm::prelude::*;

#[model(table_name = "companies")]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: Option<String>,
}

fn main() {
    let _ = Firm::new().set(Firm::old_type, "Firm");
}
// probe-expects: E0599
