// cidr_test.rb:19 (PostgreSQL) `type.serialize("foo")`: the cidr type writes a value that is not an `IPAddr` as it is. A
// `Cidr` attribute holds a parsed address and prefix, so a string that is not one cannot be assigned at all.

use loco_orm::pg::Cidr;

fn main() {
    let _address: Cidr = "foo";
}
