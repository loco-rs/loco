//! Medrecords (KPI 17 round, D1118): migrations and models. STI people, encrypted ssn, counter
//! caches, polymorphic notes, a has_many through with scopes, optimistic locking, callbacks.

use std::sync::{Mutex, OnceLock};

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};

pub struct CreateMedrecords;

impl Change for CreateMedrecords {
    fn change(&self, s: &mut Schema) {
        s.create_table("people", |t| {
            t.id();
            t.string("kind").limit(12);
            t.string("name").limit(40);
            t.text("ssn").null();
            t.string("specialty").limit(20).null();
            t.integer("visits_count").default(0);
            t.integer("notes_count").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("visits", |t| {
            t.id();
            t.big_integer("patient_id");
            t.big_integer("physician_id");
            t.enum_text("status", ["scheduled", "completed", "cancelled"]);
            t.integer("fee_cents");
            t.integer("notes_count").default(0);
            t.integer("lock_version").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.index(&["patient_id"][..]);
            t.foreign_key("patient_id", "people", "id");
            t.foreign_key("physician_id", "people", "id");
        });
        s.create_table("notes", |t| {
            t.id();
            t.morph("noteable");
            t.text("body");
            t.timestamp("created_at");
        });
        s.create_table("conditions", |t| {
            t.id();
            t.string("code").limit(8);
            t.string("name").limit(30);
            t.boolean("chronic");
            t.unique("code");
        });
        s.create_table("diagnoses", |t| {
            t.id();
            t.big_integer("patient_id");
            t.big_integer("condition_id");
            t.boolean("active");
            t.foreign_key("patient_id", "people", "id");
            t.foreign_key("condition_id", "conditions", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000003, "create_medrecords", CreateMedrecords),
    )
    .up()
    .await
    .expect("migrate");
}

/// The keys both sides configure (Rails: `ActiveRecord::Encryption.configure`).
pub struct Ssn;
impl Scheme for Ssn {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        static KEYS: OnceLock<Encryptor> = OnceLock::new();
        KEYS.get_or_init(|| {
            let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
                "primary_key": "primary-secret",
                "deterministic_key": "deterministic-secret",
                "key_derivation_salt": "medrecords-salt",
                "support_unencrypted_data": false,
            }))
            .expect("config");
            Encryptor::new(&config).expect("encryptor")
        })
    }
}

/// Callback order, recorded as the callbacks run (the Ruby twin appends to a global array).
pub static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn log(event: &str) {
    HISTORY.lock().expect("history").push(event.to_owned());
}
pub fn take_history() -> Vec<String> {
    std::mem::take(&mut *HISTORY.lock().expect("history"))
}

#[db_enum(text)]
pub enum PersonKind {
    #[stored("Patient")]
    Patient,
    #[stored("Physician")]
    Physician,
}

#[db_enum(text)]
pub enum Status {
    Scheduled,
    Completed,
    Cancelled,
}

#[model(table_name = "people", sti(column = kind))]
pub struct Person {
    pub id: Id<Person>,
    pub kind: Option<PersonKind>,
    pub name: String,
    pub ssn: Option<Encrypted<Ssn>>,
    pub specialty: Option<String>,
    pub visits_count: i32,
    pub notes_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "people", sti(column = kind, kinds = [PersonKind::Patient]), callbacks)]
#[has_many(visits: Visit, foreign_key = patient_id, counter_cache = visits_count)]
#[has_many(notes: Note, as = noteable, counter_cache = notes_count)]
#[has_many(diagnoses: Diagnosis, foreign_key = patient_id)]
#[has_many(conditions: Condition, through = diagnoses, source = condition)]
#[has_many(active_conditions: Condition, through = diagnoses, source = condition,
    scope_on = |q: Query<Diagnosis>| q.filter(Diagnosis::active.eq(true)))]
#[has_many(chronic_conditions: Condition, through = diagnoses, source = condition,
    scope = |q: Query<Condition>| q.filter(Condition::chronic.eq(true)))]
pub struct Patient {
    pub id: Id<Patient>,
    pub kind: PersonKind,
    #[validate(presence, length(minimum = 3, maximum = 40))]
    pub name: String,
    #[validate(uniqueness(allow_null))]
    pub ssn: Option<Encrypted<Ssn>>,
    #[column(default)]
    pub visits_count: i32,
    #[column(default)]
    pub notes_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Patient {
    fn callbacks(chain: &mut Chain<Self>) {
        // `before_validation { self.name = name.squish }`
        chain.before_validation(|draft| {
            if let Some(name) = draft.get(Self::name) {
                let squished = name.split_whitespace().collect::<Vec<_>>().join(" ");
                draft.set(Self::name, squished);
            }
            Ok(())
        });
    }
}

#[model(table_name = "people", sti(column = kind, kinds = [PersonKind::Physician]))]
#[has_many(visits: Visit, foreign_key = physician_id)]
pub struct Physician {
    pub id: Id<Physician>,
    pub kind: PersonKind,
    pub name: String,
    pub specialty: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[sti_enum(base = Person, kind = PersonKind, column = kind)]
pub enum AnyPerson {
    #[base]
    Person(Person),
    Patient(Patient),
    Physician(Physician),
}

#[model(callbacks)]
#[belongs_to(patient: Patient, foreign_key = patient_id, counter_cache = visits_count)]
#[belongs_to(physician: Physician, foreign_key = physician_id)]
#[has_many(notes: Note, as = noteable, counter_cache = notes_count)]
pub struct Visit {
    pub id: Id<Visit>,
    pub patient_id: Id<Patient>,
    pub physician_id: Id<Physician>,
    pub status: Status,
    #[validate(range(min = 0))]
    pub fee_cents: i32,
    #[column(default)]
    pub notes_count: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Visit {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| {
                log("before_validation");
                Ok(())
            })
            .after_validation(|_| {
                log("after_validation");
                Ok(())
            })
            .before_save(|draft| {
                // Rails: `throw :abort if status_was == "completed" && status == "scheduled"`
                let was = draft.record().map(|r| r.status.clone());
                if draft.get(Self::status) == Some(Status::Scheduled)
                    && was == Some(Status::Completed)
                {
                    log("before_save:abort");
                    return Err(Error::aborted::<Self>(Op::Update));
                }
                log("before_save");
                Ok(())
            })
            .before_create(|_| {
                log("before_create");
                Ok(())
            })
            .after_create(|_| {
                log("after_create");
                Ok(())
            })
            .before_update(|_| {
                log("before_update");
                Ok(())
            })
            .after_update(|_| {
                log("after_update");
                Ok(())
            })
            .after_save(|_| {
                log("after_save");
                Ok(())
            })
            .after_commit(|_, _| log("after_commit"));
    }
}

#[model]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Patient = "Person", Visit, counter_cache = notes_count)]
    pub noteable: NoteNoteable,
    pub body: String,
    pub created_at: Timestamp,
}

#[model]
#[has_many(diagnoses: Diagnosis)]
pub struct Condition {
    pub id: Id<Condition>,
    pub code: String,
    pub name: String,
    pub chronic: bool,
}

#[model]
#[belongs_to(patient: Patient, foreign_key = patient_id)]
#[belongs_to(condition: Condition, foreign_key = condition_id)]
pub struct Diagnosis {
    pub id: Id<Diagnosis>,
    pub patient_id: Id<Patient>,
    pub condition_id: Id<Condition>,
    pub active: bool,
}
