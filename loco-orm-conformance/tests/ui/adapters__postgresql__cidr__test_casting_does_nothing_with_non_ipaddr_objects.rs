// cidr_test.rb:30 (PostgreSQL) `type.cast("foo")`: the cidr type casts a value that is not an `IPAddr` to itself. A
// `Cidr` attribute holds a parsed address and prefix, so a string that is not one cannot be assigned at all.

use loco_orm::pg::Cidr;

fn main() {
    let _address: Cidr = "foo";
}
