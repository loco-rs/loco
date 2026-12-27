//! Time zones for time-zone-aware attributes (Rails `Time.zone`, `ActiveSupport::TimeWithZone`,
//! `time_zone_aware_attributes`).
//!
//! The database keeps an instant in UTC. A [`TimeWithZone`] is that instant plus a [`TimeZone`]
//! to show it in. `Time.zone` is ambient in Rails; here it is the task-local [`current`] zone,
//! set for a block with [`with_zone`] (default UTC), as the locale and the encryption context are.
//! A field of type `Attr<ZonedAttr>` is a time-zone-aware `datetime` column: an assigned string is
//! read in the current zone, a blank or invalid one is nil, and a value read back is shown in the
//! current zone. A plain `Timestamp` field is Rails' unaware attribute (a UTC `Time`).
//!
//! ```rust
//! use loco_orm::zone::{TimeZone, TimeWithZone};
//! let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
//! let t = pacific.parse("2008-01-01 00:00:00 UTC").unwrap();
//! assert_eq!(t.time().to_string(), "2007-12-31 16:00:00");
//! ```

use std::future::Future;

use chrono::{
    DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone as _, Utc,
};

use crate::error::Result;
use crate::pg_value::{Infinitable, PgRange};
use crate::types::{Attr, AttributeInput, AttributeType, Timestamp};
use std::ops::Bound;

/// A zone Rails would not know (`ArgumentError: Invalid Timezone`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneError(pub String);

impl std::fmt::Display for ZoneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ZoneError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Tz(chrono_tz::Tz),
    Fixed(FixedOffset),
}

