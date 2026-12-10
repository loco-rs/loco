//! Conference (KPI 17 round 3, D1045): migrations and models. Nested `has_many through`, scopes to merge.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateConference;

impl Change for CreateConference {
    fn change(&self, s: &mut Schema) {
        s.create_table("conferences", |t| {
            t.id();
            t.string("name").limit(30);
            t.string("city").limit(30);
            t.integer("year");
        });
        s.create_table("tracks", |t| {
            t.id();
            t.big_integer("conference_id");
            t.string("name").limit(30);
            t.integer("level");
            t.index(&["conference_id"][..]);
            t.foreign_key("conference_id", "conferences", "id");
        });
        s.create_table("talks", |t| {
            t.id();
            t.big_integer("track_id");
            t.string("title").limit(60);
            t.integer("minutes");
            t.string("kind").limit(12);
            t.index(&["track_id"][..]);
            t.foreign_key("track_id", "tracks", "id");
        });
        s.create_table("speakers", |t| {
            t.id();
            t.string("name").limit(30);
            t.string("country").limit(2);
        });
        s.create_table("appearances", |t| {
            t.id();
            t.big_integer("talk_id");
            t.big_integer("speaker_id");
            t.string("role").limit(8).default("co");
            t.index(&["talk_id"][..]);
            t.index(&["speaker_id"][..]);
            t.foreign_key("talk_id", "talks", "id");
            t.foreign_key("speaker_id", "speakers", "id");
        });
        s.create_table("attendees", |t| {
            t.id();
            t.string("name").limit(30);
            t.string("country").limit(2);
        });
        s.create_table("registrations", |t| {
            t.id();
            t.big_integer("conference_id");
            t.big_integer("attendee_id");
            t.string("ticket").limit(10);
            t.integer("paid");
            t.foreign_key("conference_id", "conferences", "id");
            t.foreign_key("attendee_id", "attendees", "id");
        });
        s.create_table("ratings", |t| {
            t.id();
            t.big_integer("talk_id");
            t.big_integer("attendee_id");
            t.integer("score");
            t.foreign_key("talk_id", "talks", "id");
            t.foreign_key("attendee_id", "attendees", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000003, "create_conference", CreateConference),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(tracks: Track, dependent = delete)]
#[has_many(talks: Talk, through = tracks, source = talks)]
#[has_many(appearances: Appearance, through = talks, source = appearances)]
#[has_many(speakers: Speaker, through = appearances, source = speaker)]
#[has_many(registrations: Registration, dependent = delete)]
#[has_many(attendees: Attendee, through = registrations, source = attendee)]
pub struct Conference {
    pub id: Id<Conference>,
    pub name: String,
    pub city: String,
    pub year: i32,
}

#[model]
#[belongs_to(conference: Conference)]
#[has_many(talks: Talk, dependent = delete)]
#[has_many(appearances: Appearance, through = talks, source = appearances)]
#[has_many(speakers: Speaker, through = appearances, source = speaker)]
pub struct Track {
    pub id: Id<Track>,
    pub conference_id: Id<Conference>,
    pub name: String,
    pub level: i32,
}

#[model]
#[belongs_to(track: Track)]
#[has_many(appearances: Appearance, dependent = delete)]
#[has_many(speakers: Speaker, through = appearances, source = speaker)]
#[has_many(ratings: Rating, dependent = delete)]
pub struct Talk {
    pub id: Id<Talk>,
    pub track_id: Id<Track>,
    pub title: String,
    pub minutes: i32,
    pub kind: String,
}

#[model]
#[has_many(appearances: Appearance, dependent = delete)]
#[has_many(talks: Talk, through = appearances, source = talk)]
pub struct Speaker {
    pub id: Id<Speaker>,
    pub name: String,
    pub country: String,
}

#[model]
#[belongs_to(talk: Talk)]
#[belongs_to(speaker: Speaker)]
pub struct Appearance {
    pub id: Id<Appearance>,
    pub talk_id: Id<Talk>,
    pub speaker_id: Id<Speaker>,
    #[column(default)]
    pub role: String,
}

#[model]
#[has_many(registrations: Registration, dependent = delete)]
#[has_many(ratings: Rating, dependent = delete)]
pub struct Attendee {
    pub id: Id<Attendee>,
    pub name: String,
    pub country: String,
}

#[model]
#[belongs_to(conference: Conference)]
#[belongs_to(attendee: Attendee)]
pub struct Registration {
    pub id: Id<Registration>,
    pub conference_id: Id<Conference>,
    pub attendee_id: Id<Attendee>,
    pub ticket: String,
    pub paid: i32,
}

#[model]
#[belongs_to(talk: Talk)]
#[belongs_to(attendee: Attendee)]
pub struct Rating {
    pub id: Id<Rating>,
    pub talk_id: Id<Talk>,
    pub attendee_id: Id<Attendee>,
    pub score: i32,
}

/// Scopes.
impl Talk {
    pub fn kind_is(k: &str) -> Cond<Talk> {
        Talk::kind.eq(k)
    }
    pub fn at_least(m: i32) -> Cond<Talk> {
        Talk::minutes.ge(m)
    }
    pub fn under(m: i32) -> Cond<Talk> {
        Talk::minutes.lt(m)
    }
    pub fn in_track(t: i64) -> Cond<Talk> {
        Talk::track_id.eq(Id::<Track>::new(t))
    }
}
