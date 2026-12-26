// deprecation_test.rb:64 `ActiveRecord.deprecated_associations_options = :invalid` raises ArgumentError
// ("must be a hash"). The setting is a `DeprecatedAssociations` value, so another kind of value
// does not type-check.


fn bad(db: &loco_orm::Db) {
    db.set_deprecated_associations("invalid");
}

fn main() {}

