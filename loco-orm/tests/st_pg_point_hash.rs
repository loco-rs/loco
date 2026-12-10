//! `geometric_test.rb#test_hash_assignment` (unit ST, D1415): Rails builds a point from
//! `{x: 1, y: 2}` / `{"x" => 3, "y" => 4}`. The typed form of a hash is the field-named
//! struct literal (no string keys), and it equals the array and string forms.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::Point;

#[test]
fn field_named_assignment_equals_the_other_forms() {
    let by_fields = Point { x: 1.0, y: 2.0 };
    assert_eq!(by_fields, Point::new(1.0, 2.0));
    assert_eq!(by_fields, Point::from([1.0, 2.0]));
    assert_eq!(by_fields, Point::from((1.0, 2.0)));
    assert_eq!(by_fields, "(1, 2)".parse::<Point>().unwrap());
    let other = Point { x: 3.0, y: 4.0 };
    assert_eq!((other.x, other.y), (3.0, 4.0));
    // The text form round-trips what the fields hold.
    assert_eq!(other.to_string().parse::<Point>().unwrap(), other);
}
