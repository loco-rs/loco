// store_test.rb:393 `store_accessor :name, :color` on a plain string column raises
// ConfigurationError on first use. A store is a `Json<T>` document; naming keys on a column of
// any other type is rejected when the model is declared.

use loco_orm::prelude::*;

#[model(table_name = "admin_users")]
pub struct User {
    pub id: Id<User>,
    #[column(stored(color))]
    pub name: Option<String>,
}

fn main() {}
