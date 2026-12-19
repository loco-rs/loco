//! Guild steps G01..G18 (D1841): habtm, has_one through, has_many through three hops, inverse_of,
//! self-referential and scoped associations. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::{avg_decimal, count_distinct, count_of, sum};
use loco_orm::prelude::*;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::schema::{Assignment, Badge, Crest, Guild, Member, Quest, Skill};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("G01", |db| Box::pin(g01(db))),
    ("G02", |db| Box::pin(g02(db))),
    ("G03", |db| Box::pin(g03(db))),
    ("G04", |db| Box::pin(g04(db))),
    ("G05", |db| Box::pin(g05(db))),
    ("G06", |db| Box::pin(g06(db))),
    ("G07", |db| Box::pin(g07(db))),
    ("G08", |db| Box::pin(g08(db))),
    ("G09", |db| Box::pin(g09(db))),
    ("G10", |db| Box::pin(g10(db))),
    ("G11", |db| Box::pin(g11(db))),
    ("G12", |db| Box::pin(g12(db))),
    ("G13", |db| Box::pin(g13(db))),
    ("G14", |db| Box::pin(g14(db))),
    ("G15", |db| Box::pin(g15(db))),
    ("G16", |db| Box::pin(g16(db))),
    ("G17", |db| Box::pin(g17(db))),
    ("G18", |db| Box::pin(g18(db))),
];

