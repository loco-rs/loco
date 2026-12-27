//! `#[model(lock_optimistically = false)]`: the version is a plain column (Rails
//! `self.lock_optimistically = false`).

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "lock_off_people", lock_optimistically = false)]
pub struct LockOffPerson {
    pub id: Id<LockOffPerson>,
    pub name: String,
    #[lock_version]
    pub lock_version: i32,
}

/// The same table with the lock on.
#[model(table_name = "lock_off_people", lock_optimistically = true)]
pub struct LockOnPerson {
    pub id: Id<LockOnPerson>,
    pub name: String,
    #[lock_version]
    pub lock_version: i32,
}

#[tokio::test]
async fn the_version_is_a_plain_column() {
    let mut all = vec![sqlite().await];
    all.extend(pg("lock_off").await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY"
        } else {
            "bigserial PRIMARY KEY"
        };
        raw::execute(&format!(
            "CREATE TABLE lock_off_people (id {pk}, name text NOT NULL, lock_version integer NOT NULL DEFAULT 0)"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
        let made = LockOffPerson::new()
            .set(LockOffPerson::name, "a")
            .create()
            .on(db)
            .await
            .unwrap();
        assert_eq!(made.lock_version, 0);

        // Two copies of one row both save, and neither moves the version.
        let (one, two) = (made.clone(), made.clone());
        let one = one
            .change()
            .set(LockOffPerson::name, "b")
            .update()
            .on(db)
            .await
            .unwrap();
        let two = two
            .change()
            .set(LockOffPerson::name, "c")
            .update()
            .on(db)
            .await
            .unwrap();
        assert_eq!((one.lock_version, two.lock_version), (0, 0));

        // It is written like any other column, and in bulk only when it is named.
        let two = two
            .change()
            .set(LockOffPerson::lock_version, 7)
            .update()
            .on(db)
            .await
            .unwrap();
        LockOffPerson::query()
            .all_rows()
            .change()
            .set(LockOffPerson::name, "z")
            .update_all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            LockOffPerson::find(two.id)
                .on(db)
                .await
                .unwrap()
                .lock_version,
            7
        );
        made.delete().on(db).await.unwrap();

        // `true` is the default.
        let locked = LockOnPerson::new()
            .set(LockOnPerson::name, "a")
            .create()
            .on(db)
            .await
            .unwrap();
        locked
            .clone()
            .change()
            .set(LockOnPerson::name, "b")
            .update()
            .on(db)
            .await
            .unwrap();
        let stale = locked
            .change()
            .set(LockOnPerson::name, "c")
            .update()
            .on(db)
            .await;
        assert!(matches!(stale, Err(Error::Stale { .. })), "{stale:?}");
    }
}
