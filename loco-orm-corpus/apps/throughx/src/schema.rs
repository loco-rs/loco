//! Throughx (D1929): migrations and models for has_many through.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateThroughx;

impl Change for CreateThroughx {
    fn change(&self, s: &mut Schema) {
        s.create_table("doctors", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("patients", |t| {
            t.id();
            t.string("name").limit(20);
            t.boolean("vip").default(false);
        });
        s.create_table("appointments", |t| {
            t.id();
            t.big_integer("doctor_id");
            t.big_integer("patient_id");
            t.string("status").limit(12).default("pending");
            t.integer("fee").default(0);
            t.index(&["doctor_id"][..]);
            t.index(&["patient_id"][..]);
            t.foreign_key("doctor_id", "doctors", "id");
            t.foreign_key("patient_id", "patients", "id");
        });
        s.create_table("countries", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("cities", |t| {
            t.id();
            t.big_integer("country_id");
            t.string("name").limit(20);
            t.foreign_key("country_id", "countries", "id");
        });
        s.create_table("people", |t| {
            t.id();
            t.big_integer("city_id");
            t.string("name").limit(20);
            t.foreign_key("city_id", "cities", "id");
        });
        s.create_table("pets", |t| {
            t.id();
            t.big_integer("person_id");
            t.string("name").limit(20);
            t.string("kind").limit(10);
            t.foreign_key("person_id", "people", "id");
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(20);
        });
        s.create_table("videos", |t| {
            t.id();
            t.string("title").limit(20);
        });
        s.create_table("taggings", |t| {
            t.id();
            t.big_integer("tag_id");
            t.morph("taggable");
            t.foreign_key("tag_id", "tags", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000007, "create_throughx", CreateThroughx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(appointments: Appointment)]
#[has_many(patients: Patient, through = appointments, source = patient)]
#[has_many(confirmed_appointments: Appointment, foreign_key = doctor_id, scope = |q| q.filter(Appointment::status.eq("confirmed")))]
#[has_many(confirmed_patients: Patient, through = confirmed_appointments, source = patient)]
#[has_many(vip_patients: Patient, through = appointments, source = patient, scope = |q| q.filter(Patient::vip.eq(true)))]
pub struct Doctor {
    pub id: Id<Doctor>,
    pub name: String,
}

#[model]
#[has_many(appointments: Appointment)]
#[has_many(doctors: Doctor, through = appointments, source = doctor)]
pub struct Patient {
    pub id: Id<Patient>,
    pub name: String,
    #[column(default, initial = no)]
    pub vip: bool,
}

fn no() -> bool {
    false
}
fn pending() -> String {
    "pending".to_owned()
}

#[model]
#[belongs_to(doctor: Doctor)]
#[belongs_to(patient: Patient)]
pub struct Appointment {
    pub id: Id<Appointment>,
    pub doctor_id: Id<Doctor>,
    pub patient_id: Id<Patient>,
    #[column(default, initial = pending)]
    pub status: String,
    #[column(default)]
    pub fee: i32,
}

#[model]
#[has_many(cities: City)]
#[has_many(people: Person, through = cities, source = people)]
#[has_many(pets: Pet, through = people, source = pets)]
pub struct Country {
    pub id: Id<Country>,
    pub name: String,
}

#[model]
#[belongs_to(country: Country)]
#[has_many(people: Person)]
#[has_many(pets: Pet, through = people, source = pets)]
pub struct City {
    pub id: Id<City>,
    pub country_id: Id<Country>,
    pub name: String,
}

#[model]
#[belongs_to(city: City)]
#[has_many(pets: Pet)]
pub struct Person {
    pub id: Id<Person>,
    pub city_id: Id<City>,
    pub name: String,
}

#[model]
#[belongs_to(person: Person)]
pub struct Pet {
    pub id: Id<Pet>,
    pub person_id: Id<Person>,
    pub name: String,
    pub kind: String,
}

#[model]
#[has_many(taggings: Tagging)]
#[has_many(posts: Post, through = taggings, source = taggable, source_type = Post)]
#[has_many(videos: Video, through = taggings, source = taggable, source_type = Video)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model]
#[has_many(taggings: Tagging, as = taggable)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model]
#[has_many(taggings: Tagging, as = taggable)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Video {
    pub id: Id<Video>,
    pub title: String,
}

#[model]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Id<Tag>,
    #[polymorphic(Post, Video)]
    pub taggable: TaggingTaggable,
}