fn ids<T>(v: Vec<Id<T>>) -> Vec<i64> {
    let mut v: Vec<i64> = v.into_iter().map(Id::into_inner).collect();
    v.sort();
    v
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

async fn names(q: Query<Member>, db: &Db) -> Vec<String> {
    q.order(Member::id)
        .select(Member::name)
        .all(db)
        .await
        .unwrap()
}

async fn skill_ids(m: &Member, db: &Db) -> Vec<i64> {
    ids(m.related(Member::skills).ids(db).await.unwrap())
}

async fn join_rows(db: &Db) -> i64 {
    // The join table has no model: count the (member, skill) pairs by joining from the member side.
    Member::query()
        .joins(Member::skills)
        .count(db)
        .await
        .unwrap()
}

/// G01 habtm reads: both directions, preload, ids, per-skill counts through a left join.
async fn g01(db: &Db) -> Value {
    let m1 = Member::find(1, db).await.unwrap();
    let all = Member::query()
        .order(Member::id)
        .includes(Member::skills)
        .all(db)
        .await
        .unwrap();
    let all: Vec<Value> = all
        .iter()
        .map(|m| {
            json!([
                m.name,
                sorted(m.skills().iter().map(|s| s.name.clone()).collect())
            ])
        })
        .collect();
    let per: Vec<(String, i64)> = Skill::query()
        .left_joins(Skill::members)
        .group(Skill::name)
        .order(Skill::name)
        .select((Skill::name, count_of(Member::id)))
        .all(db)
        .await
        .unwrap();
    json!({
        "m1": m1.related(Member::skills).order(Skill::name).select(Skill::name).all(db).await.unwrap(),
        "alchemists": Skill::find(3, db).await.unwrap().related(Skill::members).order(Member::name).select(Member::name).all(db).await.unwrap(),
        "all": all,
        "ids": skill_ids(&m1, db).await,
        "per_skill": per.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>(),
    })
}

/// G02 has_one and has_one through: preload, missing, associated.
async fn g02(db: &Db) -> Value {
    let rows = Member::query()
        .order(Member::id)
        .includes(Member::badge)
        .includes(Member::crest)
        .all(db)
        .await
        .unwrap();
    let rows: Vec<Value> = rows
        .iter()
        .map(|m| {
            json!([
                m.name,
                m.badge().map(|b| b.title.clone()),
                m.crest().map(|c| c.motto.clone())
            ])
        })
        .collect();
    json!({
        "rows": rows,
        "no_badge": names(Member::filter(Member::badge.missing()), db).await,
        "no_crest": names(Member::filter(Member::crest.missing()), db).await,
        "with_crest": names(Member::filter(Member::crest.exists()), db).await,
    })
}

/// G03 has_many through three hops.
async fn g03(db: &Db) -> Value {
    let mut per = Vec::new();
    for g in Guild::query().order(Guild::id).all(db).await.unwrap() {
        let worked: Vec<String> = g
            .related(Guild::quests_worked)
            .order(Quest::id)
            .select(Quest::title)
            .all(db)
            .await
            .unwrap();
        per.push(json!([
            g.name,
            g.related(Guild::assignments).count(db).await.unwrap(),
            worked,
            g.related(Guild::quests_worked)
                .distinct()
                .count(db)
                .await
                .unwrap(),
            g.related(Guild::quests).count(db).await.unwrap(),
        ]));
    }
    let g1 = Guild::find(1, db).await.unwrap();
    let hours: Option<i64> = g1
        .related(Guild::assignments)
        .select(sum(Assignment::hours))
        .first(db)
        .await
        .unwrap()
        .flatten();
    json!({"per_guild": per, "hours": hours.unwrap_or(0)})
}

/// G04 nested preload through associations.
async fn g04(db: &Db) -> Value {
    let gs = Guild::query()
        .order(Guild::id)
        .includes(Guild::quests_worked)
        .all(db)
        .await
        .unwrap();
    let gs: Vec<Value> = gs
        .iter()
        .map(|g| {
            json!([
                g.name,
                sorted(g.quests_worked().iter().map(|q| q.title.clone()).collect())
            ])
        })
        .collect();
    let nested = Guild::query()
        .order(Guild::id)
        .includes(Guild::members.order(Member::id).includes(Member::skills))
        .all(db)
        .await
        .unwrap();
    let nested: Vec<Value> = nested
        .iter()
        .map(|g| {
            json!([
                g.name,
                g.members()
                    .iter()
                    .map(|m| m.skills().len())
                    .collect::<Vec<_>>()
            ])
        })
        .collect();
    let qs = Quest::query()
        .order(Quest::id)
        .includes(Quest::members)
        .all(db)
        .await
        .unwrap();
    let qs: Vec<Value> = qs
        .iter()
        .map(|q| {
            json!([
                q.title,
                sorted(q.members().iter().map(|m| m.name.clone()).collect())
            ])
        })
        .collect();
    json!({"quests_worked": gs, "skill_counts": nested, "members_of_quest": qs})
}

/// G05 self-referential belongs_to / has_many.
async fn g05(db: &Db) -> Value {
    let dara = Member::find(4, db).await.unwrap();
    let mentor = dara
        .related(Member::mentor)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let grand = mentor
        .related(Member::mentor)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let great = grand.related(Member::mentor).first(db).await.unwrap();
    let tree = Member::query()
        .order(Member::id)
        .includes(Member::mentor)
        .includes(Member::apprentices)
        .all(db)
        .await
        .unwrap();
    let tree: Vec<Value> = tree
        .iter()
        .map(|m| {
            json!([
                m.name,
                m.mentor().map(|x| x.name.clone()),
                sorted(m.apprentices().iter().map(|a| a.name.clone()).collect())
            ])
        })
        .collect();
    json!({
        "mentor": mentor.name,
        "grand": grand.name,
        "great": great.map(|g| g.name),
        "apprentices_of_1": names(Member::find(1, db).await.unwrap().related(Member::apprentices), db).await,
        "apprentices_of_2": names(Member::find(2, db).await.unwrap().related(Member::apprentices), db).await,
        "roots": names(Member::filter(Member::mentor_id.is_null()), db).await,
        "leaves": names(Member::filter(Member::apprentices.missing()), db).await,
        "mentors": Member::filter(Member::apprentices.exists())
            .distinct()
            .order(Member::name)
            .select(Member::name)
            .all(db)
            .await
            .unwrap(),
        "tree": tree,
    })
}

/// G06 through a habtm and through a self-reference.
async fn g06(db: &Db) -> Value {
    let m1 = Member::find(1, db).await.unwrap();
    let e = Member::find(5, db).await.unwrap();
    let pre = Member::query()
        .order(Member::id)
        .includes(Member::apprentice_skills)
        .all(db)
        .await
        .unwrap();
    let pre: Vec<Value> = pre
        .iter()
        .map(|m| {
            json!([
                m.name,
                sorted(
                    m.apprentice_skills()
                        .iter()
                        .map(|s| s.name.clone())
                        .collect()
                )
            ])
        })
        .collect();
    json!({
        "apprentice_skills": m1.related(Member::apprentice_skills).order(Skill::id).select(Skill::name).all(db).await.unwrap(),
        "distinct": m1.related(Member::apprentice_skills).distinct().order(Skill::name).select(Skill::name).all(db).await.unwrap(),
        "elio": e.related(Member::apprentice_skills).order(Skill::id).select(Skill::name).all(db).await.unwrap(),
        "guild_skills": Guild::find(2, db).await.unwrap().related(Guild::skills).distinct().order(Skill::name).select(Skill::name).all(db).await.unwrap(),
        "guild1_count": Guild::find(1, db).await.unwrap().related(Guild::skills).count(db).await.unwrap(),
        "preload": pre,
    })
}

/// G07 scoped associations.
async fn g07(db: &Db) -> Value {
    let g = Guild::find(1, db).await.unwrap();
    let pre = Guild::query()
        .order(Guild::id)
        .includes(Guild::veterans)
        .includes(Guild::open_quests)
        .all(db)
        .await
        .unwrap();
    let pre: Vec<Value> = pre
        .iter()
        .map(|x| {
            json!([
                x.name,
                x.veterans()
                    .iter()
                    .map(|m| m.name.clone())
                    .collect::<Vec<_>>(),
                x.open_quests()
                    .iter()
                    .map(|q| q.title.clone())
                    .collect::<Vec<_>>()
            ])
        })
        .collect();
    let joined: Vec<(String, i64)> = Guild::query()
        .joins(Guild::veterans)
        .group(Guild::name)
        .order(Guild::name)
        .select((Guild::name, loco_orm::expr::count()))
        .all(db)
        .await
        .unwrap();
    json!({
        "veterans": g.related(Guild::veterans).select(Member::name).all(db).await.unwrap(),
        "open": g.related(Guild::open_quests).select(Quest::title).all(db).await.unwrap(),
        "vcount": g.related(Guild::veterans).count(db).await.unwrap(),
        "narrowed": g.related(Guild::veterans).filter(Member::rank.le(3)).select(Member::name).all(db).await.unwrap(),
        "preload": pre,
        "joined": joined.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>(),
        "open_joined": Guild::query().joins(Guild::open_quests).distinct().order(Guild::name).select(Guild::name).all(db).await.unwrap(),
    })
}

/// G08 inverse_of: a loaded child carries its parent.
async fn g08(db: &Db) -> Value {
    let gs = Guild::query()
        .order(Guild::id)
        .includes(Guild::members)
        .all(db)
        .await
        .unwrap();
    let names: Vec<Vec<String>> = gs
        .iter()
        .map(|g| {
            let mut v: Vec<String> = g.members().iter().map(|m| m.guild().name.clone()).collect();
            v.dedup();
            v
        })
        .collect();
    json!({"loaded": loco_orm::has_inverse(Guild::members), "names": names, "same": gs.iter().all(|g| g.members().iter().all(|m| m.guild().id == g.id))})
}

/// G09 exists, empty and size over associations; missing.
async fn g09(db: &Db) -> Value {
    let m = Member::find(9, db).await.unwrap();
    let e = Member::find(1, db).await.unwrap();
    let g1 = Guild::find(1, db).await.unwrap();
    json!({
        "empty": !m.related(Member::skills).exists(db).await.unwrap(),
        "size": e.related(Member::skills).count(db).await.unwrap(),
        "exists": e.related(Member::skills).filter(Skill::name.eq("runes")).exists(db).await.unwrap(),
        "none": m.related(Member::skills).exists(db).await.unwrap(),
        "no_members": Guild::filter(Guild::members.missing()).order(Guild::id).select(Guild::name).all(db).await.unwrap(),
        "no_assignments": Quest::filter(Quest::assignments.missing()).order(Quest::id).select(Quest::title).all(db).await.unwrap(),
        "unused": Skill::filter(Skill::members.missing()).order(Skill::id).select(Skill::name).all(db).await.unwrap(),
        "g1_members": g1.related(Guild::members).count(db).await.unwrap(),
        "rank5": g1.related(Guild::members).filter(Member::rank.eq(5)).exists(db).await.unwrap(),
        "rank6": g1.related(Guild::members).filter(Member::rank.eq(6)).exists(db).await.unwrap(),
    })
}

/// G10 aggregates across joined associations.
async fn g10(db: &Db) -> Value {
    let hours: Vec<(String, Option<i64>)> = Quest::query()
        .joins(Quest::assignments)
        .group(Quest::title)
        .order(Quest::title)
        .select((Quest::title, sum(Assignment::hours)))
        .all(db)
        .await
        .unwrap();
    let workers: Vec<(String, i64)> = Quest::query()
        .joins(Quest::members)
        .group(Quest::title)
        .order(Quest::title)
        .select((Quest::title, count_distinct(Member::id)))
        .all(db)
        .await
        .unwrap();
    let avg: Vec<(String, Option<Decimal>)> = Guild::query()
        .joins(Guild::members)
        .group(Guild::name)
        .order(Guild::name)
        .select((Guild::name, avg_decimal(Member::rank)))
        .all(db)
        .await
        .unwrap();
    json!({
        "hours": hours.iter().map(|(t, h)| json!([t, h])).collect::<Vec<_>>(),
        "workers": workers.iter().map(|(t, h)| json!([t, h])).collect::<Vec<_>>(),
        "avg_rank": avg.iter().map(|(n, a)| json!([n, format!("{:.2}", a.unwrap().round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero))])).collect::<Vec<_>>(),
        "cross": Guild::query().joins(Guild::quests_worked).filter(Quest::status.eq("open")).distinct().order(Guild::name).select(Guild::name).all(db).await.unwrap(),
    })
}

