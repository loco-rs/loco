//! Models whose name is a type parameter of the generated code, or whose module would be a word
//! of the language.

use super::common::sqlite;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "mn_vs")]
#[has_many(matches: Match, foreign_key = home_id)]
pub struct V {
    pub id: Id<V>,
    #[validate(presence)]
    pub t: String,
}

#[model(table_name = "mn_matches")]
#[belongs_to(home: V)]
#[has_many(types: Type)]
pub struct Match {
    pub id: Id<Match>,
}

#[model(table_name = "mn_types")]
#[belongs_to(r#match: Match)]
#[belongs_to(e: E, optional)]
pub struct Type {
    pub id: Id<Type>,
    #[polymorphic(V, E)]
    pub what: Option<TypeWhat>,
}

#[model(table_name = "mn_es")]
#[has_many(types: Type)]
#[has_many(noted: Type, as = what)]
pub struct E {
    pub id: Id<E>,
}

#[model(table_name = "mn_crates")]
pub struct Crate {
    pub id: Id<Crate>,
}

#[model(table_name = "mn_ts")]
#[has_many(ls: L)]
pub struct T {
    pub id: Id<T>,
}

#[model(table_name = "mn_ls")]
#[belongs_to(t: T)]
pub struct L {
    pub id: Id<L>,
    pub s: S,
}

#[db_enum(text)]
pub enum S {
    On,
    Off,
}

#[tokio::test]
async fn models_of_any_name_work() {
    let db = &sqlite().await;
    for sql in [
        "CREATE TABLE mn_vs (id INTEGER PRIMARY KEY, t text NOT NULL)",
        "CREATE TABLE mn_matches (id INTEGER PRIMARY KEY, home_id bigint NOT NULL)",
        "CREATE TABLE mn_types (id INTEGER PRIMARY KEY, match_id bigint NOT NULL, e_id bigint, what_type text, what_id bigint)",
        "CREATE TABLE mn_es (id INTEGER PRIMARY KEY)",
        "CREATE TABLE mn_crates (id INTEGER PRIMARY KEY)",
        "CREATE TABLE mn_ts (id INTEGER PRIMARY KEY)",
        "CREATE TABLE mn_ls (id INTEGER PRIMARY KEY, t_id bigint NOT NULL, s text NOT NULL)",
    ] {
        raw::execute(sql).run().on(db).await.unwrap();
    }
    let v = V::new().set(V::t, "x").create().on(db).await.unwrap();
    let game = Match::new()
        .set(Match::home_id, v.id)
        .create()
        .on(db)
        .await
        .unwrap();
    let e = E::new().create().on(db).await.unwrap();
    Type::new()
        .set(Type::match_id, game.id)
        .set(Type::what, TypeWhat::E(e.id))
        .create()
        .on(db)
        .await
        .unwrap();
    let vs = V::query()
        .includes(V::matches.includes(Match::types))
        .all()
        .on(db)
        .await
        .unwrap();
    assert_eq!(vs[0].matches()[0].types().len(), 1);
    assert_eq!(e.related(E::noted).count().on(db).await.unwrap(), 1);
    Crate::new().create().on(db).await.unwrap();
    let t = T::new().create().on(db).await.unwrap();
    L::new()
        .set(L::t_id, t.id)
        .set(L::s, S::On)
        .create()
        .on(db)
        .await
        .unwrap();
    let ls = L::query()
        .joins(L::t)
        .filter(L::s.eq(S::On))
        .all()
        .on(db)
        .await
        .unwrap();
    assert_eq!(ls.len(), 1);
}
