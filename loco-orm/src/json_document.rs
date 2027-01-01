//! Documents that read back: what a value stored as JSON has to look like.

use serde::{de::DeserializeOwned, ser, Serialize};
use serde_json::Value;

/// The deepest document that can be read: `serde_json` stops at 128 levels.
const LEVELS: usize = 127;

/// `value` as a JSON document, or why it would not read back as a `T`.
pub fn of<T: Serialize + DeserializeOwned + 'static>(value: &T) -> Result<Value, String> {
    let document =
        serde_json::to_value(value).map_err(|e| format!("JSON value cannot be serialized: {e}"))?;
    if (value as &dyn std::any::Any).is::<Value>() {
        return Ok(document);
    }
    // JSON has no NaN and no infinity: they are written as `null`.
    if has_null(&document) && value.serialize(Finite).is_err() {
        return Err("JSON has no NaN and no infinity".to_owned());
    }
    match T::deserialize(&document) {
        Ok(_) => Ok(document),
        Err(e) => Err(format!("the JSON document would not read back: {e}")),
    }
}

/// [`of`] as text, for a column that is not JSON: no driver looks inside it.
pub fn text_of<T: Serialize + DeserializeOwned + 'static>(value: &T) -> Result<String, String> {
    let document = of(value)?;
    match too_deep(&document) {
        None => Ok(crate::types::json_text(&document)),
        Some(message) => Err(message),
    }
}

/// Why `value` is nested too deep to be read back, if it is.
pub fn too_deep(value: &Value) -> Option<String> {
    deeper_than(value, LEVELS)
        .then(|| format!("the JSON document is nested more than {LEVELS} levels deep"))
}

/// Whether `value` holds more than `levels` arrays and objects inside one another.
fn deeper_than(value: &Value, levels: usize) -> bool {
    match value {
        Value::Array(items) => levels == 0 || items.iter().any(|v| deeper_than(v, levels - 1)),
        Value::Object(map) => levels == 0 || map.values().any(|v| deeper_than(v, levels - 1)),
        _ => false,
    }
}

fn has_null(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(items) => items.iter().any(has_null),
        Value::Object(map) => map.values().any(has_null),
        _ => false,
    }
}

/// A serializer that writes nothing and fails on a NaN or an infinity.
#[derive(Clone, Copy)]
struct Finite;

type Checked = Result<(), std::fmt::Error>;

macro_rules! nothing {
    ($($name:ident: $t:ty),+ $(,)?) => {$(
        fn $name(self, _: $t) -> Checked {
            Ok(())
        }
    )+};
}

impl ser::Serializer for Finite {
    type Ok = ();
    type Error = std::fmt::Error;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    nothing! {
        serialize_bool: bool, serialize_i8: i8, serialize_i16: i16, serialize_i32: i32,
        serialize_i64: i64, serialize_i128: i128, serialize_u8: u8, serialize_u16: u16,
        serialize_u32: u32, serialize_u64: u64, serialize_u128: u128, serialize_char: char,
        serialize_str: &str, serialize_bytes: &[u8], serialize_unit_struct: &'static str,
    }
    fn serialize_f32(self, v: f32) -> Checked {
        self.serialize_f64(f64::from(v))
    }
    fn serialize_f64(self, v: f64) -> Checked {
        v.is_finite().then_some(()).ok_or(std::fmt::Error)
    }
    fn serialize_none(self) -> Checked {
        Ok(())
    }
    fn serialize_unit(self) -> Checked {
        Ok(())
    }
    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> Checked {
        v.serialize(self)
    }
    fn serialize_unit_variant(self, _: &'static str, _: u32, _: &'static str) -> Checked {
        Ok(())
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, v: &T) -> Checked {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        v: &T,
    ) -> Checked {
        v.serialize(self)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self, std::fmt::Error> {
        Ok(self)
    }
    fn serialize_tuple(self, _: usize) -> Result<Self, std::fmt::Error> {
        Ok(self)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, std::fmt::Error> {
        Ok(self)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self, std::fmt::Error> {
        Ok(self)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self, std::fmt::Error> {
        Ok(self)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, std::fmt::Error> {
        Ok(self)
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self, std::fmt::Error> {
        Ok(self)
    }
}

macro_rules! items {
    ($($trait:ident $method:ident;)+) => {$(
        impl ser::$trait for Finite {
            type Ok = ();
            type Error = std::fmt::Error;
            fn $method<T: Serialize + ?Sized>(&mut self, v: &T) -> Checked {
                v.serialize(*self)
            }
            fn end(self) -> Checked {
                Ok(())
            }
        }
    )+};
}
items! {
    SerializeSeq serialize_element;
    SerializeTuple serialize_element;
    SerializeTupleStruct serialize_field;
    SerializeTupleVariant serialize_field;
}

macro_rules! fields {
    ($($trait:ident)+) => {$(
        impl ser::$trait for Finite {
            type Ok = ();
            type Error = std::fmt::Error;
            fn serialize_field<T: Serialize + ?Sized>(&mut self, _: &'static str, v: &T) -> Checked {
                v.serialize(*self)
            }
            fn end(self) -> Checked {
                Ok(())
            }
        }
    )+};
}
fields!(SerializeStruct SerializeStructVariant);

impl ser::SerializeMap for Finite {
    type Ok = ();
    type Error = std::fmt::Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, _: &T) -> Checked {
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> Checked {
        v.serialize(*self)
    }
    fn end(self) -> Checked {
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    #[test]
    fn depth_counts_arrays_and_objects() {
        let nested = |n: usize| (0..n).fold(Value::Null, |v, _| serde_json::json!([v]));
        assert_eq!(too_deep(&nested(127)), None);
        assert!(too_deep(&nested(128)).is_some());
        assert!(serde_json::from_str::<Value>(&nested(127).to_string()).is_ok());
        assert!(serde_json::from_str::<Value>(&nested(128).to_string()).is_err());
    }

    #[test]
    fn a_document_reads_back_or_is_refused() {
        assert_eq!(
            of(&vec![Some(1.5), None]).unwrap().to_string(),
            "[1.5,null]"
        );
        assert!(of(&vec![Some(f64::NAN), None]).is_err());
        assert!(of(&vec![1.0, f64::INFINITY]).is_err());
        assert!(of(&u128::MAX).is_err());
        assert!(of(&(1, "a".to_owned(), Some('c'))).is_ok());
    }
}