/// Rails' friendly zone names and their tz identifiers (`ActiveSupport::TimeZone::MAPPING`, Rails 8.1).
const FRIENDLY: &[(&str, &str)] = &[
    ("International Date Line West", "Etc/GMT+12"),
    ("Midway Island", "Pacific/Midway"),
    ("American Samoa", "Pacific/Pago_Pago"),
    ("Hawaii", "Pacific/Honolulu"),
    ("Alaska", "America/Juneau"),
    ("Pacific Time (US & Canada)", "America/Los_Angeles"),
    ("Tijuana", "America/Tijuana"),
    ("Mountain Time (US & Canada)", "America/Denver"),
    ("Arizona", "America/Phoenix"),
    ("Chihuahua", "America/Chihuahua"),
    ("Mazatlan", "America/Mazatlan"),
    ("Central Time (US & Canada)", "America/Chicago"),
    ("Saskatchewan", "America/Regina"),
    ("Guadalajara", "America/Mexico_City"),
    ("Mexico City", "America/Mexico_City"),
    ("Monterrey", "America/Monterrey"),
    ("Central America", "America/Guatemala"),
    ("Eastern Time (US & Canada)", "America/New_York"),
    ("Indiana (East)", "America/Indiana/Indianapolis"),
    ("Bogota", "America/Bogota"),
    ("Lima", "America/Lima"),
    ("Quito", "America/Lima"),
    ("Atlantic Time (Canada)", "America/Halifax"),
    ("Caracas", "America/Caracas"),
    ("La Paz", "America/La_Paz"),
    ("Santiago", "America/Santiago"),
    ("Asuncion", "America/Asuncion"),
    ("Newfoundland", "America/St_Johns"),
    ("Brasilia", "America/Sao_Paulo"),
    ("Buenos Aires", "America/Argentina/Buenos_Aires"),
    ("Montevideo", "America/Montevideo"),
    ("Georgetown", "America/Guyana"),
    ("Puerto Rico", "America/Puerto_Rico"),
    ("Greenland", "America/Nuuk"),
    ("Mid-Atlantic", "Atlantic/South_Georgia"),
    ("Azores", "Atlantic/Azores"),
    ("Cape Verde Is.", "Atlantic/Cape_Verde"),
    ("Dublin", "Europe/Dublin"),
    ("Edinburgh", "Europe/London"),
    ("Lisbon", "Europe/Lisbon"),
    ("London", "Europe/London"),
    ("Casablanca", "Africa/Casablanca"),
    ("Monrovia", "Africa/Monrovia"),
    ("UTC", "Etc/UTC"),
    ("Belgrade", "Europe/Belgrade"),
    ("Bratislava", "Europe/Bratislava"),
    ("Budapest", "Europe/Budapest"),
    ("Ljubljana", "Europe/Ljubljana"),
    ("Prague", "Europe/Prague"),
    ("Sarajevo", "Europe/Sarajevo"),
    ("Skopje", "Europe/Skopje"),
    ("Warsaw", "Europe/Warsaw"),
    ("Zagreb", "Europe/Zagreb"),
    ("Brussels", "Europe/Brussels"),
    ("Copenhagen", "Europe/Copenhagen"),
    ("Madrid", "Europe/Madrid"),
    ("Paris", "Europe/Paris"),
    ("Amsterdam", "Europe/Amsterdam"),
    ("Berlin", "Europe/Berlin"),
    ("Bern", "Europe/Zurich"),
    ("Zurich", "Europe/Zurich"),
    ("Rome", "Europe/Rome"),
    ("Stockholm", "Europe/Stockholm"),
    ("Vienna", "Europe/Vienna"),
    ("West Central Africa", "Africa/Algiers"),
    ("Bucharest", "Europe/Bucharest"),
    ("Cairo", "Africa/Cairo"),
    ("Helsinki", "Europe/Helsinki"),
    ("Kyiv", "Europe/Kyiv"),
    ("Riga", "Europe/Riga"),
    ("Sofia", "Europe/Sofia"),
    ("Tallinn", "Europe/Tallinn"),
    ("Vilnius", "Europe/Vilnius"),
    ("Athens", "Europe/Athens"),
    ("Istanbul", "Europe/Istanbul"),
    ("Minsk", "Europe/Minsk"),
    ("Jerusalem", "Asia/Jerusalem"),
    ("Harare", "Africa/Harare"),
    ("Pretoria", "Africa/Johannesburg"),
    ("Kaliningrad", "Europe/Kaliningrad"),
    ("Moscow", "Europe/Moscow"),
    ("St. Petersburg", "Europe/Moscow"),
    ("Volgograd", "Europe/Volgograd"),
    ("Samara", "Europe/Samara"),
    ("Kuwait", "Asia/Kuwait"),
    ("Riyadh", "Asia/Riyadh"),
    ("Nairobi", "Africa/Nairobi"),
    ("Baghdad", "Asia/Baghdad"),
    ("Tehran", "Asia/Tehran"),
    ("Abu Dhabi", "Asia/Muscat"),
    ("Muscat", "Asia/Muscat"),
    ("Baku", "Asia/Baku"),
    ("Tbilisi", "Asia/Tbilisi"),
    ("Yerevan", "Asia/Yerevan"),
    ("Kabul", "Asia/Kabul"),
    ("Ekaterinburg", "Asia/Yekaterinburg"),
    ("Islamabad", "Asia/Karachi"),
    ("Karachi", "Asia/Karachi"),
    ("Tashkent", "Asia/Tashkent"),
    ("Chennai", "Asia/Kolkata"),
    ("Kolkata", "Asia/Kolkata"),
    ("Mumbai", "Asia/Kolkata"),
    ("New Delhi", "Asia/Kolkata"),
    ("Kathmandu", "Asia/Kathmandu"),
    ("Dhaka", "Asia/Dhaka"),
    ("Sri Jayawardenepura", "Asia/Colombo"),
    ("Almaty", "Asia/Almaty"),
    ("Astana", "Asia/Almaty"),
    ("Novosibirsk", "Asia/Novosibirsk"),
    ("Rangoon", "Asia/Yangon"),
    ("Bangkok", "Asia/Bangkok"),
    ("Hanoi", "Asia/Bangkok"),
    ("Jakarta", "Asia/Jakarta"),
    ("Krasnoyarsk", "Asia/Krasnoyarsk"),
    ("Beijing", "Asia/Shanghai"),
    ("Chongqing", "Asia/Chongqing"),
    ("Hong Kong", "Asia/Hong_Kong"),
    ("Urumqi", "Asia/Urumqi"),
    ("Kuala Lumpur", "Asia/Kuala_Lumpur"),
    ("Singapore", "Asia/Singapore"),
    ("Taipei", "Asia/Taipei"),
    ("Perth", "Australia/Perth"),
    ("Irkutsk", "Asia/Irkutsk"),
    ("Ulaanbaatar", "Asia/Ulaanbaatar"),
    ("Seoul", "Asia/Seoul"),
    ("Osaka", "Asia/Tokyo"),
    ("Sapporo", "Asia/Tokyo"),
    ("Tokyo", "Asia/Tokyo"),
    ("Yakutsk", "Asia/Yakutsk"),
    ("Darwin", "Australia/Darwin"),
    ("Adelaide", "Australia/Adelaide"),
    ("Canberra", "Australia/Canberra"),
    ("Melbourne", "Australia/Melbourne"),
    ("Sydney", "Australia/Sydney"),
    ("Brisbane", "Australia/Brisbane"),
    ("Hobart", "Australia/Hobart"),
    ("Vladivostok", "Asia/Vladivostok"),
    ("Guam", "Pacific/Guam"),
    ("Port Moresby", "Pacific/Port_Moresby"),
    ("Magadan", "Asia/Magadan"),
    ("Srednekolymsk", "Asia/Srednekolymsk"),
    ("Solomon Is.", "Pacific/Guadalcanal"),
    ("New Caledonia", "Pacific/Noumea"),
    ("Fiji", "Pacific/Fiji"),
    ("Kamchatka", "Asia/Kamchatka"),
    ("Marshall Is.", "Pacific/Majuro"),
    ("Auckland", "Pacific/Auckland"),
    ("Wellington", "Pacific/Auckland"),
    ("Nuku'alofa", "Pacific/Tongatapu"),
    ("Tokelau Is.", "Pacific/Fakaofo"),
    ("Chatham Is.", "Pacific/Chatham"),
    ("Samoa", "Pacific/Apia"),
];

