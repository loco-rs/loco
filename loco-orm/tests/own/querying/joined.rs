//! Which joins of a query are one, as Rails' `JoinDependency` decides it: by the association, not by the table.
use super::*;

#[model(table_name = "jn_people")]
#[has_many(posts: Post, foreign_key = person_id)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(twos: Comment, through = posts, source = twos)]
#[has_many(split_twos: Comment, through = posts, source = twos, disable_joins)]
#[has_many(best: Post, foreign_key = person_id, scope = |q| q.order(Post::score.desc()))]
#[has_many(split: Comment, through = best, source = comments, disable_joins)]
pub struct Person {
    pub id: Id<Person>,
    pub rank: i64,
}

#[model(table_name = "jn_posts")]
#[has_many(comments: Comment)]
#[has_many(ranked: Comment, scope = |q| q.order(Comment::score.desc()))]
#[has_many(taggings: Tagging)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(twos: Comment, scope = |q| q.filter(Comment::score.eq(2)))]
#[has_many(flagged: Comment, scope = |q| q.filter(Comment::score.gt(2)))]
pub struct Post {
    pub id: Id<Post>,
    pub person_id: Id<Person>,
    pub score: i64,
}

#[model(table_name = "jn_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub score: i64,
}

#[model(table_name = "jn_tags")]
#[has_many(taggings: Tagging)]
#[has_many(posts: Post, through = taggings, source = post)]
pub struct Tag {
    pub id: Id<Tag>,
}

#[model(table_name = "jn_taggings")]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

/// Two people; posts 1 (score 5) and 2 (score 3) of the first, 3 (score 7) of the second; comments 1..3 (scores 1..3)
/// on post 1 and 4 (score 4) on post 3; tag 1 on every post, tag 2 on post 1.
async fn worlds(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE jn_people (id bigint PRIMARY KEY, rank bigint NOT NULL)",
            "CREATE TABLE jn_posts (id bigint PRIMARY KEY, person_id bigint NOT NULL, score bigint NOT NULL)",
            "CREATE TABLE jn_comments (id bigint PRIMARY KEY, post_id bigint NOT NULL, score bigint NOT NULL)",
            "CREATE TABLE jn_tags (id bigint PRIMARY KEY)",
            "CREATE TABLE jn_taggings (id bigint PRIMARY KEY, post_id bigint NOT NULL, tag_id bigint NOT NULL)",
            "INSERT INTO jn_people VALUES (1, 10), (2, 20)",
            "INSERT INTO jn_posts VALUES (1, 1, 5), (2, 1, 3), (3, 2, 7)",
            "INSERT INTO jn_comments VALUES (1, 1, 1), (2, 1, 2), (3, 1, 3), (4, 3, 4)",
            "INSERT INTO jn_tags VALUES (1), (2)",
            "INSERT INTO jn_taggings VALUES (1, 1, 1), (2, 2, 1), (3, 3, 1), (4, 1, 2)",
        ] {
            run(&db, sql).await;
        }
        out.push(db);
    }
    out
}

/// `joins` of two associations over one table reads it twice, whatever their conditions.
#[tokio::test]
async fn two_associations_over_one_table_are_two_joins() {
    for db in worlds("own_jn_two").await {
        // Post.joins(:comments).joins(:ranked).count
        let both = Post::query().joins(Post::comments).joins(Post::ranked);
        assert_eq!(both.count().on(&db).await.unwrap(), 10);
        // Tag.joins(:posts).joins(:taggings).count, in either order
        let posts = Tag::query().joins(Tag::posts).joins(Tag::taggings);
        assert_eq!(posts.count().on(&db).await.unwrap(), 10);
        let taggings = Tag::query().joins(Tag::taggings).joins(Tag::posts);
        assert_eq!(taggings.count().on(&db).await.unwrap(), 10);
        // The same association twice is one join.
        let same = Tag::query().joins(Tag::posts).left_joins(Tag::posts);
        assert_eq!(same.count().on(&db).await.unwrap(), 4);
    }
}

/// An eager load reads its own rows, not those another association joined.
#[tokio::test]
async fn an_eager_load_does_not_read_the_join_of_another_association() {
    for db in worlds("own_jn_eager").await {
        // Post.joins(:flagged).eager_load(:ranked)
        let posts = Post::query()
            .joins(Post::flagged)
            .eager_load(Post::ranked)
            .order(Post::id)
            .all()
            .on(&db)
            .await
            .unwrap();
        let read: Vec<_> = posts
            .iter()
            .map(|p| {
                let mut of: Vec<_> = p.ranked().iter().map(|c| *c.id.get()).collect();
                of.sort_unstable();
                (*p.id.get(), of)
            })
            .collect();
        assert_eq!(read, [(1, vec![1, 2, 3]), (3, vec![4])]);
        // Post.joins(:comments).eager_load(:ranked).sum(:score): 5 * 9 + 7
        let sum = Post::query()
            .joins(Post::comments)
            .eager_load(Post::ranked)
            .sum(Post::score);
        assert_eq!(sum.on(&db).await.unwrap(), Some(52));
    }
}

