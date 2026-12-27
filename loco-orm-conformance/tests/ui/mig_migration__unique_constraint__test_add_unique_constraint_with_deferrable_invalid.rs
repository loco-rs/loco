// migration/unique_constraint_test.rb:132 `test_add_unique_constraint_with_deferrable_invalid`:
// Rails raises `ArgumentError` ("deferrable must be `:immediate` or `:deferred`, got:
// `true`") for `add_unique_constraint :sections, [:position], deferrable: true`. loco-orm's
// `UniqueBuilder::deferrable()` takes no value (`deferrable_immediate()` is the other
// form), so there is no value to get wrong and the call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.add_unique_constraint("sections", ["position"])
        .deferrable(true);
}
