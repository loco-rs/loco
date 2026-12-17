//! How a loaded record serializes: the record's own fields, then one field per loaded
//! relation under its name. Generic over the model, so a `#[model]` only adds the impls for
//! its own relation heads.

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use crate::load::{Load, LoadSet, LooseMark, Relation, Seeded, StrictMark};
use crate::model::Model;

/// One loaded thing as a field of the serialized record (a relation by its name); a value an
/// `inverse_of` seeded is not written.
#[doc(hidden)]
pub trait SerHead<M: Model>: Load<M> {
    #[doc(hidden)]
    fn __ser<S: SerializeMap>(value: &<Self as Load<M>>::Value, map: &mut S) -> Result<(), S::Error>;
}

impl<M: Model, I: Relation<Source = M>> SerHead<M> for Seeded<I> {
    fn __ser<S: SerializeMap>(_: &<Self as Load<M>>::Value, _: &mut S) -> Result<(), S::Error> {
        Ok(())
    }
}

impl<M: Model> SerHead<M> for StrictMark {
    fn __ser<S: SerializeMap>(_: &<Self as Load<M>>::Value, _: &mut S) -> Result<(), S::Error> {
        Ok(())
    }
}

impl<M: Model> SerHead<M> for LooseMark {
    fn __ser<S: SerializeMap>(_: &<Self as Load<M>>::Value, _: &mut S) -> Result<(), S::Error> {
        Ok(())
    }
}

/// Every loaded thing of a load list, as fields.
#[doc(hidden)]
pub trait SerSet<M: Model>: LoadSet<M> {
    #[doc(hidden)]
    fn __ser<S: SerializeMap>(
        values: &<Self as LoadSet<M>>::Values,
        map: &mut S,
    ) -> Result<(), S::Error>;
}

impl<M: Model> SerSet<M> for () {
    fn __ser<S: SerializeMap>(_: &(), _: &mut S) -> Result<(), S::Error> {
        Ok(())
    }
}

impl<M: Model, H: SerHead<M>, T: SerSet<M>> SerSet<M> for (H, T) {
    fn __ser<S: SerializeMap>(
        values: &<Self as LoadSet<M>>::Values,
        map: &mut S,
    ) -> Result<(), S::Error> {
        <H as SerHead<M>>::__ser(&values.0, map)?;
        <T as SerSet<M>>::__ser(&values.1, map)
    }
}

struct Relations<'a, M: Model, L: SerSet<M>>(&'a <L as LoadSet<M>>::Values);

impl<M: Model, L: SerSet<M>> Serialize for Relations<'_, M, L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        <L as SerSet<M>>::__ser(self.0, &mut map)?;
        map.end()
    }
}

#[derive(Serialize)]
struct Flat<'a, M, R> {
    #[serde(flatten)]
    model: &'a M,
    #[serde(flatten)]
    relations: R,
}

/// A load list whose record serializes with it: the record's fields, then one field per loaded
/// relation by its name. Holds only when the record itself is `Serialize`.
#[doc(hidden)]
pub trait SerLoaded<M: Model>: LoadSet<M> {
    #[doc(hidden)]
    fn __serialize<S: Serializer>(
        model: &M,
        values: &<Self as LoadSet<M>>::Values,
        serializer: S,
    ) -> Result<S::Ok, S::Error>;
}

impl<M: Model + Serialize, L: SerSet<M>> SerLoaded<M> for L {
    fn __serialize<S: Serializer>(
        model: &M,
        values: &<Self as LoadSet<M>>::Values,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        Flat { model, relations: Relations::<M, L>(values) }.serialize(serializer)
    }
}
