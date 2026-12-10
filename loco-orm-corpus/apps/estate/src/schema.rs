//! Estate (D1841): dependent chains (destroy, delete_all, nullify, restrict_with_error, restrict_with_exception),
//! autosave, validates_associated, before_destroy aborts. Migrations and models.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateEstate;

impl Change for CreateEstate {
    fn change(&self, s: &mut Schema) {
        s.create_table("estates", |t| {
            t.id();
            t.string("name").limit(40);
            t.string("status").limit(8);
        });
        s.create_table("parcels", |t| {
            t.id();
            t.big_integer("estate_id");
            t.string("label").limit(8);
            t.integer("acres");
            t.index(&["estate_id"][..]);
            t.foreign_key("estate_id", "estates", "id");
        });
        s.create_table("tenants", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("leases", |t| {
            t.id();
            t.big_integer("parcel_id");
            t.big_integer("tenant_id");
            t.integer("rent");
            t.boolean("locked").default(false);
            t.index(&["parcel_id"][..]);
            t.index(&["tenant_id"][..]);
            t.foreign_key("parcel_id", "parcels", "id");
            t.foreign_key("tenant_id", "tenants", "id");
        });
        s.create_table("deeds", |t| {
            t.id();
            t.big_integer("estate_id");
            t.string("title").limit(30);
            t.index(&["estate_id"][..]);
            t.foreign_key("estate_id", "estates", "id");
        });
        s.create_table("notes", |t| {
            t.id();
            t.big_integer("estate_id").null();
            t.string("body").limit(30);
            t.index(&["estate_id"][..]);
            t.foreign_key("estate_id", "estates", "id");
        });
        s.create_table("liens", |t| {
            t.id();
            t.big_integer("estate_id");
            t.integer("amount");
            t.index(&["estate_id"][..]);
            t.foreign_key("estate_id", "estates", "id");
        });
        s.create_table("heirs", |t| {
            t.id();
            t.big_integer("estate_id");
            t.string("name").limit(20);
            t.index(&["estate_id"][..]);
            t.foreign_key("estate_id", "estates", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000042, "create_estate", CreateEstate),
    )
    .up()
    .await
    .expect("migrate");
}

/// Callback order, recorded as the callbacks run (the Ruby twin appends to a global array).
pub static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn log(event: String) {
    HISTORY.lock().expect("history").push(event);
}
pub fn take_history() -> Vec<String> {
    std::mem::take(&mut *HISTORY.lock().expect("history"))
}

#[model]
#[has_many(heirs: Heir, dependent = restrict)]
#[has_many(parcels: Parcel, dependent = delete, autosave)]
#[has_one(deed: Deed, dependent = delete, validate)]
#[has_many(notes: Note, dependent = nullify)]
#[has_many(liens: Lien, dependent = delete_all)]
pub struct Estate {
    pub id: Id<Estate>,
    #[validate(presence)]
    pub name: String,
    pub status: String,
}

#[model]
#[belongs_to(estate: Estate)]
pub struct Heir {
    pub id: Id<Heir>,
    pub estate_id: Id<Estate>,
    pub name: String,
}

#[model(callbacks)]
#[belongs_to(estate: Estate)]
#[has_many(leases: Lease, dependent = delete)]
pub struct Parcel {
    pub id: Id<Parcel>,
    pub estate_id: Id<Estate>,
    #[validate(presence)]
    pub label: String,
    #[validate(range(min = 1))]
    pub acres: i32,
}

impl Callbacks for Parcel {
    fn callbacks(chain: &mut Chain<Self>) {
        // The Ruby model declares `before_destroy` above `has_many :leases, dependent: :destroy`.
        chain.destroy_hooks_before_dependents();
        chain.before_destroy_by(|row, by| {
            log(format!("parcel:{}:by_assoc={by}", row.id));
            Ok(())
        });
    }
}

#[model]
#[has_many(leases: Lease, dependent = restrict_with_error)]
pub struct Tenant {
    pub id: Id<Tenant>,
    pub name: String,
}

#[model(callbacks)]
#[belongs_to(parcel: Parcel)]
#[belongs_to(tenant: Tenant)]
pub struct Lease {
    pub id: Id<Lease>,
    pub parcel_id: Id<Parcel>,
    pub tenant_id: Id<Tenant>,
    pub rent: i32,
    #[column(default)]
    pub locked: bool,
}

impl Callbacks for Lease {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|row, by| {
            log(format!("lease:{}:by_assoc={by}", row.id));
            if row.locked {
                return Err(Error::aborted::<Self>(Op::Delete));
            }
            Ok(())
        });
    }
}

#[model(callbacks)]
#[belongs_to(estate: Estate)]
pub struct Deed {
    pub id: Id<Deed>,
    pub estate_id: Id<Estate>,
    #[validate(presence)]
    pub title: String,
}

impl Callbacks for Deed {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|row, by| {
            log(format!("deed:{}:by_assoc={by}", row.id));
            Ok(())
        });
    }
}

#[model]
#[belongs_to(estate: Estate)]
pub struct Note {
    pub id: Id<Note>,
    pub estate_id: Option<Id<Estate>>,
    pub body: String,
}

#[model(callbacks)]
#[belongs_to(estate: Estate)]
pub struct Lien {
    pub id: Id<Lien>,
    pub estate_id: Id<Estate>,
    pub amount: i32,
}

impl Callbacks for Lien {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|row, by| {
            log(format!("lien:{}:by_assoc={by}", row.id));
            Ok(())
        });
    }
}
