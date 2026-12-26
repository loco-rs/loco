// Must compile: the async-closure form of `Db::transaction` (SPEC §7.2) gives a `Send`
// future.

include!("support/models.rs");

fn assert_send<T: Send>(value: T) -> T {
    value
}

#[allow(dead_code)]
async fn case(db: &Db) -> Result<User> {
    assert_send(db.transaction(async |tx| {
        let user = User::new().set(User::email, "a@x.test").set(User::name, "a").create().on(tx).await?;
        tx.transaction(async |sp| {
            Post::new().set(Post::user_id, user.id).set(Post::title, "t").create().on(sp).await?;
            Ok(())
        })
        .await?;
        Ok::<User, Error>(user)
    }))
    .await
}

fn main() {}
