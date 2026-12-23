//! Several attributes of a record at once (Rails `ActiveModel::Access`).

use crate::model::{Column, Model};
use crate::types::{Bind, Nullability, SqlType};

/// A column, or a tuple of columns, read from a record in the order given.
pub trait Attributes<M: Model> {
    /// The values: `T` for a column, `Option<T>` for a nullable one.
    type Values;
    #[doc(hidden)]
    fn __values(self, record: &M) -> Self::Values;
    #[doc(hidden)]
    fn __pairs(self, record: &M) -> Vec<(&'static str, Bind)>;
}

/// The attribute's value: `M::values` lists every column, so a missing one is a macro bug.
fn read<C: Column>(record: &C::Model) -> <C::Null as Nullability>::Wrap<C::Type> {
    let bind = crate::write::tracked::read_attribute(record, C::NAME);
    let value = bind.as_ref().and_then(<C::Type as SqlType>::from_bind);
    match <C::Null as Nullability>::wrap(value) {
        Some(value) => value,
        None => unreachable!("{} has a value for {}", C::Model::NAME, C::NAME),
    }
}

fn pair<C: Column>(record: &C::Model) -> (&'static str, Bind) {
    let bind = crate::write::tracked::read_attribute(record, C::NAME);
    let name = C::NAME.strip_prefix('~').unwrap_or(C::NAME);
    (name, bind.unwrap_or(Bind::Null(C::Type::LOGICAL)))
}

macro_rules! attributes {
    ($(($($c:ident),+)),+ $(,)?) => {$(
        impl<M: Model, $($c: Column<Model = M>),+> Attributes<M> for ($($c,)+) {
            type Values = ($(<$c::Null as Nullability>::Wrap<$c::Type>,)+);
            fn __values(self, record: &M) -> Self::Values {
                ($(read::<$c>(record),)+)
            }
            fn __pairs(self, record: &M) -> Vec<(&'static str, Bind)> {
                vec![$(pair::<$c>(record)),+]
            }
        }
    )+};
}
attributes!(
    (A),
    (A, B),
    (A, B, C),
    (A, B, C, D),
    (A, B, C, D, E),
    (A, B, C, D, E, F),
    (A, B, C, D, E, F, G),
    (A, B, C, D, E, F, G, H),
);

/// Rails `ActiveModel::Access` for every model.
pub trait Access: Model {
    /// The columns' values, in the order asked for (Rails `record.values_at(:z, :x)`).
    fn values_at<A: Attributes<Self>>(&self, columns: A) -> A::Values {
        columns.__values(self)
    }

    /// The columns' names and values, in the order asked for (Rails `record.slice(:z, :x)`).
    fn slice<A: Attributes<Self>>(&self, columns: A) -> Vec<(&'static str, Bind)> {
        columns.__pairs(self)
    }
}

impl<M: Model> Access for M {}
