//! D1838: the errors of a shard route carry Rails' messages: `prohibit_shard_swapping`
//! (`connection_handling.rb:412`) and `ConnectionNotDefined` (`connection_handler.rb:216-229`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{Base, Registry, Role, Scope, ShardKey};

fn message(e: Error) -> String {
    match e {
        Error::Configuration(m) => m,
        // D2712: Rails' `ConnectionNotDefined` is its own error, carrying the selector.
        Error::ConnectionNotDefined {
            connection_name,
            shard,
            role,
        } => Error::connection_not_defined_text(&connection_name, &shard, &role),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn rails_messages() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let plain = Base("ActiveRecord::Base");
    let named = Base("PrimaryBase");
    let reg = Registry::new()
        .connect(plain, ShardKey::DEFAULT, db.clone())
        .connect(named, ShardKey::DEFAULT, db);
    let nope = ShardKey("nope");
    // The error prints as Rails' message alone, with no category in front.
    assert_eq!(
        reg.route(plain, &Scope::new().shard(nope))
            .err()
            .unwrap()
            .to_string(),
        "No database connection defined for 'nope' shard."
    );
    assert_eq!(
        message(reg.route(plain, &Scope::new().shard(nope)).err().unwrap()),
        "No database connection defined for 'nope' shard."
    );
    assert_eq!(
        message(reg.route(named, &Scope::new().shard(nope)).err().unwrap()),
        "No database connection defined for PrimaryBase with 'nope' shard."
    );
    assert_eq!(
        message(
            reg.route(plain, &Scope::new().shard(nope).role(Role::Reading))
                .err()
                .unwrap()
        ),
        "No database connection defined for 'nope' shard and 'reading' role."
    );
    let prohibited = Scope::new().on(&[plain]).prohibit_shard_swapping();
    assert_eq!(
        message(
            reg.route(plain, &prohibited.shard(ShardKey("two")))
                .err()
                .unwrap()
        ),
        "cannot swap `shard` while shard swapping is prohibited."
    );
    assert!(reg.route(plain, &prohibited.role(Role::Reading)).is_ok());
}
