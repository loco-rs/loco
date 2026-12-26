// belongs_to_associations_test.rb:274 `Admin::RegionalUser belongs_to(:region)` takes an `Admin::Region`; `region: "wrong value"` raises `AssociationTypeMismatch` and names
// `Admin::Region`. Here a value of another type, even another model called `Region`, does not compile: the two
// models are two types with two `Id`s, so the foreign key of one does not take the id of the other.

use loco_orm::prelude::*;

mod admin {
    use loco_orm::prelude::*;

    #[model(table_name = "admin_regions")]
    pub struct Region {
        pub id: Id<Region>,
    }

    #[model(table_name = "admin_users")]
    #[belongs_to(region: Region)]
    pub struct RegionalUser {
        pub id: Id<RegionalUser>,
        pub region_id: Option<Id<Region>>,
    }
}

#[model(table_name = "regions")]
pub struct Region {
    pub id: Id<Region>,
}

async fn assign(user: admin::RegionalUser, region: Region, db: &Db) -> Result<admin::RegionalUser> {
    user.change().set(admin::RegionalUser::region_id, region.id).update().on(db).await
}

fn main() {}
