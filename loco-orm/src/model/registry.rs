//! Rails `compute_type`: the model a type name stands for, resolved from the models the application
//! registered (Rust has no constant table to look a name up in).

use std::any::TypeId;
use std::collections::BTreeMap;

use crate::error::{Error, Result};
use crate::model::Model;

/// What a [`ModelRegistry`] knows about one registered model.
#[derive(Clone, Copy, Debug)]
pub struct ModelInfo {
    /// The model's `NAME` (Rails `name`).
    pub name: &'static str,
    /// The root of its family (Rails `base_class`).
    pub base_class: &'static str,
    /// Rails `abstract_class?`.
    pub abstract_class: bool,
    type_id: TypeId,
}

impl ModelInfo {
    /// The description of model `M`.
    #[must_use]
    pub fn of<M: Model>() -> Self {
        Self {
            name: M::NAME,
            base_class: M::base_class_name(),
            abstract_class: M::is_abstract_class(),
            type_id: TypeId::of::<M>(),
        }
    }

    /// Whether this is model `M`.
    #[must_use]
    pub fn is<M: Model>(&self) -> bool {
        self.type_id == TypeId::of::<M>()
    }
}

/// The models an application registered by name, for `compute_type`.
#[derive(Clone, Debug, Default)]
pub struct ModelRegistry {
    by_name: BTreeMap<&'static str, ModelInfo>,
}

impl ModelRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register model `M` under its name.
    #[must_use]
    pub fn register<M: Model>(mut self) -> Self {
        self.by_name.insert(M::NAME, ModelInfo::of::<M>());
        self
    }

    /// The model registered under exactly `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<ModelInfo> {
        self.by_name.get(name).copied()
    }

    /// The names Rails tries for `type_name` from model `M`: each enclosing namespace of `M`, innermost
    /// first, then the bare name; `::Name` is looked up as written.
    #[must_use]
    pub fn candidates<M: Model>(type_name: &str) -> Vec<String> {
        if let Some(absolute) = type_name.strip_prefix("::") {
            return vec![absolute.to_owned()];
        }
        let mut out = Vec::new();
        let mut scope = M::NAME;
        loop {
            out.push(format!("{scope}::{type_name}"));
            match scope.rfind("::") {
                Some(at) => scope = &scope[..at],
                None => break,
            }
        }
        out.push(type_name.to_owned());
        out
    }

    /// Rails `compute_type`: the model `type_name` names, as seen from model `M`.
    ///
    /// # Errors
    /// `Error::Configuration` ("uninitialized constant Company::Missing", Rails' `NameError`) when no
    /// candidate is registered.
    pub fn compute_type<M: Model>(&self, type_name: &str) -> Result<ModelInfo> {
        let candidates = Self::candidates::<M>(type_name);
        for name in &candidates {
            if let Some(info) = self.get(name) {
                return Ok(info);
            }
        }
        Err(Error::Configuration(format!(
            "uninitialized constant {}",
            candidates[0]
        )))
    }
}
