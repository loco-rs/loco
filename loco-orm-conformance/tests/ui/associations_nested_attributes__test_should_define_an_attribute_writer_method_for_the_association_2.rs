// nested_attributes_test.rb:466: `assert_respond_to @record, :pirate_attributes=` asks for the generated writer. There is no writer method on a record; nested attributes go through `Graph::of(&record).nested(..)`.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    fn write(record: &Ship) {
        record.pirate_attributes(Default::default());
    }
    let _ = write;
}
// probe-expects: E0599