/// A time zone: a named one (Rails friendly name or IANA) or a fixed offset (`in_time_zone 1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeZone(Kind);

impl TimeZone {
    /// UTC.
    #[must_use]
    pub const fn utc() -> Self {
        Self(Kind::Tz(chrono_tz::UTC))
    }

    /// `ActiveSupport::TimeZone["Pacific Time (US & Canada)"]`, or an IANA name.
    ///
    /// # Errors
    /// `ZoneError` for a name neither Rails nor the time zone database knows.
    pub fn named(name: &str) -> std::result::Result<Self, ZoneError> {
        if let Some((_, id)) = FRIENDLY.iter().find(|(n, _)| n.eq_ignore_ascii_case(name))
            && let Ok(tz) = id.parse::<chrono_tz::Tz>()
        {
            return Ok(Self(Kind::Tz(tz)));
        }
        name.parse::<chrono_tz::Tz>()
            .map(|tz| Self(Kind::Tz(tz)))
            .map_err(|_| ZoneError(format!("Invalid Timezone: {name}")))
    }

    /// `ActiveSupport::TimeZone[1]`: the first of Rails' named zones whose standard offset is
    /// `hours` east of UTC (zones sorted by offset, then name), so `-2` is a named zone that
    /// may observe DST, as in Rails. A whole hour no named zone has is a fixed offset.
    ///
    /// An offset beyond ±24 hours is no zone: it reads as UTC.
    #[must_use]
    pub fn hours(hours: i32) -> Self {
        use chrono_tz::OffsetComponents;
        let now = Utc::now().naive_utc();
        let mut zones: Vec<(i32, &str, chrono_tz::Tz)> = FRIENDLY
            .iter()
            .filter_map(|(name, id)| {
                let tz = id.parse::<chrono_tz::Tz>().ok()?;
                let base = tz
                    .offset_from_utc_datetime(&now)
                    .base_utc_offset()
                    .num_seconds();
                Some((i32::try_from(base).ok()?, *name, tz))
            })
            .collect();
        zones.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
        let seconds = hours.saturating_mul(3600);
        match zones.iter().find(|z| z.0 == seconds) {
            Some(z) => Self(Kind::Tz(z.2)),
            None => {
                Self(FixedOffset::east_opt(seconds).map_or(Kind::Tz(chrono_tz::UTC), Kind::Fixed))
            }
        }
    }

