include!("support/models.rs");

// `ChangeSet::attribute` next to the `Model::attribute` hint: the call on a changeset still resolves (no E0034).
#[allow(dead_code)]
async fn case(db: &Db) {
    let post = Post::find(1).on(db).await.unwrap();
    let draft = post.change().set(Post::title, "x");
    let _: Option<String> = draft.attribute(Post::title);
}

fn main() {}
