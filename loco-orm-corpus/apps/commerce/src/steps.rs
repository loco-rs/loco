use loco_orm::prelude::*;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[];
