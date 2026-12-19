//! Unit W2: the singular association-writer fixture models (D122). Each struct is its own
//! model over a fixture table with the relations a port writes through.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Account` for `belongs_to :firm` (`account.rb`), the key typed as the firm's.
#[model(table_name = "accounts")]
#[belongs_to(firm: crate::ar::assoc::w1::WFirm)]
pub struct BAccount {
    pub id: Id<BAccount>,
    pub firm_id: Option<Id<crate::ar::assoc::w1::WFirm>>,
    pub credit_limit: Option<i32>,
}
crate::ser_model!(BAccount);

/// `Member` (`member.rb`): `has_one :member_detail`, `has_one :organization, through:
/// :member_detail`.
#[model(table_name = "members")]
#[has_one(member_detail: DetailRow, foreign_key = member_id)]
#[has_one(organization: OrgRow, through = member_detail)]
pub struct MemberRow {
    pub id: Id<MemberRow>,
    pub name: Option<String>,
}
crate::ser_model!(MemberRow);

/// `MemberDetail`: `belongs_to :member`, `belongs_to :organization`.
#[model(table_name = "member_details")]
#[belongs_to(member: MemberRow)]
#[belongs_to(organization: OrgRow)]
pub struct DetailRow {
    pub id: Id<DetailRow>,
    pub member_id: Option<Id<MemberRow>>,
    pub organization_id: Option<Id<OrgRow>>,
    pub extra_data: Option<String>,
}
crate::ser_model!(DetailRow);

/// `Organization`: `has_many :member_details`, `has_many :members, through: :member_details`.
#[model(table_name = "organizations")]
#[has_many(member_details: DetailRow, foreign_key = organization_id)]
#[has_many(members: MemberRow, through = member_details, source = member)]
pub struct OrgRow {
    pub id: Id<OrgRow>,
    pub name: Option<String>,
}
crate::ser_model!(OrgRow);

/// `Car` for `has_one :bulb` (`car.rb`).
#[model(table_name = "cars")]
#[has_one(bulb: Bulb, foreign_key = car_id)]
#[has_many(bulbs: Bulb, foreign_key = car_id)]
pub struct WCar {
    pub id: Id<WCar>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(WCar);

/// `Bulb` (`bulb.rb`): `def color=(color); self[:color] = color.upcase + "!"; end`. The writer
/// override is a `before_create` hook over the value being stored. The table's key column is `ID`.
#[model(table_name = "bulbs", callbacks)]
#[belongs_to(car: WCar)]
pub struct Bulb {
    #[column(name = "ID")]
    pub id: Id<Bulb>,
    pub car_id: Option<Id<WCar>>,
    pub name: Option<String>,
    pub color: Option<String>,
}
crate::ser_model!(Bulb);

impl Callbacks for Bulb {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        if let Some(color) = new.get(Self::color) {
            new.set(Self::color, format!("{}!", color.to_uppercase()));
        }
        Ok(())
    }
}

use std::sync::Mutex;

/// `Account.destroyed_account_ids`: `(firm id, account id)` for each account `before_destroy`
/// saw. Tests hold the per-test lock, so one test reads what it wrote.
pub static DESTROYED_ACCOUNT_IDS: Mutex<Vec<(i64, i64)>> = Mutex::new(Vec::new());

/// `Firm` with `has_one :account, dependent: :destroy` and `has_one :deletable_account,
/// dependent: :delete` (`company.rb`).
#[model(table_name = "companies")]
#[has_one(account: HAccount, foreign_key = firm_id, dependent = delete)]
#[has_one(deletable_account: HAccount, foreign_key = firm_id, dependent = delete_all)]
pub struct HFirm {
    pub id: Id<HFirm>,
    pub name: Option<String>,
}
crate::ser_model!(HFirm);

/// `Account` with `before_destroy { destroyed_account_ids[firm.id] << id }`.
#[model(table_name = "accounts", callbacks)]
pub struct HAccount {
    pub id: Id<HAccount>,
    pub firm_id: Option<i64>,
    pub credit_limit: Option<i32>,
}
crate::ser_model!(HAccount);

impl Callbacks for HAccount {
    fn before_destroy(&self) -> Result<()> {
        if let Some(firm) = self.firm_id {
            DESTROYED_ACCOUNT_IDS
                .lock()
                .unwrap()
                .push((firm, *self.id.get()));
        }
        Ok(())
    }
}
