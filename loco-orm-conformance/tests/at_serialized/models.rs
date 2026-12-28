//! Models of `serialized_attribute_test.rb` (D254): the `topics` table with `content` (and
//! `important`) as a typed JSON document, one model per `serialize` declaration.
//!
//! Rails re-declares `Topic.serialize(:content, type: ..)` on one class between tests; a Rust model
//! has one declaration, so each declaration is its own model over the same table. `serialize :x,
//! type: Hash` is `Option<Json<Hash>>`, `type: Array` is `Option<Json<Array>>`, no class is
//! `Option<Json<serde_json::Value>>`. `default:` is `#[column(generate = f)]` (the column is
//! filled on create when the caller leaves it unset).
#![allow(missing_docs, dead_code)]

use std::collections::BTreeMap;

use loco_orm::attributes::ValueType;
use loco_orm::prelude::*;
use loco_orm::types::AttributeInput;
use loco_orm::zone::Zoned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// A Ruby `Hash` of string keys (or symbols, rendered by [`sym_hash`]).
pub type Hash = BTreeMap<String, Value>;
/// A Ruby `Array`.
pub type Array = Vec<Value>;

/// `MyObject = Struct.new :attribute1, :attribute2`: a struct is not a Hash, so its document is
/// the array of its members.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyObject(pub String, pub String);