/// G11 filter through a join chain.
async fn g11(db: &Db) -> Value {
    json!({
        "open_work": Guild::query().joins(Guild::quests_worked).filter(Quest::status.eq("open")).distinct().order(Guild::name).select(Guild::name).all(db).await.unwrap(),
        "smith_guilds": Guild::query().joins(Guild::skills).filter(Skill::name.eq("smithing")).distinct().order(Guild::name).select(Guild::name).all(db).await.unwrap(),
        "crest_members": Member::query().joins(Member::crest).order(Member::id).select(Member::name).all(db).await.unwrap(),
        "left_crest": Member::query().left_joins(Member::crest).filter(Crest::id.is_null()).order(Member::id).select(Member::name).all(db).await.unwrap(),
        "dragon_slayers": Member::query().joins(Member::quests).filter(Quest::title.eq("Dragon")).order(Member::id).select(Member::name).all(db).await.unwrap(),
    })
}

/// G12 find through an association; not_found outside it.
async fn g12(db: &Db) -> Value {
    let g = Guild::find(1, db).await.unwrap();
    let other = match g.related(Guild::members).find(5, db).await {
        Ok(m) => json!(m.name),
        Err(Error::NotFound { .. }) => json!("not_found"),
        Err(e) => json!(format!("{e:?}")),
    };
    let m1 = Member::find(1, db).await.unwrap();
    let outside = match m1.related(Member::quests).find(3, db).await {
        Ok(q) => json!(q.title),
        Err(Error::NotFound { .. }) => json!("not_found"),
        Err(e) => json!(format!("{e:?}")),
    };
    json!({
        "own": g.related(Guild::members).find(2, db).await.unwrap().name,
        "other": other,
        "via_quest": m1.related(Member::quests).find(1, db).await.unwrap().title,
        "outside": outside,
    })
}

