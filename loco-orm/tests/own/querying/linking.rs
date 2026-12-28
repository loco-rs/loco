//! Several targets linked at once, and the relation of a record that is not saved.
use super::*;

#[model(table_name = "lk_posts")]
#[belongs_to(author: Author)]
#[has_many(taggings: Tagging)]
#[has_many(tags: Tag, through = taggings)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
}

#[model(table_name = "lk_authors")]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "lk_tags")]
pub struct Tag {
    pub id: Id<Tag>,
}

#[model(table_name = "lk_taggings")]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

/// Rows without a key, addressed by the post.
#[model(table_name = "lk_taggings", primary_key = none, query_constraints = (post_id, tag_id))]
pub struct Mark {
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

async fn blog(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        for sql in [
            &format!("CREATE TABLE lk_posts (id {key}, author_id bigint)"),
            &format!("CREATE TABLE lk_authors (id {key})"),
            &format!("CREATE TABLE lk_tags (id {key})"),
            &format!(
                "CREATE TABLE lk_taggings (id {key}, post_id bigint NOT NULL, tag_id bigint NOT NULL CHECK (tag_id < 3))"
            ),
            "INSERT INTO lk_posts (author_id) VALUES (NULL)",
            "INSERT INTO lk_authors (id) VALUES (1), (2)",
            "INSERT INTO lk_tags (id) VALUES (1), (2), (3)",
        ] {
            run(&db, sql).await;
        }
        out.push(db);
    }
    out
}

/// Rails `post.tags.concat(a, b)`: a join row each, all or none.
#[tokio::test]
async fn push_all_links_every_target_or_none() {
    for db in blog("own_lk_push").await {
        let db = &db;
        let post = Post::find(1).on(db).await.unwrap();
        let tags = Tag::query().order(Tag::id).all().on(db).await.unwrap();
        let proxy = post.assoc(Post::tags);
        let refused = proxy.push_all(&tags).on(db).await;
        assert!(refused.is_err(), "{refused:?}");
        assert_eq!(Tagging::count().on(db).await.unwrap(), 0);
        let joined = proxy.push_all(&tags[..2]).on(db).await.unwrap();
        let linked: Vec<_> = joined.iter().map(|join| join.tag_id).collect();
        assert_eq!(linked, [tags[0].id, tags[1].id]);
        assert!(proxy.push_all(&[]).on(db).await.unwrap().is_empty());
        assert_eq!(proxy.load().on(db).await.unwrap().len(), 2);
    }
}

/// `post = Post.new(author: a); post.author = b; post.author`: the later value.
#[tokio::test]
async fn an_unsaved_record_reads_the_later_of_two_values() {
    for db in blog("own_lk_twice").await {
        let db = &db;
        let post = Post::new()
            .set(Post::author_id, Id::new(1))
            .set(Post::author_id, Id::new(2));
        let author = post.related(Post::author).first().on(db).await.unwrap();
        assert_eq!(author.map(|a| a.id), Some(Id::new(2)));
    }
}

/// Rails `Post.select(:id, :author_id).first.author`, and the error when the select left out `author_id`.
#[tokio::test]
async fn a_row_in_part_reads_its_relations() {
    for db in blog("own_lk_partial").await {
        let db = &db;
        Post::new()
            .set(Post::author_id, Id::new(2))
            .create()
            .on(db)
            .await
            .unwrap();
        let rows = Post::query()
            .order(Post::id)
            .select_partial((Post::id, Post::author_id));
        let rows = rows.all().on(db).await.unwrap();
        let none = rows[0].related(Post::author).unwrap().first().on(db).await;
        assert!(none.unwrap().is_none());
        let author = rows[1].related(Post::author).unwrap().first().on(db).await;
        assert_eq!(author.unwrap().map(|a| a.id), Some(Id::new(2)));
        let bare = Post::query().select_partial(Post::id).first().on(db).await;
        let refused = bare.unwrap().unwrap().related(Post::author).err();
        assert!(matches!(
            refused,
            Some(Error::MissingAttribute {
                column: "author_id",
                ..
            })
        ));
    }
}

/// Rails `relation.load.sole` and `.ids`; and `last` of a model that only names `query_constraints`.
#[tokio::test]
async fn loaded_rows_and_rows_without_a_key() {
    for db in blog("own_lk_loaded").await {
        let db = &db;
        let tags = Tag::query().order(Tag::id).load().on(db).await.unwrap();
        assert_eq!(tags.ids(), [Id::new(1), Id::new(2), Id::new(3)]);
        assert!(matches!(tags.sole(), Err(Error::MultipleRows { .. })));
        let none = Tagging::query().load().on(db).await.unwrap();
        assert!(matches!(none.sole(), Err(Error::NotFound { .. })));
        let post = Post::query().load().on(db).await.unwrap();
        assert_eq!(post.sole().unwrap().id, Id::new(1));

        let tags = [tags.records()[1].clone(), tags.records()[0].clone()];
        let proxy = post.sole().unwrap().assoc(Post::tags);
        proxy.push_all(&tags).on(db).await.unwrap();
        let last = Mark::query().last().on(db).await.unwrap().unwrap();
        assert_eq!(last.tag_id, Id::new(2));
        let first = Mark::query().first().on(db).await.unwrap().unwrap();
        assert_eq!(first.tag_id, Id::new(1));
    }
}
