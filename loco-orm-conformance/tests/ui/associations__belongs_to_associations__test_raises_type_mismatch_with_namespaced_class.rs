// belongs_to_associations_test.rb:274 `belongs_to(:region)` in `Admin::RegionalUser` finds no `Admin::Region` and raises `AssociationTypeMismatch`/`NameError`. The
// target is a Rust type: a type that is not in scope does not resolve.

use loco_orm::prelude::*;

mod admin {
    use loco_orm::prelude::*;

    #[model(table = "admin_users")]
    #[belongs_to(region: Region)]
    pub struct RegionalUser {
        pub id: Id<RegionalUser>,
        pub region_id: Option<Id<Region>>,
    }
}

#[model(table = "admin_regions")]
pub struct Region {
    pub id: Id<Region>,
}

fn main() {}
// probe-expects: E0425
