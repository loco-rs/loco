// message_pack_test.rb:52 `roundtrip(post).new_record?`: a record dumped before it is saved is still new after loading.
// A model value is always a stored row; an unsaved record is the `NewPost` draft, which has no `new_record?` (and no wire format).

use loco_orm::prelude::*;

#[model(table_name = "posts", wire)]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
}

fn probe(post: Post) {
    let _ = post.new_record();
}

fn main() {}
// probe-expects: E0599
