//! What the values in `#[validate(..)]` may be besides literals: functions of the record.

use super::Probe;
use crate::model::{Draft, Model};

/// Call `f` with the record under validation; it gives a closure its argument type.
#[doc(hidden)]
pub fn with_draft<M: Model, R>(draft: &Draft<'_, M>, f: impl FnOnce(&Draft<'_, M>) -> R) -> R {
    f(draft)
}

/// What a `message = |record, data| ..` function is told about the failure (Rails passes
/// `model:`, `attribute:` and `value:`).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct MessageData {
    /// The attribute, humanized: `"Title"`.
    pub attribute: String,
    /// The value refused; `None` when the write gives none that is known.
    pub value: Option<serde_json::Value>,
}

/// Call a message function that takes the record and the failure.
#[doc(hidden)]
pub fn with_message_data<M: Model, R>(
    draft: &Draft<'_, M>,
    column: &'static str,
    f: impl FnOnce(&Draft<'_, M>, &MessageData) -> R,
) -> R {
    let data = MessageData {
        attribute: crate::error::humanize(column),
        value: crate::write::unique_value(&draft.__core, column),
    };
    f(draft, &data)
}

/// A path given as a rule's bound: a function of the record, a function of nothing, or a
/// constant, tried in that order by autoref.
#[doc(hidden)]
#[derive(Debug)]
pub struct Bound<T>(pub T);
#[doc(hidden)]
pub trait BoundDraft<M: Model> {
    type Out;
    fn resolve(&self, draft: &Draft<'_, M>) -> Self::Out;
}
impl<M: Model, R, F: Fn(&Draft<'_, M>) -> R> BoundDraft<M> for &&Bound<F> {
    type Out = R;
    fn resolve(&self, draft: &Draft<'_, M>) -> R {
        (self.0)(draft)
    }
}
#[doc(hidden)]
pub trait BoundCall<M: Model> {
    type Out;
    fn resolve(&self, draft: &Draft<'_, M>) -> Self::Out;
}
impl<M: Model, R, F: Fn() -> R> BoundCall<M> for &Bound<F> {
    type Out = R;
    fn resolve(&self, _draft: &Draft<'_, M>) -> R {
        (self.0)()
    }
}
#[doc(hidden)]
pub trait BoundValue<M: Model> {
    type Out;
    fn resolve(&self, draft: &Draft<'_, M>) -> Self::Out;
}
impl<M: Model, T: Clone> BoundValue<M> for Bound<T> {
    type Out = T;
    fn resolve(&self, _draft: &Draft<'_, M>) -> T {
        self.0.clone()
    }
}

/// Whether the value is NULL or blank, for a type that says what blank is.
#[doc(hidden)]
pub trait BlankKnown {
    fn blank(&self) -> bool;
}
impl<T: super::Blank> BlankKnown for Probe<'_, T> {
    fn blank(&self) -> bool {
        self.0.is_none_or(super::Blank::is_blank)
    }
}
/// The same for any other type: only NULL is blank.
#[doc(hidden)]
pub trait BlankNever {
    fn blank(&self) -> bool;
}
impl<T> BlankNever for &Probe<'_, T> {
    fn blank(&self) -> bool {
        self.0.is_none()
    }
}
