use crate::dense;
use crate::migration::Migrator;
use crate::models::_entities::prelude::{Posts, Users};
use crate::models::{posts, users};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, DbErr, EntityTrait,
    IntoActiveModel, LoaderTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    TransactionTrait, prelude::DateTimeWithTimeZone,
};
use sea_orm_migration::MigratorTrait;
use serde_json::{Value, json};

pub type Res = Result<Value, DbErr>;

fn ts(s: &str) -> DateTimeWithTimeZone {
    DateTimeWithTimeZone::parse_from_rfc3339(s).expect("valid timestamp")
}

// 1
pub async fn migrate(db: &DatabaseConnection) -> Res {
    Migrator::up(db, None).await?;
    Ok(json!("ok"))
}

// 2
pub async fn seed(db: &DatabaseConnection) -> Res {
    let t0 = ts("2026-01-01T00:00:00Z");
    let mut ids = vec![];
    for (email, name) in [("alice@x.test", "Alice"), ("bob@x.test", "Bob")] {
        let u = users::ActiveModel {
            email: Set(email.to_owned()),
            name: Set(name.to_owned()),
            created_at: Set(t0),
            ..Default::default()
        }
        .insert(db)
        .await?;
        ids.push(u.id);
    }
    let rows = [
        (ids[0], "A1", Some("b"), 5, Some("2026-01-01T00:00:00Z")),
        (ids[0], "A2", None, 20, Some("2026-02-01T00:00:00Z")),
        (ids[0], "A3", Some("b"), 30, None),
        (ids[1], "B1", None, 15, Some("2026-03-01T00:00:00Z")),
    ];
    for (user_id, title, body, votes, published) in rows {
        posts::ActiveModel {
            user_id: Set(user_id),
            title: Set(title.to_owned()),
            body: Set(body.map(str::to_owned)),
            votes: Set(votes),
            published_at: Set(published.map(ts)),
            created_at: Set(t0),
            updated_at: Set(t0),
            ..Default::default()
        }
        .insert(db)
        .await?;
    }
    Ok(json!({"users": 2, "posts": 4}))
}

// 3
pub async fn find(db: &DatabaseConnection) -> Res {
    let by_pk = Users::find_by_id(1).one(db).await?;
    let by_email = users::Model::find_by_email(db, "bob@x.test").await?;
    Ok(json!({
        "by_pk": by_pk.map(|u| u.email),
        "by_email": by_email.map(|u| u.name),
    }))
}

// 4
pub async fn filter(db: &DatabaseConnection) -> Res {
    let titles: Vec<String> = Posts::find()
        .filter(posts::Column::Votes.gt(10))
        .filter(posts::Column::PublishedAt.is_not_null())
        .order_by_desc(posts::Column::PublishedAt)
        .limit(10)
        .all(db)
        .await?
        .into_iter()
        .map(|p| p.title)
        .collect();
    Ok(json!(titles))
}

// 5
pub async fn update(db: &DatabaseConnection) -> Res {
    let a1 = Posts::find()
        .filter(posts::Column::Title.eq("A1"))
        .one(db)
        .await?
        .ok_or(DbErr::RecordNotFound("A1".into()))?;
    let mut am = a1.into_active_model();
    am.title = Set("A1-edited".to_owned());
    let saved = am.update(db).await?;
    Ok(json!(saved.title))
}

/// 6 — returns the result plus a per-strategy statement count (filled by main from the SQL log).
pub async fn eager_find_with_related(db: &DatabaseConnection) -> Res {
    // compact entities: one LEFT JOIN query, rows folded per user in Rust
    let rows = Users::find()
        .find_with_related(Posts)
        .order_by_asc(users::Column::Id)
        .order_by_asc(posts::Column::Title)
        .all(db)
        .await?;
    Ok(json!(
        rows.into_iter()
            .map(|(u, ps)| json!({"email": u.email, "titles": ps.into_iter().map(|p| p.title).collect::<Vec<_>>()}))
            .collect::<Vec<_>>()
    ))
}

pub async fn eager_loader_trait(db: &DatabaseConnection) -> Res {
    // compact entities: LoaderTrait = 1 query for parents + 1 `IN (..)` query per relation
    let us = Users::find().order_by_asc(users::Column::Id).all(db).await?;
    let ps = us
        .load_many(Posts::find().order_by_asc(posts::Column::Title), db)
        .await?;
    Ok(json!(
        us.into_iter()
            .zip(ps)
            .map(|(u, ps)| json!({"email": u.email, "titles": ps.into_iter().map(|p| p.title).collect::<Vec<_>>()}))
            .collect::<Vec<_>>()
    ))
}

