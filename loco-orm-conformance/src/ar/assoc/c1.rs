//! Unit C1: the collection-proxy fixture models (D115). `CFirm` is Rails' `Firm` with the
//! `has_many` flavours the collection tests use; `CClient` is a whole `Client` row, so a
//! record can be compared with Rails' (`AsRails`). STI is the base table (R05): a created
//! client sets `type` itself.
//! - `has_many :clients` is over `firm_id`, `clients_of_firm` over `client_of`.
//! - `dependent: :destroy` is `dependent = delete`.
#![allow(missing_docs)]

use loco_orm::prelude::*;

#[model(table_name = "companies")]
#[has_many(clients: CClient, foreign_key = firm_id, scope = |q| q.filter(CClient::type_.eq("Client")).order(CClient::id))]
#[has_many(clients_of_firm: CClient, foreign_key = client_of, scope = |q| q.filter(CClient::type_.eq("Client")).order(CClient::id))]
#[has_many(dependent_clients_of_firm: CClient, foreign_key = client_of, dependent = delete, scope = |q| q.filter(CClient::type_.eq("Client")).order(CClient::id))]
#[has_many(nullifying_clients_of_firm: CClient, foreign_key = client_of, dependent = nullify, scope = |q| q.filter(CClient::type_.eq("Client")).order(CClient::id))]
pub struct CFirm {
    pub id: Id<CFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(CFirm);

#[model(table_name = "companies")]
#[belongs_to(firm: CFirm, foreign_key = client_of)]
pub struct CClient {
    pub id: Id<CClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<CFirm>>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<CFirm>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i64>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(CClient);

// ---- developers, projects (a join-model has_many through) -------------------------------------

/// `Developer`: `has_many :projects` over the keyless `developers_projects` join.
#[model(table_name = "developers")]
#[has_many(developers_projects: CDevelopersProject, foreign_key = developer_id)]
#[has_many(projects: CProject, through = developers_projects, source = project)]
pub struct CDeveloper {
    pub id: Id<CDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(CDeveloper);

#[model(table_name = "projects")]
#[has_many(developers_projects: CDevelopersProject, foreign_key = project_id)]
pub struct CProject {
    pub id: Id<CProject>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(CProject);

#[model(table_name = "developers_projects", primary_key = none)]
#[belongs_to(developer: CDeveloper)]
#[belongs_to(project: CProject)]
pub struct CDevelopersProject {
    pub developer_id: Id<CDeveloper>,
    pub project_id: Id<CProject>,
    pub joined_on: Option<Date>,
    #[column(default)]
    pub access_level: Option<i32>,
}
crate::ser_model!(CDevelopersProject);