    /// The zone's name (`Pacific Time (US & Canada)`, an IANA name, or `+01:00`).
    #[must_use]
    pub fn name(&self) -> String {
        match self.0 {
            Kind::Tz(tz) => FRIENDLY
                .iter()
                .find(|(_, id)| *id == tz.name())
                .map_or_else(|| tz.name().to_owned(), |(n, _)| (*n).to_owned()),
            Kind::Fixed(f) => f.to_string(),
        }
    }

    #[allow(clippy::trivially_copy_pass_by_ref, reason = "public signature kept")]
    fn offset_at(&self, instant: Timestamp) -> FixedOffset {
        match self.0 {
            Kind::Tz(tz) => tz.offset_from_utc_datetime(&instant.naive_utc()).fix(),
            Kind::Fixed(f) => f,
        }
    }

    /// `Time.zone.local(..)` / the instant that reads `wall` here. A wall time that happens twice
    /// is the earlier instant; one that never happens moves on by the gap.
    #[must_use]
    pub fn at(&self, wall: NaiveDateTime) -> TimeWithZone {
        let instant = match self.0 {
            Kind::Fixed(f) => {
                (wall - chrono::Duration::seconds(i64::from(f.local_minus_utc()))).and_utc()
            }
            Kind::Tz(tz) => match tz.from_local_datetime(&wall) {
                chrono::LocalResult::Single(t) => t.with_timezone(&Utc),
                chrono::LocalResult::Ambiguous(first, _) => first.with_timezone(&Utc),
                chrono::LocalResult::None => {
                    let before = tz.offset_from_utc_datetime(&(wall - chrono::Duration::hours(24)));
                    (wall - chrono::Duration::seconds(i64::from(before.fix().local_minus_utc())))
                        .and_utc()
                }
            },
        };
        TimeWithZone {
            instant,
            zone: *self,
        }
    }

    /// `Time.zone.local(y, m, d, h, mi, s)`.
    #[must_use]
    #[allow(
        clippy::many_single_char_names,
        reason = "follow the algorithm's names"
    )]
    pub fn local(&self, y: i32, m: u32, d: u32, h: u32, mi: u32, s: u32) -> Option<TimeWithZone> {
        let wall = NaiveDate::from_ymd_opt(y, m, d)?.and_hms_opt(h, mi, s)?;
        Some(self.at(wall))
    }

    /// An instant shown in this zone (`time.in_time_zone(zone)`).
    #[must_use]
    pub const fn show(&self, instant: Timestamp) -> TimeWithZone {
        TimeWithZone {
            instant,
            zone: *self,
        }
    }

    /// `Time.zone.parse(text)`: a date and time read in the zone, or with its own offset; `None`
    /// for what is not one (Rails returns nil from the attribute).
    #[must_use]
    pub fn parse(&self, text: &str) -> Option<TimeWithZone> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        if let Ok(t) = DateTime::parse_from_rfc3339(text) {
            return Some(self.show(t.with_timezone(&Utc)));
        }
        for f in [
            "%Y-%m-%d %H:%M:%S%.f %z",
            "%Y-%m-%d %H:%M:%S%.f %Z",
            "%a %b %d %H:%M:%S %Y %z",
        ] {
            if let Ok(t) = DateTime::parse_from_str(text, f) {
                return Some(self.show(t.with_timezone(&Utc)));
            }
        }
        // `2008-01-01 00:00:00 UTC` (`Time#to_s` of a UTC time).
        if let Some(rest) = text.strip_suffix(" UTC")
            && let Ok(w) = NaiveDateTime::parse_from_str(rest, "%Y-%m-%d %H:%M:%S%.f")
        {
            return Some(self.show(w.and_utc()));
        }
        for f in [
            "%Y-%m-%d %H:%M:%S%.f",
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%d %H:%M",
            "%Y-%m-%dT%H:%M",
            "%a %b %d %H:%M:%S %Y",
            "%b %d %H:%M:%S %Y",
        ] {
            if let Ok(w) = NaiveDateTime::parse_from_str(text, f) {
                return Some(self.at(w));
            }
        }
        // A date alone (`Time.zone.parse("2011-03-24")`) is that day's midnight in the zone.
        if let Ok(d) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") {
            return d.and_hms_opt(0, 0, 0).map(|w| self.at(w));
        }
        None
    }

    /// A time of day (`"10:00:00"`) on `2000-01-01`, read in the zone (a Rails `time` column).
    #[must_use]
    pub fn parse_time_of_day(&self, text: &str) -> Option<TimeWithZone> {
        let text = text.trim();
        let t = NaiveTime::parse_from_str(text, "%H:%M:%S%.f")
            .or_else(|_| NaiveTime::parse_from_str(text, "%H:%M"))
            .or_else(|_| NaiveTime::parse_from_str(&text.to_uppercase(), "%I:%M:%S%p"))
            .or_else(|_| NaiveTime::parse_from_str(&text.to_uppercase(), "%I:%M%p"))
            .ok()?;
        Some(self.at(NaiveDate::from_ymd_opt(2000, 1, 1)?.and_time(t)))
    }
}