pub fn hash_of<const N: usize>(pairs: [(&str, Value); N]) -> Hash {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// `default: { key: "value" }` of `serialize` and of `attribute :content, default:`.
pub fn key_value() -> Json<Hash> {
    Json(hash_of([("key", json!("value"))]))
}

/// A `type: Hash` attribute starts as `{}`.
pub const fn empty_hash() -> Json<Hash> {
    Json(Hash::new())
}

/// A `type: Array` attribute starts as `[]`.
pub const fn empty_array() -> Json<Vec<String>> {
    Json(Vec::new())
}

macro_rules! topic {
    ($(#[$doc:meta])* $name:ident, $content:ty $(, generate = $gen:ident)?) => {
        topic!(@model $(#[$doc])* $name, $content, String, Vec<u8> $(, $gen)?);
    };
    ($(#[$doc:meta])* $name:ident, $content:ty, important = $imp:ty) => {
        topic!(@model $(#[$doc])* $name, $content, $imp, Vec<u8>);
    };
    ($(#[$doc:meta])* $name:ident, $content:ty, binary = $bin:ty) => {
        topic!(@model $(#[$doc])* $name, $content, String, $bin);
    };
    (@model $(#[$doc:meta])* $name:ident, $content:ty, $imp:ty, $bin:ty $(, $gen:ident)?) => {
        topic!(@full { table_name = "topics" }, { Option<String> }, NaiveDateTime,
            $(#[$doc])* $name, $content, $imp, $bin $(, $gen)?);
    };
    ($(#[$doc:meta])* $name:ident, $content:ty, zoned) => {
        topic!(@full { table_name = "topics" }, { Option<String> }, Zoned,
            $(#[$doc])* $name, $content, String, Vec<u8>);
    };
    (@full { $($args:tt)* }, { $($kind:tt)* }, $time:ty,
        $(#[$doc:meta])* $name:ident, $content:ty, $imp:ty, $bin:ty $(, $gen:ident)?) => {
        $(#[$doc])*
        #[model($($args)*)]
        pub struct $name {
            pub id: Id<$name>,
            pub title: Option<String>,
            pub author_name: Option<String>,
            pub author_email_address: Option<String>,
            pub written_on: Option<$time>,
            pub bonus_time: Option<Time>,
            pub last_read: Option<Date>,
            $(#[column(generate = $gen)])?
            pub content: Option<$content>,
            pub important: Option<$imp>,
            pub binary_content: Option<$bin>,
            #[column(default)]
            pub approved: Option<bool>,
            #[column(default)]
            pub replies_count: Option<i32>,
            #[column(default)]
            pub unique_replies_count: Option<i32>,
            pub parent_id: Option<i32>,
            pub parent_title: Option<String>,
            #[column(name = "type")]
            pub type_: $($kind)*,
            #[column(name = "group")]
            pub group_: Option<String>,
            #[timestamp(created)]
            pub created_at: Option<NaiveDateTime>,
            #[timestamp(updated)]
            pub updated_at: Option<NaiveDateTime>,
        }
    };
}

topic!(
    /// `Topic` with `serialize :content` (no class constraint).
    AnyTopic,
    Json<Value>
);
topic!(
    /// `Topic.serialize("content", type: MyObject)`.
    MyTopic,
    Json<MyObject>
);
topic!(
    /// `Topic.serialize(:content, type: Hash)`.
    HashTopic,
    Serialized<Hash>
);
topic!(
    /// `Topic.serialize :content, coder: JSON`: the stored JSON text `null` is `nil`, the default of `Value`
    /// (`serialized_attribute_test.rb:131`).
    NullableJsonTopic,
    Serialized<Value>
);
topic!(
    /// `Topic.serialize(:content, type: Hash)` on a subclass of an abstract class.
    AbstractSubTopic,
    Json<Hash>
);
topic!(
    /// `Topic.serialize :content, coder: JSON, type: Hash`: a new record holds `{}`.
    EmptyHashTopic,
    Json<Hash>,
    generate = empty_hash
);
topic!(
    /// `serialize(:content, type: Hash, default: { key: "value" })`.
    DefaultedTopic,
    Json<Hash>,
    generate = key_value
);
topic!(
    /// `attribute :content, default: { key: "value" }` and then `serialize :content, type: Hash`.
    CustomDefaultTopic,
    Json<Hash>,
    generate = key_value
);
topic!(
    /// `Topic.serialize(:content, type: Hash)` in a run where an earlier test had declared
    /// `serialize(:binary_content, type: Array)` on the shared `Topic` class.
    BinaryArrayHashTopic,
    Serialized<Hash>,
    binary = SerializedBlob<Array>
);
topic!(
    /// `Topic.serialize(:content, type: Array)`, and `binary_content` an Array document (an earlier
    /// test of the run declared it).
    ArrayTopic,
    Json<Array>,
    binary = SerializedBlob<Array>
);
topic!(
    /// `Topic.serialize("content", type: String)`.
    StringTopic,
    Json<String>
);
topic!(
    /// `serialize :content`, holding a `Time`.
    TimeTopic,
    Json<NaiveDateTime>
);

/// The classes stored in `topics.type`.
#[db_enum]
pub enum TopicKind {
    #[stored("SerializedAttributeTest::ImportantTopic")]
    ImportantTopic,
}

topic!(
    @full { table_name = "topics", sti(column = type_) }, { Option<TopicKind> }, NaiveDateTime,
    /// `Topic` with `serialize :content, type: Hash`, the base class of `ImportantTopic`.
    BaseTopic,
    Json<Hash>,
    String,
    Vec<u8>
);
topic!(
    @full { table_name = "topics", sti(column = type_, kinds = [TopicKind::ImportantTopic], within = [BaseTopic]) },
    { TopicKind }, NaiveDateTime,
    /// `ImportantTopic < Topic`: `serialize :important, type: Hash`. A struct has the fields it
    /// names, so the parent's `content` is named here again.
    ImportantTopic,
    Json<Hash>,
    Json<Hash>,
    Vec<u8>
);
topic!(
    /// `Topic.serialize(:content, type: MyObject)` with time-zone-aware attributes.
    ZonedObjectTopic,
    Json<MyObject>,
    zoned
);
topic!(
    /// `Topic.serialize(:content, type: Hash)` with time-zone-aware attributes.
    ZonedHashTopic,
    Serialized<Hash>,
    zoned
);
topic!(
    /// `Topic` with the text of `content` as the column holds it.
    TextTopic,
    String
);

topic!(
    /// `Topic.serialize(:content, type: Array)`, compared over the `text` column (`where(content: [..])`).
    TextArrayTopic,
    AsText<Json<Array>>,
    binary = SerializedBlob<Array>
);
topic!(
    /// `Topic.serialize(:content, type: Hash)`, compared over the `text` column.
    TextHashTopic,
    AsText<Serialized<Hash>>,
    binary = SerializedBlob<Array>
);
topic!(
    /// `Topic.serialize(:content, type: Hash)` on a subclass of an abstract class, compared over the `text` column.
    TextAbstractSubTopic,
    AsText<Json<Hash>>
);

loco_orm_conformance::ser_model!(
    AnyTopic,
    MyTopic,
    AbstractSubTopic,
    TextAbstractSubTopic,
    EmptyHashTopic,
    DefaultedTopic,
    CustomDefaultTopic,
    StringTopic,
    TimeTopic
);

/// A topic whose `binary_content` is an Array document: Ruby shows the document, the column
/// holds its bytes.
macro_rules! ser_array_blob {
    ($($t:ty),+) => {$(
        impl loco_orm_conformance::ser::Ser for $t {
            fn ser(&self) -> Value {
                let mut record = loco_orm_conformance::ser::record(self);
                record["attributes"]["binary_content"] =
                    loco_orm_conformance::ser::Ser::ser(&self.binary_content);
                record
            }
        }
    )+};
}
ser_array_blob!(ArrayTopic);

/// A topic whose `content` is a class-constrained `serialize`: the empty document is written as
/// NULL (so the record's binds show `null`) and reads back as the empty value, which is what Ruby
/// shows.
macro_rules! ser_serialized_content {
    ($($t:ty),+) => {$(
        impl loco_orm_conformance::ser::Ser for $t {
            fn ser(&self) -> Value {
                let mut record = loco_orm_conformance::ser::record(self);
                record["attributes"]["content"] = loco_orm_conformance::ser::Ser::ser(&self.content);
                record["attributes"]["binary_content"] =
                    loco_orm_conformance::ser::Ser::ser(&self.binary_content);
                record
            }
        }
    )+};
}
ser_serialized_content!(BinaryArrayHashTopic);

impl loco_orm_conformance::ser::Ser for HashTopic {
    fn ser(&self) -> Value {
        let mut record = loco_orm_conformance::ser::record(self);
        record["attributes"]["content"] = loco_orm_conformance::ser::Ser::ser(&self.content);
        record
    }
}

/// A topic whose `content` is a document in a `text` column: Ruby shows the document, the
/// column holds its JSON text.
macro_rules! ser_text_content {
    ($($t:ty),+) => {$(
        impl loco_orm_conformance::ser::Ser for $t {
            fn ser(&self) -> Value {
                let mut record = loco_orm_conformance::ser::record(self);
                record["attributes"]["content"] =
                    loco_orm_conformance::ser::Ser::ser(&self.content);
                record["attributes"]["binary_content"] =
                    loco_orm_conformance::ser::Ser::ser(&self.binary_content);
                record
            }
        }
    )+};
}
ser_text_content!(TextArrayTopic, TextHashTopic);

/// `Class.new(ActiveRecord::Base) { alias_attribute :object, :content; serialize :object, type: MyObject }`.
#[model(table_name = "topics", alias_attribute(object = "content"))]
pub struct AliasObjectTopic {
    pub id: Id<AliasObjectTopic>,
    pub content: Json<MyObject>,
}

/// `alias_attribute :object, :content; serialize :object, type: Hash`.
#[model(table_name = "topics", alias_attribute(object = "content"))]
pub struct AliasHashTopic {
    pub id: Id<AliasHashTopic>,
    pub content: Json<Hash>,
}

/// `TrafficLight`: `serialize :state, type: Array` and `serialize :long_state, type: Array`
/// (`long_state` is `text`, `NOT NULL`).
#[model(table_name = "traffic_lights")]
pub struct LightTopic {
    pub id: Id<LightTopic>,
    pub location: Option<String>,
    #[column(generate = empty_array)]
    pub state: Json<Vec<String>>,
    #[column(generate = empty_array)]
    pub long_state: Json<Vec<String>>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

// ---- Ruby's reading of what the models hold -----------------------------------------------------

/// `value.class` (`assert_instance_of Hash`, `assert_equal Hash, x.class`).
pub fn ruby_class(value: &Value) -> Value {
    let name = match value {
        Value::Null => "NilClass",
        Value::Bool(true) => "TrueClass",
        Value::Bool(false) => "FalseClass",
        Value::Number(_) => "Integer",
        Value::String(_) => "String",
        Value::Array(_) => "Array",
        Value::Object(_) => "Hash",
    };
    json!({ "__class": name })
}

/// A hash written with symbol keys (`{ key: "value" }`), the way Ruby shows it; a symbol value
/// (`{ foo: :bar }`) is `sym_values`.
#[allow(
    clippy::ref_option,
    reason = "call sites hand over a reference to the stored Option; test code"
)]
pub fn sym_hash(content: &Option<Json<Hash>>, sym_values: bool) -> Value {
    match content {
        None => Value::Null,
        Some(Json(h)) => Value::Object(
            h.iter()
                .map(|(k, v)| {
                    let v = match v {
                        Value::String(s) if sym_values => json!({ "__sym": s }),
                        other => other.clone(),
                    };
                    (format!(":{k}"), v)
                })
                .collect(),
        ),
    }
}

/// A record in Ruby's reading: `attributes` named here replace the model's raw column value.
pub fn view(mut record: Value, patches: &[(&str, Value)]) -> Value {
    for (name, value) in patches {
        record["attributes"][name] = value.clone();
    }
    record
}

/// A relation holding `records`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "call sites of the port pass the values by value; test code"
)]
pub fn relation(records: Vec<Value>) -> Value {
    json!({ "__relation": "SerializedAttributeTest::Topic", "records": records })
}

/// `Class.new { def self.dump(obj) = obj.value; def self.load(text) = new(text) }` used as
/// `serialize :content, coder: MyCoder` (`serialized_attribute_test.rb:299`): an app-defined
/// text codec over the column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyCoderValue(pub String);

pub struct MyCoder;

impl Codec for MyCoder {
    type Value = MyCoderValue;
    fn dump(value: &MyCoderValue) -> Option<String> {
        Some(value.0.clone())
    }
    fn load(text: Option<&str>) -> Result<MyCoderValue, String> {
        Ok(MyCoderValue(text.unwrap_or_default().to_owned()))
    }
}

topic!(
    /// `Topic.serialize :content, coder: MyCoder`.
    CoderTopic,
    Coded<MyCoder>
);

/// `store :content, coder: JSON`: the document is the column's JSON text. The `subtype` of
/// `EncryptedType`.
pub struct JsonText;

impl loco_orm::types::AttributeType for JsonText {
    type Value = Value;
    type Db = String;
    fn cast(input: loco_orm::types::AttributeInput) -> loco_orm::Result<Option<Value>> {
        Ok(match input {
            loco_orm::types::AttributeInput::Json(v) => Some(v),
            _ => None,
        })
    }
    fn deserialize(db: String) -> Value {
        serde_json::from_str(&db).unwrap_or(Value::Null)
    }
    fn serialize(value: &Value) -> String {
        value.to_string()
    }
}

/// Encrypts (`1`) or decrypts (`-1`) a text. This reversible shift stands for `MessageEncryptor`.
fn shift(text: &str, by: i16) -> String {
    text.chars()
        .map(|c| {
            char::from_u32(u32::try_from(i32::from(c as u16) + i32::from(by)).unwrap()).unwrap_or(c)
        })
        .collect()
}

/// `EncryptedType` (`serialized_attribute_test.rb:471`), a decorator over a `subtype`:
/// `serialize` encrypts what the subtype serializes and `deserialize` decrypts before the subtype
/// deserializes.
pub struct Encrypted<T>(std::marker::PhantomData<T>);

impl<T: loco_orm::types::AttributeType<Db = String>> loco_orm::types::AttributeType
    for Encrypted<T>
{
    type Value = T::Value;
    type Db = String;
    fn cast(input: loco_orm::types::AttributeInput) -> loco_orm::Result<Option<T::Value>> {
        T::cast(input)
    }
    fn deserialize(db: String) -> T::Value {
        T::deserialize(shift(&db, -1))
    }
    fn serialize(value: &T::Value) -> String {
        shift(&T::serialize(value), 1)
    }
}

topic!(
    /// `attribute :content, :encrypted, subtype: type_for_attribute(:content)`.
    EncryptedTopic,
    loco_orm::types::Attr<Encrypted<JsonText>>
);

/// `EncryptedType` for an attribute declared while the program runs: its subtype is a value.
#[derive(Debug)]
pub struct EncryptedType {
    pub subtype: std::sync::Arc<dyn ValueType>,
}

impl ValueType for EncryptedType {
    /// `ActiveModel::Type::Helpers::Mutable#cast`.
    fn cast(&self, input: AttributeInput) -> loco_orm::Result<AttributeInput> {
        self.deserialize(self.serialize_value(input)?)
    }
    fn deserialize(&self, raw: AttributeInput) -> loco_orm::Result<AttributeInput> {
        match raw {
            AttributeInput::Text(text) => self.subtype.deserialize(shift(&text, -1).into()),
            other => Ok(other),
        }
    }
    fn serialize_value(&self, value: AttributeInput) -> loco_orm::Result<AttributeInput> {
        Ok(match self.subtype.serialize_value(value)? {
            AttributeInput::Text(text) => shift(&text, 1).into(),
            other => other,
        })
    }
}

/// The type of `attribute :foo, type` (`serialized_attribute_test.rb:544`): `serialize` appends
/// `" serialized"`, `deserialize` takes it off.
pub struct Suffixed;

impl loco_orm::types::AttributeType for Suffixed {
    type Value = String;
    type Db = String;
    fn cast(input: AttributeInput) -> loco_orm::Result<Option<String>> {
        Ok(match input {
            AttributeInput::Text(t) => Some(t),
            _ => None,
        })
    }
    fn deserialize(db: String) -> String {
        db.replace(" serialized", "")
    }
    fn serialize(value: &String) -> String {
        format!("{value} serialized")
    }
}

/// `serialize :foo, coder: coder` over the type `T`: the coder's `dump` appends `" encoded"` and `T`
/// serializes that; its `load` takes it off what `T` deserialized.
pub struct Encoded<T>(std::marker::PhantomData<T>);

impl<T: loco_orm::types::AttributeType<Value = String>> loco_orm::types::AttributeType
    for Encoded<T>
{
    type Value = String;
    type Db = T::Db;
    fn cast(input: AttributeInput) -> loco_orm::Result<Option<String>> {
        T::cast(input)
    }
    fn deserialize(db: T::Db) -> String {
        T::deserialize(db).replace(" encoded", "")
    }
    fn serialize(value: &String) -> T::Db {
        T::serialize(&format!("{value} encoded"))
    }
}

/// `Class.new(Topic) { attribute :foo, type; serialize :foo, coder: coder }`: no column holds `foo`.
#[model(table_name = "topics")]
pub struct FooTopic {
    pub id: Id<FooTopic>,
    pub title: Option<String>,
    #[transient]
    pub foo: Option<loco_orm::types::Attr<Encoded<Suffixed>>>,
}

topic!(
    /// `Topic.serialize :content, type: Hash`, where a Hash keeps its insertion order: the
    /// document is the list of its pairs.
    OrderedTopic,
    Json<Vec<(String, i64)>>
);
