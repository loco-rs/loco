include!("support/models.rs");

// `set` follows the column's nullability: NULL is refused on a NOT NULL column.
#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = User::upsert(User::new().email("a@x.test").name("a"))
        .on_conflict(User::email)
        .set(User::name, None::<String>)
        .run(db)
        .await;
}

fn main() {}