pub async fn eager_post_users(db: &DatabaseConnection) -> Res {
    // belongs_to: find_also_related = one LEFT JOIN query
    let rows = Posts::find()
        .find_also_related(Users)
        .order_by_asc(posts::Column::Id)
        .all(db)
        .await?;
    Ok(json!(
        rows.into_iter()
            .map(|(p, u)| json!({"title": p.title, "email": u.map(|u| u.email)}))
            .collect::<Vec<_>>()
    ))
}

pub async fn eager_entity_loader(db: &DatabaseConnection) -> Res {
    // dense entities: 2.0 Entity Loader (`Entity::load().with(..)`)
    let us = dense::users::Entity::load()
        .with(dense::posts::Entity)
        .order_by_asc(dense::users::Column::Id)
        .all(db)
        .await?;
    let users_json: Vec<Value> = us
        .into_iter()
        .map(|u| {
            let mut titles: Vec<String> = u.posts.iter().map(|p| p.title.clone()).collect();
            titles.sort();
            json!({"email": u.email, "titles": titles})
        })
        .collect();
    let ps = dense::posts::Entity::load()
        .with(dense::users::Entity)
        .order_by_asc(dense::posts::Column::Id)
        .all(db)
        .await?;
    let posts_json: Vec<Value> = ps
        .into_iter()
        .map(|p| json!({"title": p.title, "email": p.user.as_ref().map(|u| u.email.clone())}))
        .collect();
    Ok(json!({"users": users_json, "posts": posts_json}))
}

// 7
pub async fn count(db: &DatabaseConnection) -> Res {
    let rows: Vec<(String, i64)> = Users::find()
        .select_only()
        .column(users::Column::Email)
        .column_as(posts::Column::Id.count(), "n")
        .left_join(Posts)
        .group_by(users::Column::Id)
        .group_by(users::Column::Email)
        .order_by_asc(users::Column::Id)
        .into_tuple()
        .all(db)
        .await?;
    Ok(json!(rows.into_iter().map(|(e, n)| json!({"email": e, "posts": n})).collect::<Vec<_>>()))
}

// 8
pub async fn paginate(db: &DatabaseConnection) -> Res {
    let pager = Posts::find().order_by_asc(posts::Column::Id).paginate(db, 2);
    let page = pager.fetch_page(1).await?; // 0-based: page index 1 == "page 2"
    let total = pager.num_items().await?;
    Ok(json!({
        "titles": page.into_iter().map(|p| p.title).collect::<Vec<_>>(),
        "total": total,
    }))
}

// 9
pub async fn txn(db: &DatabaseConnection) -> Res {
    let t0 = ts("2026-01-01T00:00:00Z");
    let r = db
        .transaction::<_, (), DbErr>(|tx| {
            Box::pin(async move {
                let carol = users::ActiveModel {
                    email: Set("carol@x.test".into()),
                    name: Set("Carol".into()),
                    created_at: Set(t0),
                    ..Default::default()
                }
                .insert(tx)
                .await?;
                posts::ActiveModel {
                    user_id: Set(carol.id),
                    title: Set("C1".into()),
                    votes: Set(0),
                    created_at: Set(t0),
                    updated_at: Set(t0),
                    ..Default::default()
                }
                .insert(tx)
                .await?;
                Err(DbErr::Custom("rollback please".into()))
            })
        })
        .await;
    let carol = users::Model::find_by_email(db, "carol@x.test").await?;
    let c1 = Posts::find().filter(posts::Column::Title.eq("C1")).one(db).await?;
    assert!(carol.is_none() && c1.is_none(), "transaction did not roll back");
    Ok(json!({
        "error": r.err().map(|e| e.to_string()),
        "carol_exists": carol.is_some(),
        "post_exists": c1.is_some(),
    }))
}

// 10
pub async fn delete(db: &DatabaseConnection) -> Res {
    let res = Posts::delete_many()
        .filter(posts::Column::Title.eq("B1"))
        .exec(db)
        .await?;
    let remaining = Posts::find().count(db).await?;
    Ok(json!({"deleted": res.rows_affected, "remaining": remaining}))
}
