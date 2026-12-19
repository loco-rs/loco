// reflection_test.rb:618 `Hotel.includes(["departments" => "chefs"])` takes association names as
// strings. A preload names relation constants (`Hotel::departments`), and a string is not one.

use loco_orm::prelude::*;

#[model(table_name = "hotels")]
pub struct Hotel {
    pub id: Id<Hotel>,
}

async fn load(db: &Db) -> Result<Vec<Hotel>> {
    Hotel::query().includes("departments").all().on(db).await
}

fn main() {}