/// `ActiveSupport::TimeWithZone`: an instant shown in a zone. Equal when the instants are.
#[derive(Debug, Clone, Copy)]
pub struct TimeWithZone {
    instant: Timestamp,
    zone: TimeZone,
}

impl PartialEq for TimeWithZone {
    fn eq(&self, other: &Self) -> bool {
        self.instant == other.instant
    }
}

impl Eq for TimeWithZone {}

impl PartialEq<Timestamp> for TimeWithZone {
    fn eq(&self, other: &Timestamp) -> bool {
        self.instant == *other
    }
}

impl TimeWithZone {
    /// An instant shown in `zone`.
    #[must_use]
    pub const fn new(instant: Timestamp, zone: TimeZone) -> Self {
        Self { instant, zone }
    }

    /// The instant in UTC (`utc`).
    #[must_use]
    pub const fn utc(&self) -> Timestamp {
        self.instant
    }

    /// The zone it is shown in (`time_zone`).
    #[must_use]
    pub const fn time_zone(&self) -> TimeZone {
        self.zone
    }

    /// The wall clock in the zone (`time`).
    #[must_use]
    pub fn time(&self) -> NaiveDateTime {
        self.instant
            .with_timezone(&self.zone.offset_at(self.instant))
            .naive_local()
    }

    /// The zone's UTC offset in whole hours at this instant (`utc_offset / 3600`).
    #[must_use]
    pub fn offset_hours(&self) -> i32 {
        self.time_zone().offset_at(self.instant).local_minus_utc() / 3600
    }

    /// `Time#to_a`: `[sec, min, hour, day, month, year, wday, yday, isdst, zone]` as Ruby gives it
    /// (`wday` counts from Sunday = 0, `yday` from 1).
    #[must_use]
    pub fn to_a(&self) -> (u32, u32, u32, u32, u32, i32, u32, u32, bool, String) {
        use chrono::{Datelike, Timelike};
        let w = self.time();
        let dst = match self.zone.0 {
            Kind::Tz(tz) => {
                use chrono_tz::OffsetComponents;
                tz.offset_from_utc_datetime(&self.instant.naive_utc())
                    .dst_offset()
                    .num_seconds()
                    != 0
            }
            Kind::Fixed(_) => false,
        };
        (
            w.second(),
            w.minute(),
            w.hour(),
            w.day(),
            w.month(),
            w.year(),
            w.weekday().num_days_from_sunday(),
            w.ordinal(),
            dst,
            self.zone(),
        )
    }

