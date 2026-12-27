//! Franchise (D1836): migrations and models. Composite primary keys, composite foreign keys, query_constraints.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateFranchise;

impl Change for CreateFranchise {
    fn change(&self, s: &mut Schema) {
        s.create_table("franchises", |t| {
            t.id();
            t.string("name").limit(30);
        });
        s.create_table("stores", |t| {
            t.integer("franchise_id");
            t.integer("number");
            t.string("name").limit(30);
            t.string("city").limit(30);
            t.integer("employees_count").default(0);
            t.timestamps();
            t.primary_key(&["franchise_id", "number"][..]);
        });
        s.create_table("employees", |t| {
            t.id();
            t.integer("franchise_id");
            t.integer("store_number");
            t.string("name").limit(30);
            t.string("role").limit(12);
            t.integer("salary");
            t.index(&["franchise_id", "store_number"][..]);
        });
        s.create_table("sales", |t| {
            t.integer("franchise_id");
            t.integer("id");
            t.integer("store_number");
            t.integer("amount");
            t.string("day").limit(10);
            t.primary_key(&["franchise_id", "id"][..]);
            t.index(&["franchise_id", "store_number"][..]);
        });
        s.create_table("sale_items", |t| {
            t.id();
            t.integer("franchise_id");
            t.integer("sale_id");
            t.string("sku").limit(12);
            t.integer("qty");
            t.index(&["franchise_id", "sale_id"][..]);
        });
        s.create_table("shifts", |t| {
            t.id();
            t.integer("franchise_id");
            t.string("label").limit(20);
            t.integer("hours");
            t.index(&["franchise_id"][..]);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000001, "create_franchise", CreateFranchise),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(stores: Store, foreign_key = franchise_id, dependent = delete)]
pub struct Franchise {
    pub id: Id<Franchise>,
    pub name: String,
}

#[model(primary_key = (franchise_id, number))]
#[has_many(employees: Employee, foreign_key = (franchise_id, store_number), dependent = delete)]
#[has_many(sales: Sale, foreign_key = (franchise_id, store_number), dependent = delete)]
#[has_many(sale_items: SaleItem, through = sales, source = items)]
pub struct Store {
    pub franchise_id: i32,
    pub number: i32,
    pub name: String,
    pub city: String,
    #[column(default)]
    pub employees_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(store: Store, foreign_key = (franchise_id, store_number), touch)]
pub struct Employee {
    pub id: Id<Employee>,
    pub franchise_id: i32,
    pub store_number: i32,
    pub name: String,
    pub role: String,
    pub salary: i32,
}

#[model(primary_key = (franchise_id, id))]
#[belongs_to(store: Store, foreign_key = (franchise_id, store_number))]
#[has_many(items: SaleItem, foreign_key = (franchise_id, sale_id), dependent = delete)]
pub struct Sale {
    pub franchise_id: i32,
    pub id: i32,
    pub store_number: i32,
    pub amount: i32,
    pub day: String,
}

#[model]
#[belongs_to(sale: Sale, foreign_key = (franchise_id, sale_id))]
pub struct SaleItem {
    pub id: Id<SaleItem>,
    pub franchise_id: i32,
    pub sale_id: i32,
    pub sku: String,
    pub qty: i32,
}

#[model(query_constraints = (franchise_id, id))]
pub struct Shift {
    pub id: Id<Shift>,
    pub franchise_id: i32,
    pub label: String,
    pub hours: i32,
}
