include!("support/models.rs");

// `set` follows the column's nullability: NULL is refused on a NOT NULL column.
#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = User::upsert(User::new().set(User::email, "a@x.test").set(User::name, "a"))
        .on_conflict(User::email)
        .set(User::name, None::<String>)
        .run().on(db)
        .await;
}

fn main() {}
