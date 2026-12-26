// migration/exclusion_constraint_test.rb:145 `test_add_exclusion_constraint_deferrable_invalid`:
// Rails raises `ArgumentError` ("deferrable must be `:immediate` or `:deferred`, got:
// `true`") for `add_exclusion_constraint .., deferrable: true`. loco-orm's
// `ExclusionBuilder::deferrable()` takes no value (`deferrable_immediate()` is the other
// form), so there is no value to get wrong and the call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.add_exclusion_constraint("invoices", "daterange(start_date, end_date) WITH &&")
        .using("gist")
        .deferrable(true);
}
