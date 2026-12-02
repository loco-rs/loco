// Must compile: the async-closure form of `Db::transaction` (SPEC §7.2) gives a `Send`
// future. If this case fails, PE falls back to `Db::transaction_boxed` (PLAN §2).

include!("support/models.rs");

fn assert_send<T: Send>(value: T) -> T {
    value
}

#[allow(dead_code)]
async fn case(db: &Db) -> Result<User> {
    assert_send(db.transaction(async |tx| {
        let user = User::new().email("a@x.test").name("a").create(tx).await?;
        tx.savepoint(async |sp| {
            Post::new().user_id(user.id).title("t").create(sp).await?;
            Ok::<(), Error>(())
        })
        .await?;
        Ok::<User, Error>(user)
    }))
    .await
}

fn main() {}
