//! Rails' `as_json` shapes: a `Json<T>` column embeds its document, a time has three
//! fraction digits, a decimal drops trailing zeros, and an included relation that is nil has no key.
use loco_orm::prelude::*;
use loco_orm::{Serializable, Spec};

#[derive(serde::Serialize)]
#[model(table_name = "d1857_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[derive(serde::Serialize)]
#[model(table_name = "d1857_posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    #[serde(serialize_with = "loco_orm::serializable::decimal_opt")]
    pub price: Option<Decimal>,
    #[serde(serialize_with = "loco_orm::serializable::timestamp")]
    pub created_at: Timestamp,
    pub meta: Json<serde_json::Value>,
}

fn post(price: Option<&str>) -> Post {
    Post {
        id: Id::new(1),
        author_id: None,
        price: price.map(|p| p.parse().unwrap()),
        created_at: "2026-03-01T12:00:00Z".parse().unwrap(),
        meta: Json(serde_json::json!({"a": [1, null]})),
    }
}

#[test]
fn column_shapes_follow_rails() {
    let json = Serializable::new(&post(Some("100.00"))).to_json().unwrap();
    assert_eq!(
        json,
        r#"{"id":1,"author_id":null,"price":"100.0","created_at":"2026-03-01T12:00:00.000Z","meta":{"a":[1,null]}}"#
    );
    let json = Serializable::new(&post(Some("12.50")))
        .only(Post::price)
        .to_json()
        .unwrap();
    assert_eq!(json, r#"{"price":"12.5"}"#);
    let json = Serializable::new(&post(None))
        .only(Post::price)
        .to_json()
        .unwrap();
    assert_eq!(json, r#"{"price":null}"#);
}

#[test]
fn nil_included_relation_has_no_key() {
    #[derive(serde::Serialize)]
    struct Loaded<'a> {
        #[serde(flatten)]
        post: &'a Post,
        author: Option<&'a Author>,
        authors: Vec<&'a Author>,
    }
    let p = post(None);
    let loaded = Loaded {
        post: &p,
        author: None,
        authors: vec![],
    };
    let json = Serializable::<_, Post>::of(&loaded)
        .only(Post::id)
        .include(Post::author, Spec::new().only(Author::name))
        .to_json()
        .unwrap();
    assert_eq!(json, r#"{"id":1}"#);
}

/// Rails writes an association only when `include:` names it, loaded or not, on every level.
#[test]
fn a_loaded_relation_that_is_not_included_is_left_out() {
    #[derive(serde::Serialize)]
    struct LoadedPost<'a> {
        id: i64,
        author: &'a Author,
    }
    #[derive(serde::Serialize)]
    struct LoadedAuthor<'a> {
        #[serde(flatten)]
        author: &'a Author,
        posts: Vec<LoadedPost<'a>>,
    }
    let a = Author {
        id: Id::new(2),
        name: "bo".into(),
    };
    let posts = vec![LoadedPost { id: 1, author: &a }];
    let loaded = LoadedAuthor { author: &a, posts };
    let view = || Serializable::<_, Author>::of(&loaded);
    assert_eq!(view().to_json().unwrap(), r#"{"id":2,"name":"bo"}"#);
    assert_eq!(
        view().except(Author::id).to_json().unwrap(),
        r#"{"name":"bo"}"#
    );
    assert_eq!(
        view()
            .include(Author::posts, Spec::new())
            .to_json()
            .unwrap(),
        r#"{"id":2,"name":"bo","posts":[{"id":1}]}"#
    );
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "d1857_m_authors")]
pub struct MAuthor {
    pub id: Id<MAuthor>,
    pub name: String,
}

#[derive(serde::Serialize)]
#[model(table_name = "d1857_m_posts")]
#[belongs_to(author: MAuthor)]
pub struct MPost {
    pub id: Id<MPost>,
    pub author_id: Id<MAuthor>,
}

#[test]
fn methods_inside_an_include() {
    #[derive(serde::Serialize)]
    struct Loaded<'a> {
        id: i64,
        author: &'a MAuthor,
        authors: Vec<&'a MAuthor>,
    }
    let a = MAuthor {
        id: Id::new(2),
        name: "bo".into(),
    };
    let loaded = Loaded {
        id: 1,
        author: &a,
        authors: vec![&a, &a],
    };
    let spec = Spec::<MAuthor>::new()
        .only(MAuthor::name)
        .method("shout", |a: &MAuthor| a.name.to_uppercase());
    let json = Serializable::<_, MPost>::of(&loaded)
        .only(MPost::id)
        .include(MPost::author, spec)
        .to_json()
        .unwrap();
    assert_eq!(json, r#"{"id":1,"author":{"name":"bo","shout":"BO"}}"#);
}
