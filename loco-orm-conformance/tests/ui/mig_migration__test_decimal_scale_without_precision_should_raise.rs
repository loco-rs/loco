// migration_test.rb:967 `test_decimal_scale_without_precision_should_raise`:
// Rails raises `ArgumentError` ("precision cannot be empty if scale is specified")
// for `t.decimal :scaleonly, scale: 10`. loco-orm's `decimal(name, precision, scale)`
// takes both, so a scale alone does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table("test_decimal_scales", |t| {
        t.decimal("scaleonly", 10);
    });
}
