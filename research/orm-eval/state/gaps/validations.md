# Gaps of the `validations` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| validations | `size-minimum-on-save`: validations__length_validation__test_validates_size_of_association, validations__length_validation__test_validates_size_of_association_using_within, validations__length_validation__test_validates_size_of_association_utf8, validations__length_validation__test_validates_size_of_respects_records_marked_for_destruction | `size(min = 1)` on a `has_many` is not judged when an owner is saved with no child attached: `create()` and `Graph::create(owner).save()` write the owner without an error. Only `validate_children(..)` / `valid_with(..)`, or a graph with at least one child, apply the rule | a new owner with no children attached fails `size(min)` on `create` and in `Graph::create`, since it has none | n/a |
