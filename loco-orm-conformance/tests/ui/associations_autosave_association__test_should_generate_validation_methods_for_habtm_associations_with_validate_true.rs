// autosave_association_test.rb:2378: `assert_respond_to @pirate, :validate_associated_records_for_parrots` asks for a generated validation method. There is no such method on a record; the associated records are validated by `Graph::validate`.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    fn check(record: &Pirate) {
        record.validate_associated_records_for_parrots();
    }
    let _ = check;
}

// probe-expects: E0599