/// Outer joins share the links of a `through` they both pass; inner ones do not.
#[tokio::test]
async fn outer_joins_share_the_links_they_both_pass() {
    for db in worlds("own_jn_outer").await {
        // Person.left_joins(:posts).eager_load(:comments).sum(:rank): posts 1 (3 comments), 2 and 3
        let left = Person::query()
            .left_joins(Person::posts)
            .eager_load(Person::comments)
            .sum(Person::rank);
        assert_eq!(left.on(&db).await.unwrap(), Some(60));
        // Person.left_joins(:comments).left_joins(:posts).count
        let after = Person::query()
            .left_joins(Person::comments)
            .left_joins(Person::posts);
        assert_eq!(after.count().on(&db).await.unwrap(), 5);
        // Person.joins(:posts).joins(:comments).count: 2 * 3 + 1
        let inner = Person::query().joins(Person::posts).joins(Person::comments);
        assert_eq!(inner.count().on(&db).await.unwrap(), 7);
    }
}

/// `includes` of an association the query joins is read from that join, so each record comes once
/// (Rails `joined_includes_values`); after `left_joins` it stays a preload.
#[tokio::test]
async fn an_include_of_a_joined_association_is_read_from_the_join() {
    for db in worlds("own_jn_includes").await {
        let log = support::statements(&db);
        let joined = Post::query().joins(Post::tags).includes(Post::tags);
        assert!(joined.eager_loading());
        let rows = joined.order(Post::id).all().on(&db).await.unwrap();
        let rows: Vec<_> = rows.iter().map(|p| (*p.id.get(), p.tags().len())).collect();
        assert_eq!(rows, [(1, 2), (2, 1), (3, 1)]);
        assert_eq!(log.all().len(), 1);

        let left = Post::query().left_joins(Post::tags).includes(Post::tags);
        assert!(!left.eager_loading());
        let rows = left.order(Post::id).all().on(&db).await.unwrap();
        let rows: Vec<_> = rows.iter().map(|p| *p.id.get()).collect();
        assert_eq!(rows, [1, 1, 2, 3]);
        let preload = Post::query().joins(Post::tags).preload(Post::tags);
        assert!(!preload.eager_loading());
        let other = Post::query().joins(Post::taggings).includes(Post::tags);
        assert!(!other.eager_loading());
    }
}

/// `ids` groups by the key when the query has an include, one record or many; joins alone repeat it.
#[tokio::test]
async fn ids_come_once_with_an_include() {
    for db in worlds("own_jn_ids").await {
        let joined = || Post::query().left_joins(Post::tags).order(Post::id);
        assert_eq!(joined().ids().on(&db).await.unwrap().len(), 4);
        let with = joined().includes(Post::comments).ids().on(&db).await;
        assert_eq!(with.unwrap().len(), 3);
        // Tagging.joins(tag: :taggings).includes(:post).limit(3).ids
        let one = Tagging::query()
            .joins(Tagging::tag)
            .join_as::<Others, _, _>(Others::col(Tagging::tag_id).eq(Tag::id))
            .includes(Tagging::post)
            .order(Tagging::id)
            .limit(3);
        let keys = one.ids().on(&db).await.unwrap();
        assert_eq!(keys.iter().map(|k| *k.get()).collect::<Vec<_>>(), [1, 2, 3]);
    }
}

loco_orm::alias!(pub Others = Tagging as "others");

