// Must compile: the async-closure form of `Db::transaction` (SPEC §7.2) gives a `Send`
// future.

include!("support/models.rs");

fn assert_send<T: Send>(value: T) -> T {
    value
}

#[allow(dead_code)]
async fn case(db: &Db) -> Result<User> {
    assert_send(db.transaction(async |tx| {
        let user = User::new().email("a@x.test").name("a").create(tx).await?;
        tx.transaction(async |sp| {
            Post::new().user_id(user.id).title("t").create(sp).await?;
            Ok(())
        })
        .await?;
        Ok::<User, Error>(user)
    }))
    .await
}

fn main() {}