/// G13 habtm writers: push, delete, replace, set_ids, push_all, delete_all_of.
async fn g13(db: &Db) -> Value {
    let m = Member::find(9, db).await.unwrap();
    let s = |n: i64| Skill::find(n, db);
    let skills = m.assoc(Member::skills);
    let mut out = serde_json::Map::new();
    skills.push(&s(1).await.unwrap(), db).await.unwrap();
    skills.push(&s(2).await.unwrap(), db).await.unwrap();
    out.insert("pushed".into(), json!(skill_ids(&m, db).await));
    skills.delete(&s(2).await.unwrap(), db).await.unwrap();
    out.insert("deleted".into(), json!(skill_ids(&m, db).await));
    skills
        .replace(&[s(3).await.unwrap(), s(5).await.unwrap()], db)
        .await
        .unwrap();
    out.insert("replaced".into(), json!(skill_ids(&m, db).await));
    skills
        .set_ids([Id::<Skill>::new(1), Id::<Skill>::new(4)], db)
        .await
        .unwrap();
    out.insert("set_ids".into(), json!(skill_ids(&m, db).await));
    skills
        .push_all(&[s(6).await.unwrap(), s(2).await.unwrap()], db)
        .await
        .unwrap();
    out.insert("concat".into(), json!(skill_ids(&m, db).await));
    skills
        .delete_all_of(&[s(6).await.unwrap(), s(2).await.unwrap()], db)
        .await
        .unwrap();
    out.insert("delete_two".into(), json!(skill_ids(&m, db).await));
    out.insert("join_rows".into(), json!(join_rows(db).await));
    out.insert(
        "skill4".into(),
        json!(ids(s(4)
            .await
            .unwrap()
            .related(Skill::members)
            .ids(db)
            .await
            .unwrap())),
    );
    Value::Object(out)
}

