//! Reading what a browser puts in an HTML form.
//!
//! A form sends text. An empty input is `""`, not a missing field; a
//! `datetime-local` input has no time zone; a JSON column is text somebody
//! typed. These functions go in `#[serde(deserialize_with = "..")]` on the
//! struct a `Form<T>` reads, as `generate scaffold` writes them:
//!
//! ```rust
//! use loco_rs::controller::form;
//!
//! #[derive(serde::Deserialize)]
//! pub struct PostParams {
//!     pub title: String,
//!     #[serde(default, deserialize_with = "form::blank_as_none")]
//!     pub rating: Option<i64>,
//! }
//! ```
//!
//! They read text only: a struct that a `Json<T>` reads does not need them.

use loco_orm::{NaiveDateTime, Timestamp};
use serde::{
    de::{
        value::{Error as ValueError, StringDeserializer},
        DeserializeOwned, Error as _, IntoDeserializer, Visitor,
    },
    forward_to_deserialize_any, Deserialize, Deserializer,
};

/// `None` for an empty input, as Rails reads one for a nullable number or
/// date; otherwise the value.
///
/// # Errors
///
/// When the text is not a `T`.
pub fn blank_as_none<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    text(deserializer)?
        .map(|text| T::deserialize(Text(text)).map_err(D::Error::custom))
        .transpose()
}

/// A value typed as JSON.
///
/// # Errors
///
/// When the text is not JSON, or not a `T`.
pub fn json<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let text = String::deserialize(deserializer)?;
    serde_json::from_str(&text).map_err(D::Error::custom)
}

/// [`json()`], with `None` for an empty input.
///
/// # Errors
///
/// When the text is not JSON, or not a `T`.
pub fn json_or_none<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    text(deserializer)?
        .map(|text| serde_json::from_str(&text).map_err(D::Error::custom))
        .transpose()
}

/// A column a `datetime-local` input fills: [`Timestamp`], which reads the
/// text as UTC unless it names an offset, or [`NaiveDateTime`].
pub trait DateTimeInput: Sized {
    /// The value of the input's text, or `None` when it is not a time.
    fn from_input(text: &str) -> Option<Self>;
}

impl DateTimeInput for NaiveDateTime {
    fn from_input(text: &str) -> Option<Self> {
        // The browser leaves the seconds out when they are zero.
        ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"]
            .iter()
            .find_map(|format| Self::parse_from_str(text, format).ok())
    }
}

impl DateTimeInput for Timestamp {
    fn from_input(text: &str) -> Option<Self> {
        let naive = || NaiveDateTime::from_input(text).map(|time| time.and_utc());
        text.parse().ok().or_else(naive)
    }
}

/// A time from a `datetime-local` input.
///
/// # Errors
///
/// When the text is not a time.
pub fn datetime<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DateTimeInput,
{
    parse_datetime(&String::deserialize(deserializer)?)
}

/// [`datetime`], with `None` for an empty input.
///
/// # Errors
///
/// When the text is not a time.
pub fn datetime_or_none<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DateTimeInput,
{
    text(deserializer)?
        .map(|text| parse_datetime(&text))
        .transpose()
}

fn parse_datetime<T: DateTimeInput, E: serde::de::Error>(text: &str) -> Result<T, E> {
    T::from_input(text).ok_or_else(|| E::custom(format!("`{text}` is not a date and time")))
}

/// The input's text, or `None` when it is empty.
fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let text = Option::<String>::deserialize(deserializer)?;
    Ok(text.filter(|text| !text.is_empty()))
}

/// Text that reads as the number or boolean it spells, as `Form` itself reads
/// a field that is not optional.
struct Text(String);

macro_rules! parsed {
    ($($method:ident $visit:ident $type:ty),* $(,)?) => {
        $(fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
            visitor.$visit(self.0.parse::<$type>().map_err(ValueError::custom)?)
        })*
    };
}

impl<'de> Deserializer<'de> for Text {
    type Error = ValueError;

