//! A strict record refuses the rows of an association it did not preload, and answers what Rails
//! answers without loading the association: counts, sums, `exists`, `ids`, `find` and `find_by`.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "sag_users")]
#[has_many(posts: SagPost, foreign_key = user_id)]
pub struct SagUser {
    pub id: Id<SagUser>,
    pub name: String,
}

#[model(table_name = "sag_posts", strict_loading_by_default)]
#[belongs_to(user: SagUser)]
pub struct SagPost {
    pub id: Id<SagPost>,
    pub user_id: Id<SagUser>,
    pub title: String,
    pub likes: i32,
}

#[tokio::test]
async fn a_strict_record_answers_what_loads_no_association() {
    let mut all = vec![sqlite().await];
    all.extend(pg("sag").await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY AUTOINCREMENT"
        } else {
            "bigserial PRIMARY KEY"
        };
        for table in [
            "users (id PK, name text NOT NULL)",
            "posts (id PK, user_id bigint NOT NULL, title text NOT NULL, likes integer NOT NULL)",
        ] {
            raw::execute(&format!("CREATE TABLE sag_{}", table.replace("PK", pk)))
                .run()
                .on(db)
                .await
                .unwrap();
        }
        let user = SagUser::new()
            .set(SagUser::name, "u")
            .create()
            .on(db)
            .await
            .unwrap();
        for (title, likes) in [("a", 2), ("b", 3)] {
            SagPost::new()
                .set(SagPost::user, &user)
                .set(SagPost::title, title)
                .set(SagPost::likes, likes)
                .create()
                .on(db)
                .await
                .unwrap();
        }
        let user = user.strict_loading();
        let posts = || user.related(SagUser::posts);

        assert_eq!(posts().count().on(db).await.unwrap(), 2);
        assert_eq!(posts().distinct().count().on(db).await.unwrap(), 2);
        assert_eq!(posts().limit(1).count().on(db).await.unwrap(), 1);
        assert!(posts().exists().on(db).await.unwrap());
        assert_eq!(posts().sum(SagPost::likes).on(db).await.unwrap(), Some(5));
        assert_eq!(
            posts().maximum(SagPost::likes).on(db).await.unwrap(),
            Some(3)
        );
        assert_eq!(
            posts()
                .group(SagPost::title)
                .count()
                .on(db)
                .await
                .unwrap()
                .len(),
            2
        );
        let ids = posts().ids().on(db).await.unwrap();
        assert_eq!(ids.len(), 2);
        assert_eq!(posts().find(ids[0]).on(db).await.unwrap().title, "a");
        let found = posts().find_by(SagPost::title.eq("b")).on(db).await;
        assert_eq!(found.unwrap().map(|post| post.likes), Some(3));

        let refused = |error: Option<Error>| {
            assert!(
                matches!(error, Some(Error::StrictLoading { .. })),
                "{error:?}"
            );
        };
        refused(posts().all().on(db).await.err());
        refused(posts().first().on(db).await.err());
        refused(posts().take().on(db).await.err());
        refused(posts().pluck(SagPost::title).on(db).await.err());
        // The other side, strict by declaration.
        let post = SagPost::find(ids[0]).on(db).await.unwrap();
        assert!(post.related(SagPost::user).exists().on(db).await.unwrap());
        refused(post.related(SagPost::user).sole().on(db).await.err());
    }
}
