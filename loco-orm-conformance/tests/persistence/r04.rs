//! `dirty_test.rb`, the rows that were `na(R04)` "runtime coercion" (unit XN, D3302): a value
//! assigned from text is cast (`loco_orm::types::cast`) before the typed setter, and the changeset
//! then answers `changed?` / `changes` / `attribute_change` as Rails does for the cast value.
use loco_orm::rails_time::Zone;
use loco_orm::types::cast;
use loco_orm::write::{NewRow as _, Unsaved};
use loco_orm_conformance::grouped;
use loco_orm_conformance::models::{NumericData, Pirate, Topic};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["pirates", "parrots", "people"];

fn small(v: Option<i64>) -> Option<i32> {
    v.and_then(|n| i32::try_from(n).ok())
}

#[tokio::test]
async fn dirty__test_integer_zero_to_string_zero_not_marked_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::parrot_id, 0)
        .set(Pirate::catchphrase, "arrr".to_owned())
        .create()
        .on(&tx)
        .await;
    check("L233", &pirate.is_ok());
    let pirate = pirate.unwrap();
    check("L235", &!pirate.change().has_changes_to_save());
    // `pirate.parrot_id = "0"`
    let same = pirate
        .change()
        .set(Pirate::parrot_id, small(cast::integer("0")));
    check("L238", &!same.has_changes_to_save());
}

#[tokio::test]
async fn dirty__test_float_zero_to_string_zero_not_marked_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let data = NumericData::new()
        .set(NumericData::temperature, 0.0)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L257", &!data.change().has_changes_to_save());
    for (key, text) in [("L260", "0"), ("L263", "0.0"), ("L266", "0.00")] {
        let same = data
            .clone()
            .change()
            .set(NumericData::temperature, cast::float(text));
        let changes = grouped::map(same.changes().iter().map(|ch| {
            (
                ch.column().name().to_owned(),
                (
                    ch.was(NumericData::temperature),
                    ch.now(NumericData::temperature),
                ),
            )
        }));
        check(key, &changes);
    }
}

#[tokio::test]
async fn dirty__test_zero_to_blank_marked_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = Pirate::new()
        .set(Pirate::catchphrase, "Yarrrr, me hearties".to_owned())
        .set(Pirate::parrot_id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let find = || Pirate::find_by(Pirate::catchphrase.eq("Yarrrr, me hearties".to_owned())).on(&tx);
    // From 1 to ''.
    let pirate = find().await.unwrap().unwrap();
    let change = pirate
        .change()
        .set(Pirate::parrot_id, small(cast::integer("")));
    check("L278", &change.will_save_change_to(Pirate::parrot_id));
    check("L279", &change.attribute_change(Pirate::parrot_id));
    change.update().on(&tx).await.unwrap();
    // From nil to 0.
    let pirate = find().await.unwrap().unwrap();
    let change = pirate
        .change()
        .set(Pirate::parrot_id, small(cast::integer("0")));
    check("L285", &change.will_save_change_to(Pirate::parrot_id));
    check("L286", &change.attribute_change(Pirate::parrot_id));
    change.update().on(&tx).await.unwrap();
    // From 0 to ''.
    let pirate = find().await.unwrap().unwrap();
    let change = pirate
        .change()
        .set(Pirate::parrot_id, small(cast::integer("")));
    check("L292", &change.will_save_change_to(Pirate::parrot_id));
    check("L293", &change.attribute_change(Pirate::parrot_id));
    let _ = made;
}

#[tokio::test]
async fn dirty__test_attribute_should_be_compared_with_type_cast() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.new`: `approved` holds the table's default, true.
    let topic = Topic::new().unsaved(&tx).await.unwrap();
    let approved_changed =
        |t: &Unsaved<Topic>| t.changed().iter().any(|column| column.name() == "approved");
    check("L342", &(topic.get(Topic::approved) == Some(true)));
    check("L343", &!approved_changed(&topic));
    // `topic.attributes = { approved: 1 }`: a web form's `1` is true, which is what it already is.
    let topic = Topic::new()
        .set(Topic::approved, cast::boolean("1"))
        .unsaved(&tx)
        .await
        .unwrap();
    check("L349", &(topic.get(Topic::approved) == Some(true)));
    check("L350", &!approved_changed(&topic));
}

#[tokio::test]
async fn dirty__test_string_attribute_should_compare_with_typecast_symbol_after_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `catchphrase: :foo`: a symbol is the string `foo`.
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "foo".to_owned())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let pirate = pirate
        .change()
        .set(Pirate::catchphrase, "foo".to_owned())
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L357",
        &!pirate.change().will_save_change_to(Pirate::catchphrase),
    );
}

#[tokio::test]
async fn dirty__test_datetime_attribute_doesnt_change_if_zone_is_modified_in_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let paris = Zone::named("Europe/Paris").unwrap();
    let tokyo = Zone::named("Asia/Tokyo").unwrap();
    let at = chrono::NaiveDate::from_ymd_opt(2014, 1, 1)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let _ = &paris;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "rrrr".to_owned())
        .set(Pirate::created_on, at)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `created_on.in_time_zone("Tokyo").to_s` is the same instant written in Tokyo's offset.
    let written = tokyo
        .local(at.and_utc())
        .format("%Y-%m-%d %H:%M:%S %z")
        .to_string();
    let reparsed = tokyo.parse(&written).unwrap().naive_utc();
    let change = pirate.change().set(Pirate::created_on, reparsed);
    check("L639", &!change.will_save_change_to(Pirate::created_on));
}
