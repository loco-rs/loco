// sql_literal_test.rb:83 `sql + "Not a node"` raises ArgumentError. A raw fragment adds only another
// raw fragment (`RawCond`); a string is not one, so rustc rejects it.

use loco_orm::raw;

fn main() {
    let _ = raw::condition("SELECT *") + "Not a node";
}
