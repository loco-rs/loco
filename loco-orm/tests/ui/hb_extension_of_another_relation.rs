include!("support/models.rs");

use loco_orm::write::HasManyOf;

/// An extension is a trait implemented for the proxy of one relation.
trait CommentsExtension {
    fn find_most_recent(&self) -> u8;
}

impl CommentsExtension for HasManyOf<'_, post::comments> {
    fn find_most_recent(&self) -> u8 {
        0
    }
}

#[allow(dead_code)]
fn case(user: &User) {
    // `User::posts` is another relation: its proxy has no `find_most_recent`.
    let _ = user.assoc(User::posts).find_most_recent();
}

fn main() {}
// probe-expects: E0599