/// A table that join text names already is read under Rails' alias by a relation that joins it too. A typed column names the
/// table of the text.
#[tokio::test]
async fn a_relation_joins_a_table_beside_join_text() {
    let text = "INNER JOIN jn_comments ON jn_comments.post_id = jn_posts.id";
    for db in worlds("own_jn_text").await {
        // Post.joins(text).left_joins(:comments): 3 * 3 + 1
        let twice = Post::query().joins_sql(text).left_joins(Post::comments);
        assert_eq!(twice.count().on(&db).await.unwrap(), 10);
        // .where(comments: {score: 1}) is the text's comment; the three comments are the relation's.
        let with = Post::query()
            .joins_sql(text)
            .filter(loco_orm::raw::condition("jn_comments.score = 1"));
        let rows = with.eager_load(Post::comments).all().on(&db).await.unwrap();
        let rows: Vec<_> = rows
            .iter()
            .map(|p| (*p.id.get(), p.comments().len()))
            .collect();
        assert_eq!(rows, [(1, 3)]);
        // A link on the way: Person.joins(posts text).eager_load(:comments).sum(:rank)
        let posts = "INNER JOIN \"jn_posts\" on \"jn_posts\".person_id = jn_people.id";
        let people = Person::query()
            .joins_sql(posts)
            .eager_load(Person::comments);
        assert_eq!(people.count().on(&db).await.unwrap(), 2);
        // Inside a subselect the name is free.
        let inner = "INNER JOIN (SELECT t.id FROM jn_tags t JOIN jn_comments ON jn_comments.id = t.id) x ON x.id = jn_posts.id";
        let free = Post::query()
            .joins_sql(inner)
            .joins(Post::comments)
            .filter(Comment::score.ge(1));
        assert_eq!(free.count().on(&db).await.unwrap(), 3);
    }
}

/// An include reads each record once, also when the source of the query gives its row twice.
#[tokio::test]
async fn an_eager_load_counts_a_record_of_a_repeating_source_once() {
    let twice =
        "(SELECT * FROM jn_comments UNION ALL SELECT * FROM jn_comments WHERE id = 1) jn_comments";
    for db in worlds("own_jn_source").await {
        let all = || Comment::query().from_text(twice);
        assert_eq!(all().count().on(&db).await.unwrap(), 5);
        let with = || all().eager_load(Comment::post);
        assert_eq!(with().count().on(&db).await.unwrap(), 4);
        let ids = with()
            .order(Comment::id)
            .limit(2)
            .ids()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(ids.iter().map(|id| *id.get()).collect::<Vec<_>>(), [1, 2]);
    }
}

/// A `disable_joins` chain with an ordered link: a distinct `pluck` is no statement PostgreSQL refuses.
#[tokio::test]
async fn a_distinct_pluck_of_an_ordered_chain() {
    for db in worlds("own_jn_chain").await {
        let ann = Person::find(1).on(&db).await.unwrap();
        let ids = ann
            .related(Person::split)
            .distinct()
            .order(Comment::id)
            .pluck(Comment::id);
        let ids = ids.on(&db).await.unwrap();
        assert_eq!(
            ids.iter().map(|id| *id.get()).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        // Rails: distinct.limit(2).pluck(:id) and .count are of the first records.
        // Comment 0 is on the post that comes last.
        run(&db, "INSERT INTO jn_comments VALUES (0, 2, 9)").await;
        let once = || {
            ann.related(Person::split)
                .distinct()
                .order(Comment::id.asc())
        };
        let whole = once().limit(2).all().on(&db).await.unwrap();
        let whole: Vec<i64> = whole.iter().map(|c| *c.id.get()).collect();
        assert_eq!(whole, [1, 2]);
        assert_eq!(once().limit(2).count().on(&db).await.unwrap(), 2);
        assert_eq!(once().offset(1).count().on(&db).await.unwrap(), 3);
        assert!(once().offset(1).exists().on(&db).await.unwrap());
        for ids in [
            once().limit(2).ids().on(&db).await.unwrap(),
            once().limit(2).pluck(Comment::id).on(&db).await.unwrap(),
        ] {
            let ids: Vec<i64> = ids.iter().map(|id| *id.get()).collect();
            assert_eq!(ids, whole);
        }
        let last = ann
            .related(Person::split)
            .distinct()
            .order(Comment::score.desc())
            .offset(2)
            .limit(2)
            .pluck((Comment::id, Comment::post_id));
        let last = last.on(&db).await.unwrap();
        let last: Vec<_> = last.iter().map(|(c, p)| (*c.get(), *p.get())).collect();
        assert_eq!(last, [(1, 1), (0, 2)]);
    }
}

/// `merge` replaces a condition of the scope on the same column, through `disable_joins` as through a join.
#[tokio::test]
async fn a_merge_replaces_the_scope_of_a_chain() {
    for db in worlds("own_jn_merge").await {
        let ann = Person::find(1).on(&db).await.unwrap();
        let low = || Comment::filter(Comment::score.eq(1));
        let joined = ann.related(Person::twos).merge(low()).count();
        assert_eq!(joined.on(&db).await.unwrap(), 1);
        let split = ann.related(Person::split_twos).merge(low()).count();
        assert_eq!(split.on(&db).await.unwrap(), 1);
        assert_eq!(
            ann.related(Person::split_twos)
                .count()
                .on(&db)
                .await
                .unwrap(),
            1
        );
    }
}