    /// `zone`: the zone's abbreviation at this instant (`PST`, `PDT`, `UTC`), as Rails' `Time#zone`.
    #[must_use]
    pub fn zone(&self) -> String {
        match self.zone.0 {
            Kind::Tz(tz) => {
                use chrono_tz::OffsetName;
                tz.offset_from_utc_datetime(&self.instant.naive_utc())
                    .abbreviation()
                    .unwrap_or_default()
                    .to_owned()
            }
            Kind::Fixed(_) => String::new(),
        }
    }

    /// `to_s`: `2007-12-31 16:00:00 -0800`, or `... UTC` in UTC.
    #[must_use]
    pub fn to_rails_string(&self) -> String {
        let offset = self.zone.offset_at(self.instant);
        let wall = self.time().format("%Y-%m-%d %H:%M:%S");
        if offset.local_minus_utc() == 0 && self.zone == TimeZone::utc() {
            format!("{wall} UTC")
        } else {
            let secs = offset.local_minus_utc();
            let sign = if secs < 0 { '-' } else { '+' };
            format!(
                "{wall} {sign}{:02}{:02}",
                secs.abs() / 3600,
                secs.abs() % 3600 / 60
            )
        }
    }

    /// The same instant in another zone (`in_time_zone`).
    #[must_use]
    pub const fn in_time_zone(&self, zone: TimeZone) -> Self {
        Self {
            instant: self.instant,
            zone,
        }
    }
}

impl crate::types::Precision for TimeWithZone {
    fn truncated(self, digits: u32) -> Self {
        Self {
            instant: crate::types::Precision::truncated(self.instant, digits),
            zone: self.zone,
        }
    }
}

impl<T: AttributeType> crate::types::Precision for Attr<T>
where
    T::Value: crate::types::Precision,
{
    fn truncated(self, digits: u32) -> Self {
        Self(crate::types::Precision::truncated(self.0, digits))
    }
}

impl From<TimeWithZone> for AttributeInput {
    fn from(t: TimeWithZone) -> Self {
        Self::Text(t.instant.to_rfc3339())
    }
}

impl From<Infinitable<TimeWithZone>> for AttributeInput {
    fn from(t: Infinitable<TimeWithZone>) -> Self {
        match t {
            Infinitable::NegInfinity => Self::Float(f64::NEG_INFINITY),
            Infinitable::Finite(t) => t.into(),
            Infinitable::Infinity => Self::Float(f64::INFINITY),
        }
    }
}

tokio::task_local! {
    static CURRENT: TimeZone;
}

/// `Time.zone`: the zone set by [`with_zone`], else UTC.
#[must_use]
pub fn current() -> TimeZone {
    CURRENT.try_with(|z| *z).unwrap_or_else(|_| TimeZone::utc())
}

/// Run `f` with `Time.zone` set to `zone` (Rails `Time.use_zone`, the tests' `in_time_zone`).
pub async fn with_zone<F: Future>(zone: TimeZone, f: F) -> F::Output {
    CURRENT.scope(zone, f).await
}

/// `Time.use_zone` for synchronous code.
pub fn with_zone_sync<T>(zone: TimeZone, f: impl FnOnce() -> T) -> T {
    CURRENT.sync_scope(zone, f)
}

/// A time-zone-aware `datetime` attribute (`time_zone_aware_attributes`): a `timestamp` column
/// read and assigned as a [`TimeWithZone`] in the current zone. A blank or invalid string is nil.
///
/// PostgreSQL's `infinity` is no [`TimeWithZone`]: casting it is an error, and so is reading it. A column that may
/// hold it is a [`ZonedInfinitableAttr`].
pub struct ZonedAttr;

impl AttributeType for ZonedAttr {
    type Value = TimeWithZone;
    type Db = Timestamp;
    fn cast(input: AttributeInput) -> Result<Option<TimeWithZone>> {
        crate::types::cast::refuse_infinity(&input, "InfinitableZoned")?;
        let zone = current();
        Ok(match input {
            AttributeInput::Text(t) => zone.parse(&t),
            AttributeInput::Time(t) => Some(zone.show(t.and_utc())),
            _ => None,
        })
    }
    fn deserialize(db: Timestamp) -> TimeWithZone {
        current().show(db)
    }
    fn serialize(value: &TimeWithZone) -> Timestamp {
        value.instant
    }
}

