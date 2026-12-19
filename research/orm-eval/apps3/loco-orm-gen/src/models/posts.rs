use loco_rs::{orm::parameterize, prelude::*};
use serde::Deserialize;

use super::{
    comments::{comment, Comment},
    tags::Tag,
    users::User,
};

#[model(crate = loco_rs::orm, timestamps, callbacks)]
#[belongs_to(author: User, foreign_key = author_id)]
#[has_many(comments: Comment, dependent = delete)]
#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<User>,
    #[validate(presence, length(maximum = 200))]
    pub title: String,
    #[column(generate)]
    #[validate(presence, uniqueness)]
    pub slug: String,
    #[validate(presence)]
    pub content: String,
    pub published_at: Option<Timestamp>,
    #[column(default)]
    pub comments_count: i32,
}

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_validation(|post| {
            if let (Some(title), None) = (post.get(Post::title), post.get(Post::slug)) {
                post.set(Post::slug, parameterize(&title));
            }
            Ok(())
        });
    }
}

/// The attributes of `POST /api/posts`.
#[derive(Debug, Deserialize)]
pub struct PostInput {
    pub title: String,
    pub content: String,
    pub author_id: i64,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub publish: bool,
}

/// The attributes of `PATCH /api/posts/{id}`.
#[derive(Debug, Default, Deserialize)]
pub struct PostPatch {
    pub title: Option<String>,
    pub content: Option<String>,
}

/// What the index renders: the post with its author and tags loaded.
pub type Listed = post::With<(post::author, post::tags)>;
/// What `show` renders: the above, plus the comments with their authors.
pub type Detailed = post::With<(
    post::author,
    post::tags,
    Nested<post::comments, (comment::author,)>,
)>;

impl Post {
    pub fn only_published() -> Cond<Post> {
        Post::published_at.is_not_null() & Post::published_at.le(loco_rs::clock::now())
    }

    pub fn recent(q: orm::Query<Post>) -> orm::Query<Post> {
        q.order(Post::published_at.desc())
            .order(Post::id.desc())
    }

    pub fn tagged(name: &str) -> Cond<Post> {
        Post::tags.any(Tag::name.eq(name))
    }

    pub async fn publish(self, db: &Db) -> orm::Result<Post> {
        self.change()
            .set(Post::published_at, Some(db.now()))
            .update()
            .on(db)
            .await
    }

    /// Published posts, newest first, with author and tags loaded, `per_page` at a time.
    pub async fn feed(
        page: u64,
        per_page: u64,
        tag: Option<&str>,
        db: &Db,
    ) -> orm::Result<Page<Listed>> {
        Post::filter(Post::only_published())
            .filter(tag.map(Post::tagged))
            .scope(Post::recent)
            .includes(Post::author)
            .includes(Post::tags)
            .paginate(page, per_page)
            .on(db)
            .await
    }

    pub async fn find_detailed(id: i64, db: &Db) -> orm::Result<Detailed> {
        Post::filter(Post::id.eq(Id::new(id)))
            .includes(Post::author)
            .includes(Post::tags)
            .includes(Post::comments.order(Comment::id).includes(Comment::author))
            .first()
            .on(db)
            .await
            .required()
    }

    /// The post and its tags (created when missing) in one transaction: all or nothing.
    pub async fn create_with_tags(new: &PostInput, db: &Db) -> orm::Result<Post> {
        db.transaction(async |tx| {
            let mut tags = Vec::new();
            for name in &new.tags {
                let (tag, _) = Tag::filter(Tag::name.eq(name.as_str()))
                    .first_or_create_with(|| Tag::new().set(Tag::name, name.as_str()))
                    .on(tx)
                    .await?;
                tags.push(tag);
            }
            let mut post = Post::new()
                .set(Post::author_id, Id::new(new.author_id))
                .set(Post::title, new.title.as_str())
                .set(Post::content, new.content.as_str());
            if new.publish {
                post = post.set(Post::published_at, Some(tx.now()));
            }
            let post = post.create().on(tx).await?;
            post.assoc(Post::tags).replace(&tags).on(tx).await?;
            Ok(post)
        })
        .await
    }

    pub async fn update_with(self, changes: &PostPatch, db: &Db) -> orm::Result<Post> {
        self.change()
            .set_some(Post::title, changes.title.as_deref())
            .set_some(Post::content, changes.content.as_deref())
            .update()
            .on(db)
            .await
    }
}
