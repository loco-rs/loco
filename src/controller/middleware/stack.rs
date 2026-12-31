//! The app's middleware, as one ordered list: Rails' `config.middleware`.
//!
//! The built-in middleware is configured in `config/<env>.yaml`; the stack
//! decides its order and holds the app's own layers. An app changes it in
//! `Hooks::middleware`, by type:
//!
//! ```rust,ignore (needs an app)
//! fn middleware(stack: &mut MiddlewareStack) {
//!     stack.insert_after::<RequestId>(Tenant::layer());
//!     stack.remove::<PoweredBy>();
//! }
//! ```
//!
//! The list reads **outermost first**, as `bin/rails middleware` prints it:
//! the first entry is the first to see a request and the last to see its
//! response. [`MiddlewareStack::push`] adds at the inner end, next to the
//! routes, like Rails' `use`.
//!
//! An anchor that is not in the stack (`insert_after::<Missing>`) is not a
//! panic: it is recorded, and [`MiddlewareStack::check`] reports every one
//! together before the app serves.

use std::any::{type_name, TypeId};

use super::MiddlewareLayer;
use crate::{Error, Result};

/// One layer in the stack, with the type it was added as.
struct Entry {
    type_id: TypeId,
    type_name: &'static str,
    layer: Box<dyn MiddlewareLayer>,
}

impl Entry {
    fn of<L: MiddlewareLayer + 'static>(layer: L) -> Self {
        Self {
            type_id: TypeId::of::<L>(),
            type_name: type_name::<L>(),
            layer: Box::new(layer),
        }
    }
}

/// The ordered middleware of an app, outermost first: Rails'
/// `config.middleware`. An app changes it in `Hooks::middleware`.
#[derive(Default)]
pub struct MiddlewareStack {
    entries: Vec<Entry>,
    /// The anchors named by `insert_*`, `swap` or `remove` that were not in
    /// the stack, for [`MiddlewareStack::check`].
    missing: Vec<(&'static str, &'static str)>,
}

impl MiddlewareStack {
    /// An empty stack.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `layer` at the inner end, next to the routes (Rails' `use`).
    pub fn push<L: MiddlewareLayer + 'static>(&mut self, layer: L) -> &mut Self {
        self.entries.push(Entry::of(layer));
        self
    }

    /// Adds `layer` at the outer end, before everything else (Rails'
    /// `unshift`).
    pub fn unshift<L: MiddlewareLayer + 'static>(&mut self, layer: L) -> &mut Self {
        self.entries.insert(0, Entry::of(layer));
        self
    }

    /// Adds `layer` just outside the `M` layer, so it sees requests before
    /// `M` (Rails' `insert_before`).
    pub fn insert_before<M: 'static>(
        &mut self,
        layer: impl MiddlewareLayer + 'static,
    ) -> &mut Self {
        match self.position::<M>() {
            Some(at) => self.entries.insert(at, Entry::of(layer)),
            None => self.missing.push(("insert_before", type_name::<M>())),
        }
        self
    }

    /// Adds `layer` just inside the `M` layer, so it sees requests after
    /// `M` (Rails' `insert_after`).
    pub fn insert_after<M: 'static>(&mut self, layer: impl MiddlewareLayer + 'static) -> &mut Self {
        match self.position::<M>() {
            Some(at) => self.entries.insert(at + 1, Entry::of(layer)),
            None => self.missing.push(("insert_after", type_name::<M>())),
        }
        self
    }

    /// Replaces the `M` layer with `layer`, in the same place (Rails'
    /// `swap`).
    pub fn swap<M: 'static>(&mut self, layer: impl MiddlewareLayer + 'static) -> &mut Self {
        match self.position::<M>() {
            Some(at) => self.entries[at] = Entry::of(layer),
            None => self.missing.push(("swap", type_name::<M>())),
        }
        self
    }

    /// Removes the `M` layer (Rails' `delete`).
    pub fn remove<M: 'static>(&mut self) -> &mut Self {
        match self.position::<M>() {
            Some(at) => {
                self.entries.remove(at);
            }
            None => self.missing.push(("remove", type_name::<M>())),
        }
        self
    }

    /// Whether a layer of type `M` is in the stack.
    #[must_use]
    pub fn contains<M: 'static>(&self) -> bool {
        self.position::<M>().is_some()
    }

    /// The names of the layers, outermost first, as `cargo loco middleware`
    /// prints them.
    #[must_use]
    pub fn names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|e| e.layer.name()).collect()
    }

    /// The Rust type each layer was added as, outermost first.
    #[must_use]
    pub fn type_names(&self) -> Vec<&'static str> {
        self.entries.iter().map(|e| e.type_name).collect()
    }

    /// The number of layers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the stack has no layers.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every anchor an `insert_*`, `swap` or `remove` named that was not in
    /// the stack, in one error.
    ///
    /// # Errors
    ///
    /// When any anchor was missing.
    pub fn check(&self) -> Result<()> {
        if self.missing.is_empty() {
            return Ok(());
        }
        let lines = self
            .missing
            .iter()
            .map(|(op, ty)| format!("  {op}::<{ty}>: no such middleware in the stack"))
            .collect::<Vec<_>>()
            .join("\n");
        Err(Error::Message(format!("middleware stack:\n{lines}")))
    }

    /// The layers in the order they are applied to the router: innermost
    /// first, the reverse of the listing.
    #[must_use]
    pub fn into_layers(self) -> Vec<Box<dyn MiddlewareLayer>> {
        self.entries.into_iter().rev().map(|e| e.layer).collect()
    }

    fn position<M: 'static>(&self) -> Option<usize> {
        let id = TypeId::of::<M>();
        self.entries.iter().position(|e| e.type_id == id)
    }
}

impl std::fmt::Debug for MiddlewareStack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.names()).finish()
    }
}

#[cfg(test)]
mod tests {
    use axum::Router as AXRouter;

    use super::*;
    use crate::app::AppContext;

    macro_rules! layer {
        ($ty:ident, $name:literal) => {
            struct $ty;
            impl MiddlewareLayer for $ty {
                fn name(&self) -> &'static str {
                    $name
                }
                fn config(&self) -> serde_json::Result<serde_json::Value> {
                    Ok(serde_json::Value::Null)
                }
                fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
                    Ok(app)
                }
            }
        };
    }
    layer!(A, "a");
    layer!(B, "b");
    layer!(C, "c");
    layer!(D, "d");

    #[test]
    fn edits_by_type_keep_the_order() {
        let mut stack = MiddlewareStack::new();
        stack.push(A).push(C);
        stack.insert_after::<A>(B);
        stack.unshift(D);
        assert_eq!(stack.names(), ["d", "a", "b", "c"]);
        stack.remove::<D>().swap::<C>(D);
        assert_eq!(stack.names(), ["a", "b", "d"]);
        stack.check().unwrap();
        let applied: Vec<_> = stack.into_layers().iter().map(|l| l.name()).collect();
        assert_eq!(applied, ["d", "b", "a"]);
    }

    #[test]
    fn a_missing_anchor_is_reported_by_check() {
        let mut stack = MiddlewareStack::new();
        stack.push(A);
        stack.insert_before::<B>(C).remove::<D>();
        assert_eq!(stack.names(), ["a"]);
        let err = stack.check().unwrap_err().to_string();
        assert!(err.contains("insert_before"), "{err}");
        assert!(err.contains("remove"), "{err}");
    }
}
