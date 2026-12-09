//! Unit CB models (D460): association callbacks on a stored owner (`callbacks_test.rb`).
//!
//! `Project#developers_log` is instance state in Rails; here it is a process log the test clears
//! first (`take_log`), one entry per callback, as `"before_adding#{r.id || '<new>'}"`.
#![allow(missing_docs)]

use loco_orm::prelude::*;
use loco_orm::__private::SqlType;
use loco_orm::{Keyed, Member, Owner};

static LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn push(entry: String) {
    LOG.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(entry);
}

/// `project.developers_log`, cleared by the read.
pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

fn logged(tag: &str, member: Member<'_, CbDeveloper>) -> String {
    let id = member.stored().map_or_else(
        || "<new>".to_owned(),
        |row| crate::ser::bind(&row.key().to_bind()).to_string(),
    );
    format!("{tag}{id}")
}

fn before_add(_: Owner<'_, CbProject>, d: Member<'_, CbDeveloper>) -> Result<()> {
    push(logged("before_adding", d));
    Ok(())
}
fn after_add(_: Owner<'_, CbProject>, d: Member<'_, CbDeveloper>) -> Result<()> {
    push(logged("after_adding", d));
    Ok(())
}
fn before_remove(_: Owner<'_, CbProject>, d: Member<'_, CbDeveloper>) -> Result<()> {
    push(logged("before_removing", d));
    Ok(())
}
fn after_remove(_: Owner<'_, CbProject>, d: Member<'_, CbDeveloper>) -> Result<()> {
    push(logged("after_removing", d));
    Ok(())
}

/// `Project` (`project.rb`): `developers_with_callbacks`, the habtm with the four callbacks.
#[model(table = "projects")]
#[has_and_belongs_to_many(
    developers_with_callbacks: CbDeveloper,
    join_table = "developers_projects",
    foreign_key = "project_id",
    association_foreign_key = "developer_id",
    before_add = before_add,
    after_add = after_add,
    before_remove = before_remove,
    after_remove = after_remove
)]
pub struct CbProject {
    pub id: Id<CbProject>,
    pub name: Option<String>,
}
crate::ser_model!(CbProject);

#[model(table = "developers")]
pub struct CbDeveloper {
    pub id: Id<CbDeveloper>,
    pub name: Option<String>,
}
crate::ser_model!(CbDeveloper);