/// A time-zone-aware `datetime` attribute that may be PostgreSQL's `infinity` or `-infinity`: as [`ZonedAttr`], and
/// the strings `"infinity"` and `"-infinity"` and the infinite floats are the infinities, as in Rails.
pub struct ZonedInfinitableAttr;

impl AttributeType for ZonedInfinitableAttr {
    type Value = Infinitable<TimeWithZone>;
    type Db = Infinitable<Timestamp>;
    fn cast(input: AttributeInput) -> Result<Option<Self::Value>> {
        if let Some(infinite) = crate::types::cast::infinity(&input) {
            return Ok(Some(infinite));
        }
        Ok(ZonedAttr::cast(input)?.map(Infinitable::Finite))
    }
    fn deserialize(db: Infinitable<Timestamp>) -> Self::Value {
        db.map(ZonedAttr::deserialize)
    }
    fn serialize(value: &Self::Value) -> Infinitable<Timestamp> {
        value.map(|t| t.instant)
    }
}

/// A time-zone-aware `time` attribute: `"10:00:00"` is `2000-01-01 10:00` in the current zone.
pub struct ZonedTimeAttr;

impl AttributeType for ZonedTimeAttr {
    type Value = TimeWithZone;
    type Db = Timestamp;
    #[allow(clippy::unwrap_used, reason = "2000-01-01 is a valid date")]
    fn cast(input: AttributeInput) -> Result<Option<TimeWithZone>> {
        let zone = current();
        // A Rails `time` column carries no date: the wall time of day in the zone, on 2000-01-01.
        let day_one = |t: TimeWithZone| {
            // reason: 2000-01-01 is a valid date.
            zone.at(NaiveDate::from_ymd_opt(2000, 1, 1)
                .unwrap()
                .and_time(t.time().time()))
        };
        Ok(match input {
            AttributeInput::Text(t) => zone
                .parse_time_of_day(&t)
                .or_else(|| zone.parse(&t).map(day_one)),
            AttributeInput::Time(t) => Some(day_one(zone.show(t.and_utc()))),
            _ => None,
        })
    }
    fn deserialize(db: Timestamp) -> TimeWithZone {
        current().show(db)
    }
    fn serialize(value: &TimeWithZone) -> Timestamp {
        value.instant
    }
}

/// A time-zone-aware attribute over a database `time` column (no date): the column holds the UTC time of
/// day, read as that time on `2000-01-01` in the current zone. Casts as [`ZonedTimeAttr`].
pub struct ZonedTimeOfDayAttr;

impl AttributeType for ZonedTimeOfDayAttr {
    type Value = TimeWithZone;
    type Db = chrono::NaiveTime;
    fn cast(input: AttributeInput) -> Result<Option<TimeWithZone>> {
        ZonedTimeAttr::cast(input)
    }
    #[allow(clippy::unwrap_used, reason = "2000-01-01 is a valid date")]
    fn deserialize(db: chrono::NaiveTime) -> TimeWithZone {
        let day_one = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap().and_time(db);
        current().show(day_one.and_utc())
    }
    fn serialize(value: &TimeWithZone) -> chrono::NaiveTime {
        value.instant.time()
    }
}

/// A zone-aware `datetime` field.
pub type Zoned = Attr<ZonedAttr>;

/// A zone-aware `datetime` field that may be `infinity` or `-infinity`.
pub type InfinitableZoned = Attr<ZonedInfinitableAttr>;

/// A range of zone-aware times (`self.time_zone_aware_types += [:tsrange, :tstzrange]`): each
/// bound is a [`TimeWithZone`] in [`current`], and an open end stays open.
pub type ZonedRange = PgRange<TimeWithZone>;