/// G14 destroying a record removes its habtm join rows.
async fn g14(db: &Db) -> Value {
    let t = Member::new()
        .set(Member::guild_id, Id::<Guild>::new(3))
        .set(Member::name, "Temp")
        .set(Member::rank, 1)
        .create(db)
        .await
        .unwrap();
    t.assoc(Member::skills)
        .push(&Skill::find(1, db).await.unwrap(), db)
        .await
        .unwrap();
    t.assoc(Member::skills)
        .push(&Skill::find(6, db).await.unwrap(), db)
        .await
        .unwrap();
    let before = join_rows(db).await;
    t.destroy(db).await.unwrap();
    json!({
        "before": before,
        "after": join_rows(db).await,
        "gone": Member::filter(Member::name.eq("Temp")).exists(db).await.unwrap(),
        "falconry": Skill::find(6, db).await.unwrap().related(Skill::members).count(db).await.unwrap(),
    })
}

/// G15 has_one replace with dependent destroy, and destroy of the owner.
async fn g15(db: &Db) -> Value {
    let m = Member::new()
        .set(Member::guild_id, Id::<Guild>::new(3))
        .set(Member::name, "Nova")
        .set(Member::rank, 2)
        .create(db)
        .await
        .unwrap();
    let b = m
        .assoc(Member::badge)
        .create(Badge::new().set(Badge::title, "Tin"), db)
        .await
        .unwrap();
    b.assoc(Badge::crest)
        .create(Crest::new().set(Crest::motto, "Dust"), db)
        .await
        .unwrap();
    let before = json!([
        Badge::query().count(db).await.unwrap(),
        Crest::query().count(db).await.unwrap()
    ]);
    m.assoc(Member::badge)
        .set_new(Badge::new().set(Badge::title, "Tungsten"), db)
        .await
        .unwrap();
    let badge = m.related(Member::badge).first(db).await.unwrap().unwrap();
    let mid = json!([
        Badge::query().count(db).await.unwrap(),
        Crest::query().count(db).await.unwrap(),
        badge.title,
        m.related(Member::crest)
            .first(db)
            .await
            .unwrap()
            .map(|c| c.motto)
    ]);
    m.destroy(db).await.unwrap();
    json!({
        "before": before,
        "mid": mid,
        "after": [Badge::query().count(db).await.unwrap(), Crest::query().count(db).await.unwrap()],
        "gone": Member::filter(Member::name.eq("Nova")).exists(db).await.unwrap(),
    })
}

