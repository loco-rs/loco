// database_configurations__resolver__test_pool_config_with_invalid_type: Rails raises TypeError
// for `establish_connection(Object.new)`; a value that is not a URL string does not compile.
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl};

struct Thing;

fn main() {
    let _ = DatabaseUrl::parse(Thing);
    let _ = DatabaseConfigs::new().env_url("production", 5);
}