impl TimeZone {
    /// `Time.zone`-aware cast of a range assigned from strings (`"2017-09-26 07:30:59 -0700"..`): each bound
    /// is read with [`TimeZone::parse`]; a bound that is not a time is an open end, as in Rails.
    #[must_use]
    pub fn parse_range(
        &self,
        lower: Option<&str>,
        upper: Option<&str>,
        exclude_end: bool,
    ) -> ZonedRange {
        let lower = lower
            .and_then(|t| self.parse(t))
            .map_or(Bound::Unbounded, Bound::Included);
        let upper = upper
            .and_then(|t| self.parse(t))
            .map_or(Bound::Unbounded, |t| {
                if exclude_end {
                    Bound::Excluded(t)
                } else {
                    Bound::Included(t)
                }
            });
        PgRange::new(lower, upper)
    }
}

fn map_bound<A, B>(b: &Bound<A>, f: &impl Fn(&A) -> B) -> Bound<B> {
    match b {
        Bound::Included(v) => Bound::Included(f(v)),
        Bound::Excluded(v) => Bound::Excluded(f(v)),
        Bound::Unbounded => Bound::Unbounded,
    }
}

fn map_range<A, B>(r: &PgRange<A>, f: impl Fn(&A) -> B) -> PgRange<B> {
    match r {
        PgRange::Empty => PgRange::Empty,
        PgRange::Bounded { lower, upper } => {
            PgRange::new(map_bound(lower, &f), map_bound(upper, &f))
        }
    }
}

/// A zone-aware `tstzrange` column.
pub struct ZonedTstzRangeAttr;

impl AttributeType for ZonedTstzRangeAttr {
    type Value = ZonedRange;
    type Db = PgRange<Timestamp>;
    fn cast(_: AttributeInput) -> Result<Option<ZonedRange>> {
        Ok(None)
    }
    fn deserialize(db: PgRange<Timestamp>) -> ZonedRange {
        let zone = current();
        map_range(&db, |t| zone.show(*t))
    }
    fn serialize(value: &ZonedRange) -> PgRange<Timestamp> {
        map_range(value, |t| t.instant)
    }
}

/// A zone-aware `tsrange` column: the column holds UTC wall times.
pub struct ZonedTsRangeAttr;

impl AttributeType for ZonedTsRangeAttr {
    type Value = ZonedRange;
    type Db = PgRange<NaiveDateTime>;
    fn cast(_: AttributeInput) -> Result<Option<ZonedRange>> {
        Ok(None)
    }
    fn deserialize(db: PgRange<NaiveDateTime>) -> ZonedRange {
        let zone = current();
        map_range(&db, |t| zone.show(t.and_utc()))
    }
    fn serialize(value: &ZonedRange) -> PgRange<NaiveDateTime> {
        map_range(value, |t| t.instant.naive_utc())
    }
}

/// A zone-aware `tstzrange[]` column.
pub struct ZonedTstzRangesAttr;

impl AttributeType for ZonedTstzRangesAttr {
    type Value = Vec<ZonedRange>;
    type Db = Vec<PgRange<Timestamp>>;
    fn cast(_: AttributeInput) -> Result<Option<Vec<ZonedRange>>> {
        Ok(None)
    }
    fn deserialize(db: Vec<PgRange<Timestamp>>) -> Vec<ZonedRange> {
        db.into_iter()
            .map(ZonedTstzRangeAttr::deserialize)
            .collect()
    }
    fn serialize(value: &Vec<ZonedRange>) -> Vec<PgRange<Timestamp>> {
        value.iter().map(ZonedTstzRangeAttr::serialize).collect()
    }
}

/// A zone-aware `tsrange[]` column.
pub struct ZonedTsRangesAttr;

impl AttributeType for ZonedTsRangesAttr {
    type Value = Vec<ZonedRange>;
    type Db = Vec<PgRange<NaiveDateTime>>;
    fn cast(_: AttributeInput) -> Result<Option<Vec<ZonedRange>>> {
        Ok(None)
    }
    fn deserialize(db: Vec<PgRange<NaiveDateTime>>) -> Vec<ZonedRange> {
        db.into_iter().map(ZonedTsRangeAttr::deserialize).collect()
    }
    fn serialize(value: &Vec<ZonedRange>) -> Vec<PgRange<NaiveDateTime>> {
        value.iter().map(ZonedTsRangeAttr::serialize).collect()
    }
}