    parsed! {
        deserialize_bool visit_bool bool,
        deserialize_i8 visit_i8 i8,
        deserialize_i16 visit_i16 i16,
        deserialize_i32 visit_i32 i32,
        deserialize_i64 visit_i64 i64,
        deserialize_u8 visit_u8 u8,
        deserialize_u16 visit_u16 u16,
        deserialize_u32 visit_u32 u32,
        deserialize_u64 visit_u64 u64,
        deserialize_f32 visit_f32 f32,
        deserialize_f64 visit_f64 f64,
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        visitor.visit_string(self.0)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        let text: StringDeserializer<ValueError> = self.0.into_deserializer();
        text.deserialize_enum(name, variants, visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, ValueError> {
        visitor.visit_newtype_struct(self)
    }

    forward_to_deserialize_any! {
        i128 u128 char str string bytes byte_buf option unit unit_struct seq
        tuple tuple_struct map struct identifier ignored_any
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, extract::FromRequest};
    use axum::{extract::Form, http::Request};
    use serde_json::{json, Value};

    use super::*;

    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(rename_all = "snake_case")]
    enum Status {
        InReview,
    }

    #[derive(Debug, Deserialize)]
    struct Params {
        #[serde(default, deserialize_with = "blank_as_none")]
        rating: Option<i64>,
        #[serde(default, deserialize_with = "blank_as_none")]
        score: Option<f64>,
        #[serde(default, deserialize_with = "blank_as_none")]
        listed: Option<bool>,
        #[serde(default, deserialize_with = "blank_as_none")]
        note: Option<String>,
        #[serde(default, deserialize_with = "blank_as_none")]
        status: Option<Status>,
        #[serde(default, deserialize_with = "json_or_none")]
        meta: Option<Value>,
        #[serde(default, deserialize_with = "datetime_or_none")]
        at: Option<Timestamp>,
    }

    async fn read<T: DeserializeOwned>(body: &str) -> Result<T, String> {
        let request = Request::post("/")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(body.to_string()))
            .unwrap();
        let form = Form::<T>::from_request(request, &()).await;
        form.map(|form| form.0).map_err(|err| err.body_text())
    }

    #[tokio::test]
    async fn an_empty_or_missing_input_is_none() {
        for body in ["", "rating=&score=&listed=&note=&status=&meta=&at="] {
            let params: Params = read(body).await.expect(body);
            assert_eq!(params.rating, None);
            assert_eq!(params.score, None);
            assert_eq!(params.listed, None);
            assert_eq!(params.note, None);
            assert_eq!(params.status, None);
            assert_eq!(params.meta, None);
            assert_eq!(params.at, None);
        }
    }

    #[tokio::test]
    async fn a_filled_input_is_read_as_its_type() {
        let body = "rating=-5&score=1.5&listed=true&note=7&status=in_review\
                    &meta=%7B%22a%22%3A1%7D&at=2026-01-02T10:30";
        let params: Params = read(body).await.unwrap();
        assert_eq!(params.rating, Some(-5));
        assert_eq!(params.score, Some(1.5));
        assert_eq!(params.listed, Some(true));
        assert_eq!(params.note.as_deref(), Some("7"));
        assert_eq!(params.status, Some(Status::InReview));
        assert_eq!(params.meta, Some(json!({ "a": 1 })));
        assert_eq!(params.at.unwrap().to_string(), "2026-01-02 10:30:00 UTC");
    }

    #[tokio::test]
    async fn text_of_the_wrong_type_is_refused() {
        for body in ["rating=five", "status=gone", "meta=%7B", "at=soon"] {
            assert!(read::<Params>(body).await.is_err(), "{body}");
        }
    }

    #[tokio::test]
    async fn a_required_time_and_json_are_read() {
        #[derive(Deserialize)]
        struct Required {
            #[serde(deserialize_with = "datetime")]
            at: Timestamp,
            #[serde(deserialize_with = "json")]
            tags: Vec<String>,
        }
        let params: Required = read("at=2026-01-02T10:30:05%2B01:00&tags=%5B%22a%22%5D")
            .await
            .unwrap();
        assert_eq!(params.at.to_string(), "2026-01-02 09:30:05 UTC");
        assert_eq!(params.tags, ["a"]);
    }
}
