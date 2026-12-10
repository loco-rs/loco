//! Conference steps C01..C10 (KPI 17 round 3, D1045): nested has_many through, includes / preload / eager_load,
//! merge of scopes, or / and / not, calculations over joins, through writers, missing / associated, subqueries,
//! dependent destroy chains. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Appearance, Attendee, Conference, Rating, Registration, Speaker, Talk, Track};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("C01", |db| Box::pin(c01(db))),
    ("C02", |db| Box::pin(c02(db))),
    ("C03", |db| Box::pin(c03(db))),
    ("C04", |db| Box::pin(c04(db))),
    ("C05", |db| Box::pin(c05(db))),
    ("C06", |db| Box::pin(c06(db))),
    ("C07", |db| Box::pin(c07(db))),
    ("C08", |db| Box::pin(c08(db))),
    ("C09", |db| Box::pin(c09(db))),
    ("C10", |db| Box::pin(c10(db))),
];

async fn table_counts(db: &Db) -> Value {
    json!({
        "conferences": Conference::query().count(db).await.unwrap(),
        "tracks": Track::query().count(db).await.unwrap(),
        "talks": Talk::query().count(db).await.unwrap(),
        "speakers": Speaker::query().count(db).await.unwrap(),
        "appearances": Appearance::query().count(db).await.unwrap(),
        "attendees": Attendee::query().count(db).await.unwrap(),
        "registrations": Registration::query().count(db).await.unwrap(),
        "ratings": Rating::query().count(db).await.unwrap(),
    })
}

