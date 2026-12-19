//! Enumprefix (D2801): enum prefix/suffix (true and named), shared labels, a label that differs from its stored text,
//! array form, `default:`, `validate:` and `scopes: false, instance_methods: false`, as typed columns.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateGadgets;

impl Change for CreateGadgets {
    fn change(&self, s: &mut Schema) {
        s.create_table("gadgets", |t| {
            t.id();
            t.string("name").limit(30);
            t.integer("level").null();
            t.integer("lane").null();
            t.integer("tier").null();
            t.integer("stage").null();
            t.integer("grade").null();
            t.string("tag").limit(4).null();
            t.integer("sw");
            t.integer("opt").null();
            t.integer("vis").null();
            t.integer("strictv");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000070, "create_gadgets", CreateGadgets),
    )
    .up()
    .await
    .expect("migrate");
}

/// `enum :level, { low: 0, high: 1 }, prefix: true`
#[db_enum(int)]
pub enum Level {
    Low = 0,
    High = 1,
}
/// `enum :lane, { low: 0, high: 1 }, prefix: true`: the same labels as `level`, told apart by the prefix.
#[db_enum(int)]
pub enum Lane {
    Low = 0,
    High = 1,
}
/// `enum :tier, { free: 0, paid: 1 }, suffix: true`
#[db_enum(int)]
pub enum Tier {
    Free = 0,
    Paid = 1,
}
/// `enum :stage, { early: 0, late: 1 }, prefix: :phase`
#[db_enum(int)]
pub enum Stage {
    Early = 0,
    Late = 1,
}
/// `enum :grade, { gold: 0, silver: 1 }, suffix: :medal`
#[db_enum(int)]
pub enum Grade {
    Gold = 0,
    Silver = 1,
}
/// `enum :tag, { red: "r", blue: "b" }, suffix: true`: the label is not the stored text.
#[db_enum]
pub enum Tag {
    #[stored("r")]
    #[label("red")]
    Red,
    #[stored("b")]
    #[label("blue")]
    Blue,
}
/// `enum :sw, [:off, :on], default: :off`
#[db_enum(int)]
pub enum Sw {
    Off = 0,
    On = 1,
}
/// `enum :opt, { a: 0, b: 1 }, validate: { allow_nil: true }`
#[db_enum(int)]
pub enum Opt {
    A = 0,
    B = 1,
}
/// `enum :vis, { pub: 0, priv: 1 }, scopes: false, instance_methods: false`
#[db_enum(int)]
pub enum Vis {
    Pub = 0,
    Priv = 1,
}
/// `enum :strictv, { x: 0, y: 1, z: 2 }, validate: true, default: :x`
#[db_enum(int)]
pub enum Strictv {
    X = 0,
    Y = 1,
    Z = 2,
}

fn off() -> Sw {
    Sw::Off
}
fn x() -> Strictv {
    Strictv::X
}

#[model]
pub struct Gadget {
    pub id: Id<Gadget>,
    pub name: String,
    pub level: Option<Level>,
    pub lane: Option<Lane>,
    pub tier: Option<Tier>,
    pub stage: Option<Stage>,
    pub grade: Option<Grade>,
    pub tag: Option<Tag>,
    #[column(default, initial = off)]
    pub sw: Sw,
    pub opt: Option<Opt>,
    pub vis: Option<Vis>,
    #[column(default, initial = x)]
    pub strictv: Strictv,
}
