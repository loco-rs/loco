// eager_test.rb:1658 `Sponsor.preload(sponsorable: [{ post: :fist_comment }, :membership])` raises
// `AssociationNotFoundError` ("Association named 'fist_comment' was not found on Post") when the
// query runs. The nested step is `Post::fist_comment`, an associated item of `Post`: one the model
// does not declare is not a name, under a polymorphic reference as anywhere (D449).

use loco_orm::prelude::*;

#[model(table_name = "sponsors")]
pub struct Sponsor {
    pub id: Id<Sponsor>,
    #[polymorphic(Author, Member)]
    pub sponsorable: Option<SponsorSponsorable>,
}

#[model(table_name = "authors")]
#[has_one(post: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "members")]
#[has_one(membership: Membership, foreign_key = member_id)]
pub struct Member {
    pub id: Id<Member>,
}

#[model(table_name = "memberships")]
pub struct Membership {
    pub id: Id<Membership>,
    pub member_id: Option<Id<Member>>,
}

#[model(table_name = "posts")]
#[has_one(first_comment: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
}

#[model(table_name = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

async fn load(db: &Db) -> Result<Vec<Sponsor>> {
    Sponsor::query()
        .includes(
            Sponsor::sponsorable
                .under::<Author, _>(Author::post.includes(Post::fist_comment))
                .under::<Member, _>(Member::membership),
        )
        .all(db)
        .await
}

fn main() {}
// probe-expects: E0599