/// conference.01 has_many through, three links deep: talks, appearances, speakers.
async fn c01(db: &Db) -> Value {
    let rust = Conference::find(1, db).await.unwrap();
    let ruby = Conference::find(2, db).await.unwrap();
    let talks: Vec<i64> = rust
        .related(Conference::talks)
        .order_by(Talk::id)
        .select(Talk::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect();
    let appearances = rust
        .related(Conference::appearances)
        .count(db)
        .await
        .unwrap();
    let speakers: Vec<String> = rust
        .related(Conference::speakers)
        .order_by(Speaker::id)
        .select(Speaker::name)
        .all(db)
        .await
        .unwrap();
    let distinct_speakers: Vec<String> = rust
        .related(Conference::speakers)
        .distinct()
        .order_by(Speaker::name)
        .select(Speaker::name)
        .all(db)
        .await
        .unwrap();
    let distinct_count = rust
        .related(Conference::speakers)
        .distinct()
        .count(db)
        .await
        .unwrap();
    let web = Track::find(2, db).await.unwrap();
    let web_speakers: Vec<String> = web
        .related(Track::speakers)
        .order_by(Speaker::id)
        .select(Speaker::name)
        .all(db)
        .await
        .unwrap();
    let bo = Speaker::find(2, db).await.unwrap();
    let bo_talks: Vec<String> = bo
        .related(Speaker::talks)
        .order_by(Talk::id)
        .select(Talk::title)
        .all(db)
        .await
        .unwrap();
    let ruby_speakers: Vec<String> = ruby
        .related(Conference::speakers)
        .distinct()
        .order_by(Speaker::name)
        .select(Speaker::name)
        .all(db)
        .await
        .unwrap();
    json!({"talks": talks, "appearances": appearances, "speakers": speakers, "distinct": distinct_speakers,
           "distinct_count": distinct_count, "web": web_speakers, "bo_talks": bo_talks, "ruby": ruby_speakers})
}

/// conference.02 preload vs eager_load: a filter on the child either leaves the parent's collection whole or cuts it.
async fn c02(db: &Db) -> Value {
    // Rails `Conference.preload(:tracks).where(id: Track.where(level: 1).select(:conference_id))`: whole collections.
    let whole = Conference::query()
        .filter(Conference::tracks.any(Track::level.eq(1)))
        .order_by(Conference::id)
        .with(Conference::tracks)
        .all(db)
        .await
        .unwrap();
    let whole: Vec<Value> = whole
        .iter()
        .map(|c| {
            let mut names: Vec<String> = c.tracks().iter().map(|t| t.name.clone()).collect();
            names.sort();
            json!([c.name, names])
        })
        .collect();
    // Rails `Conference.eager_load(:tracks).where(tracks: { level: 1 })`: the collection holds only the matches.
    let cut = Conference::query()
        .join(Conference::tracks)
        .filter(Track::level.eq(1))
        .order_by(Conference::id)
        .with(Conference::tracks.filter(Track::level.eq(1)))
        .all(db)
        .await
        .unwrap();
    let cut: Vec<Value> = cut
        .iter()
        .map(|c| {
            let names: Vec<String> = c.tracks().iter().map(|t| t.name.clone()).collect();
            json!([c.name, names])
        })
        .collect();
    // Rails `Conference.preload(tracks: { talks: :speakers })`.
    let nested = Conference::query()
        .order_by(Conference::id)
        .with(Conference::tracks.with(Track::talks.with(Talk::speakers)))
        .all(db)
        .await
        .unwrap();
    let mut shape = Vec::new();
    for c in &nested {
        let mut tracks: Vec<(String, usize, usize)> = c
            .tracks()
            .iter()
            .map(|t| {
                let talks = t.talks();
                let speakers: usize = talks.iter().map(|x| x.speakers().len()).sum();
                (t.name.clone(), talks.len(), speakers)
            })
            .collect();
        tracks.sort();
        shape.push(json!([c.name, tracks]));
    }
    // Rails `Talk.preload(:speakers)`: the has_many through loaded for every talk at once.
    let talks = Talk::query()
        .order_by(Talk::id)
        .with(Talk::speakers)
        .all(db)
        .await
        .unwrap();
    let per_talk: Vec<usize> = talks.iter().map(|t| t.speakers().len()).collect();
    json!({"whole": whole, "cut": cut, "nested": shape, "per_talk": per_talk})
}

/// conference.03 merge of scopes: AND, same-column replacement, order and limit, a joined model's scope, rewhere.
async fn c03(db: &Db) -> Value {
    async fn ids(q: Query<Talk>, db: &Db) -> Vec<i64> {
        q.select(Talk::id)
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(Id::into_inner)
            .collect()
    }
    let and = ids(
        Talk::filter(Talk::kind_is("talk"))
            .merge(Talk::filter(Talk::at_least(50)))
            .order_by(Talk::id),
        db,
    )
    .await;
    let replaced = ids(
        Talk::filter(Talk::kind_is("talk"))
            .merge(Talk::filter(Talk::kind_is("workshop")))
            .order_by(Talk::id),
        db,
    )
    .await;
    let rewhere = ids(
        Talk::filter(Talk::kind_is("talk"))
            .rewhere(Talk::kind_is("keynote"))
            .order_by(Talk::id),
        db,
    )
    .await;
    let ordered = ids(
        Talk::query()
            .order_by(Talk::minutes)
            .merge(Talk::query().order_by(Talk::id.desc()))
            .limit(5),
        db,
    )
    .await;
    let limited = ids(
        Talk::query()
            .order_by(Talk::id)
            .limit(7)
            .merge(Talk::query().limit(2)),
        db,
    )
    .await;
    let joined: Vec<i64> = Talk::query()
        .join(Talk::track)
        .merge_joined(Track::filter(Track::level.eq(1)))
        .filter(Talk::at_least(45))
        .order_by(Talk::id)
        .select(Talk::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect();
    let chained = ids(
        Talk::filter(Talk::in_track(1))
            .merge(Talk::filter(Talk::under(100)))
            .merge(Talk::filter(Talk::in_track(3)))
            .order_by(Talk::id),
        db,
    )
    .await;
    json!({"and": and, "replaced": replaced, "rewhere": rewhere, "ordered": ordered, "limited": limited,
           "joined": joined, "chained": chained})
}

/// conference.04 or / and / not.
async fn c04(db: &Db) -> Value {
    async fn ids(q: Query<Talk>, db: &Db) -> Vec<i64> {
        q.order_by(Talk::id)
            .select(Talk::id)
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(Id::into_inner)
            .collect()
    }
    let or = ids(
        Talk::filter(Talk::kind_is("keynote")).or(Talk::filter(Talk::at_least(90))),
        db,
    )
    .await;
    // Rails 6.1+ `where.not(kind: "talk", minutes: 40)` is NOT (kind AND minutes).
    let nand = ids(
        Talk::filter(!(Talk::kind_is("talk") & Talk::minutes.eq(40))),
        db,
    )
    .await;
    let nested = ids(
        Talk::filter(Talk::kind_is("talk")).and(Talk::filter(Talk::under(40) | Talk::in_track(2))),
        db,
    )
    .await;
    let not_in = ids(
        Talk::filter(Talk::track_id.not_in_list([Id::<Track>::new(1), Id::new(2)])),
        db,
    )
    .await;
    let any_of = ids(
        Talk::filter(Cond::any_of(
            ["Zeitwerk", "Drivers", "Nope"].map(|w| Talk::title.eq(w)),
        )),
        db,
    )
    .await;
    let all_of = ids(
        Talk::filter(Cond::all_of([
            Talk::at_least(40),
            Talk::under(100),
            !Talk::kind_is("workshop"),
        ])),
        db,
    )
    .await;
    let speakers: Vec<String> = Speaker::filter(
        (Speaker::country.eq("US") | Speaker::country.eq("SE")) & !Speaker::name.eq("Bo"),
    )
    .order_by(Speaker::id)
    .select(Speaker::name)
    .all(db)
    .await
    .unwrap();
    let double_not = ids(Talk::filter(!!Talk::kind_is("keynote")), db).await;
    json!({"or": or, "nand": nand, "nested": nested, "not_in": not_in, "any_of": any_of, "all_of": all_of,
           "speakers": speakers, "double_not": double_not})
}

/// conference.05 calculations over joins and through relations.
async fn c05(db: &Db) -> Value {
    let minutes: Vec<(String, Option<i64>)> = Conference::query()
        .join(Conference::talks)
        .order_by(Conference::name)
        .group_by(Conference::name)
        .select((Conference::name, sum(Talk::minutes)))
        .all(db)
        .await
        .unwrap();
    let per_track: Vec<(String, i64)> = Track::query()
        .left_join(Track::talks)
        .order_by(Track::id)
        .group_by((Track::id, Track::name))
        .select((Track::name, count_of(Talk::id)))
        .all(db)
        .await
        .unwrap();
    let busy: Vec<(String, Option<i64>)> = Track::query()
        .join(Track::talks)
        .order_by(Track::id)
        .group_by((Track::id, Track::name))
        .having(sum(Talk::minutes).gt(100))
        .select((Track::name, sum(Talk::minutes)))
        .all(db)
        .await
        .unwrap();
    let distinct_speakers: Vec<(String, i64)> = Conference::query()
        .join(Conference::speakers)
        .order_by(Conference::name)
        .group_by(Conference::name)
        .select((Conference::name, count_distinct(Speaker::id)))
        .all(db)
        .await
        .unwrap();
    let lead_appearances: Vec<(String, i64)> = Speaker::query()
        .join(Speaker::talks)
        .join(Talk::appearances)
        .filter(Appearance::role.eq("lead"))
        .order_by(Speaker::name)
        .group_by(Speaker::name)
        .select((Speaker::name, count()))
        .all(db)
        .await
        .unwrap();
    let longest: Option<i32> = Speaker::filter(Speaker::name.eq("Bo"))
        .join(Speaker::talks)
        .maximum(Talk::minutes, db)
        .await
        .unwrap();
    let scores: Vec<(Id<Talk>, i64, Option<i64>)> = Rating::query()
        .order_by(Rating::talk_id)
        .group_by(Rating::talk_id)
        .select((Rating::talk_id, count(), sum(Rating::score)))
        .all(db)
        .await
        .unwrap();
    let scores: Vec<(i64, i64, Option<i64>)> = scores
        .into_iter()
        .map(|(t, n, s)| (t.into_inner(), n, s))
        .collect();
    let paid: Option<i64> = Conference::filter(Conference::name.eq("RustConf"))
        .join(Conference::registrations)
        .sum(Registration::paid, db)
        .await
        .unwrap();
    json!({"minutes": minutes, "per_track": per_track, "busy": busy, "distinct_speakers": distinct_speakers,
           "lead": lead_appearances, "bo_longest": longest, "scores": scores, "paid": paid})
}

/// conference.06 writing through a join model: `<<`, delete, replace, and the dependent rows left behind.
async fn c06(db: &Db) -> Value {
    let talk = Talk::find(3, db).await.unwrap();
    let ed = Speaker::find(5, db).await.unwrap();
    let before = Appearance::query().count(db).await.unwrap();
    talk.assoc(Talk::speakers).push(&ed, db).await.unwrap();
    let added = Appearance::filter(Appearance::talk_id.eq(Id::<Talk>::new(3)))
        .filter(Appearance::speaker_id.eq(Id::<Speaker>::new(5)))
        .select(Appearance::role)
        .all(db)
        .await
        .unwrap();
    let names = |q: Vec<String>| q;
    let after_push = names(
        talk.related(Talk::speakers)
            .order_by(Speaker::id)
            .select(Speaker::name)
            .all(db)
            .await
            .unwrap(),
    );
    let cy = Speaker::find(3, db).await.unwrap();
    talk.assoc(Talk::speakers).delete(&cy, db).await.unwrap();
    let after_delete = talk
        .related(Talk::speakers)
        .order_by(Speaker::id)
        .select(Speaker::name)
        .all(db)
        .await
        .unwrap();
    let keep: Vec<Speaker> =
        Speaker::filter(Speaker::id.in_list([Id::<Speaker>::new(1), Id::new(7)]))
            .order_by(Speaker::id)
            .all(db)
            .await
            .unwrap();
    talk.assoc(Talk::speakers).replace(&keep, db).await.unwrap();
    let after_replace = talk
        .related(Talk::speakers)
        .order_by(Speaker::id)
        .select(Speaker::name)
        .all(db)
        .await
        .unwrap();
    let cy_still = Speaker::find(3, db).await.is_ok();
    let appearances = Appearance::query().count(db).await.unwrap();
    json!({"before": before, "added_role": added, "after_push": after_push, "after_delete": after_delete,
           "after_replace": after_replace, "cy_still": cy_still, "appearances": appearances})
}

/// conference.07 missing / associated over has_many and has_many through, and left joins.
async fn c07(db: &Db) -> Value {
    let names = |v: Vec<String>| v;
    let no_talks = names(
        Speaker::filter(Speaker::talks.missing())
            .order_by(Speaker::id)
            .select(Speaker::name)
            .all(db)
            .await
            .unwrap(),
    );
    let some_talks = Speaker::filter(Speaker::talks.exists())
        .distinct()
        .count(db)
        .await
        .unwrap();
    let empty_tracks: Vec<String> = Track::filter(Track::talks.missing())
        .order_by(Track::id)
        .select(Track::name)
        .all(db)
        .await
        .unwrap();
    let unrated: Vec<i64> = Talk::filter(Talk::ratings.missing())
        .order_by(Talk::id)
        .select(Talk::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect();
    let leads: Vec<String> = Speaker::filter(Speaker::appearances.any(Appearance::role.eq("lead")))
        .order_by(Speaker::id)
        .select(Speaker::name)
        .all(db)
        .await
        .unwrap();
    let left: Vec<(String, Option<String>)> = Track::query()
        .left_join(Track::talks)
        .filter(Track::level.eq(2))
        .order_by(Track::id)
        .order_by(Talk::id)
        .select((Track::name, Talk::title))
        .all(db)
        .await
        .unwrap();
    // `missing()` over a `through` chain is Rails' `where.missing`: a LEFT JOIN along the whole chain, so a
    // conference with ANY talk-less track is reported (D1046). 2-hop here, 3-hop and 4-hop below.
    let conf_no_talks: Vec<String> = Conference::filter(Conference::talks.missing())
        .order_by(Conference::name)
        .select(Conference::name)
        .all(db)
        .await
        .unwrap();
    let track_no_speakers: Vec<String> = Track::filter(Track::speakers.missing())
        .order_by(Track::name)
        .select(Track::name)
        .all(db)
        .await
        .unwrap();
    let conf_no_speakers: Vec<String> = Conference::filter(Conference::speakers.missing())
        .order_by(Conference::name)
        .select(Conference::name)
        .all(db)
        .await
        .unwrap();
    // The NOT EXISTS answer: a conference with no talk at all.
    let conf_none: Vec<String> = Conference::filter(!Conference::talks.exists())
        .select(Conference::name)
        .all(db)
        .await
        .unwrap();
    json!({"no_talks": no_talks, "some_talks": some_talks, "empty_tracks": empty_tracks, "unrated": unrated,
           "leads": leads, "left": left, "conf_no_talks": conf_no_talks, "track_no_speakers": track_no_speakers, "conf_no_speakers": conf_no_speakers, "conf_none": conf_none})
}

/// conference.08 subqueries.
async fn c08(db: &Db) -> Value {
    let lead_talks: Vec<i64> = Talk::filter(
        Talk::id
            .in_query(Appearance::filter(Appearance::role.eq("lead")).select(Appearance::talk_id)),
    )
    .order_by(Talk::id)
    .select(Talk::id)
    .all(db)
    .await
    .unwrap()
    .into_iter()
    .map(Id::into_inner)
    .collect();
    let speaking =
        Speaker::filter(Speaker::id.in_query(Appearance::query().select(Appearance::speaker_id)))
            .count(db)
            .await
            .unwrap();
    let silent: Vec<String> = Speaker::filter(
        Speaker::id.not_in_query(Appearance::query().select(Appearance::speaker_id)),
    )
    .select(Speaker::name)
    .all(db)
    .await
    .unwrap();
    let big_spenders: Vec<String> = Attendee::filter(Attendee::id.in_query(
        Registration::filter(Registration::paid.ge(300)).select(Registration::attendee_id),
    ))
    .order_by(Attendee::id)
    .select(Attendee::name)
    .all(db)
    .await
    .unwrap();
    let rated_high = Talk::filter(
        Talk::id.in_query(Rating::filter(Rating::score.ge(5)).select(Rating::talk_id)),
    )
    .exists(db)
    .await
    .unwrap();
    let both: Vec<String> = Attendee::filter(
        Attendee::id.in_query(
            Registration::filter(Registration::conference_id.eq(Id::<Conference>::new(1)))
                .select(Registration::attendee_id),
        ) & Attendee::id.in_query(
            Registration::filter(Registration::conference_id.eq(Id::<Conference>::new(2)))
                .select(Registration::attendee_id),
        ),
    )
    .order_by(Attendee::id)
    .select(Attendee::name)
    .all(db)
    .await
    .unwrap();
    json!({"lead_talks": lead_talks, "speaking": speaking, "silent": silent, "big_spenders": big_spenders,
           "rated_high": rated_high, "both": both})
}

/// conference.09 through attendees, ordering and limits on a joined table, distinct pluck.
async fn c09(db: &Db) -> Value {
    let by_ticket: Vec<(String, i64)> = Registration::query()
        .order_by(Registration::ticket)
        .group_by(Registration::ticket)
        .select((Registration::ticket, count()))
        .all(db)
        .await
        .unwrap();
    let rust = Conference::find(1, db).await.unwrap();
    let attendees: Vec<String> = rust
        .related(Conference::attendees)
        .order_by(Attendee::name)
        .select(Attendee::name)
        .all(db)
        .await
        .unwrap();
    let top: Vec<String> = Talk::query()
        .join(Talk::track)
        .order_by(Track::level.desc())
        .order_by(Talk::id)
        .limit(3)
        .select(Talk::title)
        .all(db)
        .await
        .unwrap();
    let page: Vec<String> = Talk::query()
        .join(Talk::track)
        .order_by(Track::level)
        .order_by(Talk::minutes.desc())
        .order_by(Talk::id)
        .limit(3)
        .offset(2)
        .select(Talk::title)
        .all(db)
        .await
        .unwrap();
    let countries: Vec<String> = Conference::query()
        .join(Conference::speakers)
        .select(Speaker::country)
        .distinct()
        .order_by(Speaker::country)
        .all(db)
        .await
        .unwrap();
    let us_in_both: Vec<(String, i64)> = Attendee::query()
        .join(Attendee::registrations)
        .filter(Attendee::country.eq("US"))
        .order_by(Attendee::name)
        .group_by(Attendee::name)
        .having(count().gt(1))
        .select((Attendee::name, count()))
        .all(db)
        .await
        .unwrap();
    let conf_names: Vec<String> = Conference::query()
        .join(Conference::attendees)
        .filter(Attendee::country.eq("EG"))
        .select(Conference::name)
        .all(db)
        .await
        .unwrap();
    json!({"by_ticket": by_ticket, "attendees": attendees, "top": top, "page": page, "countries": countries,
           "us_in_both": us_in_both, "eg": conf_names})
}

/// conference.10 dependent destroy across three levels, counted before and after.
async fn c10(db: &Db) -> Value {
    let before = table_counts(db).await;
    let ruby = Conference::find(2, db).await.unwrap();
    ruby.delete(db).await.unwrap();
    let after = table_counts(db).await;
    let kept_speakers = Speaker::query().count(db).await.unwrap();
    let track = Track::find(1, db).await.unwrap();
    track.delete(db).await.unwrap();
    let after_track = table_counts(db).await;
    json!({"before": before, "after_conference": after, "speakers": kept_speakers, "after_track": after_track})
}
