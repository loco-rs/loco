//! `finder_test.rb`: the `default_timezone = :local` rows (`spec-gap:12.20`, queue 205, D2519). Rails runs them under
//! `with_env_tz "America/New_York"` and `with_timezone_config default: :local`; `Cx::in_zone` sets the process zone and
//! opens the connection with `DefaultTimezone::Local`. The fixture rows hold the UTC text of the yaml, so under `:local`
//! the stored wall time is read as New York time (the recorded `written_on` is 18:28:11Z for a stored 14:28:11), and a
//! UTC instant written into a condition is converted to that wall time. `written_on` is a `Timestamp` here: it is an
//! instant, not a wall time.
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

const TOPICS: &[&str] = &["topics"];

#[model(table_name = "topics")]
pub struct LocalTopic {
    pub id: Id<LocalTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub author_email_address: Option<String>,
    pub written_on: Option<Timestamp>,
    pub bonus_time: Option<Time>,
    pub last_read: Option<Date>,
    pub content: Option<String>,
    pub important: Option<String>,
    pub binary_content: Option<Vec<u8>>,
    #[column(default)]
    pub approved: Option<bool>,
    #[column(default)]
    pub replies_count: Option<i32>,
    #[column(default)]
    pub unique_replies_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(name = "group")]
    pub group_: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<Timestamp>,
    #[timestamp(none)]
    pub updated_at: Option<Timestamp>,
}

/// The record as Rails prints it: class `Topic`.
struct AsTopic<'a>(&'a LocalTopic);

impl Ser for AsTopic<'_> {
    fn ser(&self) -> serde_json::Value {
        use chrono::TimeZone;
        let mut v = loco_orm_conformance::ser::record(self.0);
        v["__record"] = serde_json::Value::String("Topic".into());
        // Rails reads a `time` column as an instant on 2000-01-01 in the zone; loco-orm keeps a bare time of day.
        // Print it the way Rails does: that day and time in the process zone, as UTC.
        // `Topic` declares `serialize :content` (YAML): the table holds `--- Have a nice day\n...\n`, Rails prints the value.
        if let Some(yaml) = &self.0.content {
            let plain = yaml
                .strip_prefix("--- ")
                .unwrap_or(yaml)
                .trim_end_matches('\n')
                .trim_end_matches("...")
                .trim_end_matches('\n');
            v["attributes"]["content"] = serde_json::Value::String(plain.to_owned());
        }
        if let Some(time) = self.0.bonus_time {
            let day = chrono::NaiveDate::from_ymd_opt(2000, 1, 1)
                .unwrap()
                .and_time(time);
            let instant = chrono::Local
                .from_local_datetime(&day)
                .single()
                .unwrap()
                .with_timezone(&chrono::Utc);
            v["attributes"]["bonus_time"] = instant.ser();
        }
        v
    }
}

#[tokio::test]
async fn finder__test_condition_utc_time_interpolation_with_default_timezone_local() {
    let cx = Cx::in_zone(TOPICS, "America/New_York").await;
    let tx = cx.tx().await;
    let topic = LocalTopic::query()
        .order(LocalTopic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let found = LocalTopic::filter(LocalTopic::written_on.eq(topic.written_on.unwrap()))
        .order(LocalTopic::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1596", &found.as_ref().map(AsTopic));
}

#[tokio::test]
async fn finder__test_hash_condition_utc_time_interpolation_with_default_timezone_local() {
    let cx = Cx::in_zone(TOPICS, "America/New_York").await;
    let tx = cx.tx().await;
    let topic = LocalTopic::query()
        .order(LocalTopic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let found = LocalTopic::query()
        .order(LocalTopic::id)
        .find_by(LocalTopic::written_on.eq(topic.written_on.unwrap()))
        .on(&tx)
        .await
        .unwrap();
    check("L1605", &found.as_ref().map(AsTopic));
}