async fn assignment_rows(db: &Db) -> Vec<(i64, i32)> {
    let rows: Vec<(Id<Quest>, i32)> =
        Assignment::filter(Assignment::member_id.eq(Id::<Member>::new(9)))
            .order(Assignment::quest_id)
            .select((Assignment::quest_id, Assignment::hours))
            .all(db)
            .await
            .unwrap();
    rows.into_iter().map(|(q, h)| (q.into_inner(), h)).collect()
}

/// G16 has_many through writers.
async fn g16(db: &Db) -> Value {
    let m = Member::find(9, db).await.unwrap();
    let q5 = Quest::find(5, db).await.unwrap();
    let quests = m.assoc(Member::quests);
    quests.push(&q5, db).await.unwrap();
    quests
        .push(&Quest::find(6, db).await.unwrap(), db)
        .await
        .unwrap();
    let rows = assignment_rows(db).await;
    quests.delete(&q5, db).await.unwrap();
    let after: Vec<i64> = assignment_rows(db).await.into_iter().map(|r| r.0).collect();
    quests
        .set_ids([Id::<Quest>::new(1), Id::<Quest>::new(2)], db)
        .await
        .unwrap();
    let set: Vec<i64> = assignment_rows(db).await.into_iter().map(|r| r.0).collect();
    json!({
        "rows": rows,
        "after_delete": after,
        "set_ids": set,
        "quest_ids": ids(m.related(Member::quests).ids(db).await.unwrap()),
    })
}

/// G17 a rolled-back transaction leaves habtm and through rows alone.
async fn g17(db: &Db) -> Value {
    let m = Member::find(9, db).await.unwrap();
    let before = json!([
        skill_ids(&m, db).await,
        ids(m.related(Member::quests).ids(db).await.unwrap())
    ]);
    let r: Result<()> = db
        .transaction(async |tx| {
            m.assoc(Member::skills)
                .replace(&[Skill::find(5, tx).await?], tx)
                .await?;
            m.assoc(Member::quests)
                .set_ids([Id::<Quest>::new(3)], tx)
                .await?;
            Err(Error::aborted::<Member>(Op::Update))
        })
        .await;
    assert!(r.is_err());
    let m = Member::find(9, db).await.unwrap();
    json!({
        "before": before,
        "after": [skill_ids(&m, db).await, ids(m.related(Member::quests).ids(db).await.unwrap())],
    })
}

/// G18 closing state.
async fn g18(db: &Db) -> Value {
    let ms = Member::query()
        .order(Member::id)
        .includes(Member::skills.order(Skill::id))
        .all(db)
        .await
        .unwrap();
    json!({
        "members": Member::query().count(db).await.unwrap(),
        "badges": Badge::query().count(db).await.unwrap(),
        "crests": Crest::query().count(db).await.unwrap(),
        "assignments": Assignment::query().count(db).await.unwrap(),
        "joins": join_rows(db).await,
        "skills_of": ms.iter().map(|m| json!([m.name, m.skills().iter().map(|s| s.id.into_inner()).collect::<Vec<_>>()])).collect::<Vec<_>>(),
    })
}
