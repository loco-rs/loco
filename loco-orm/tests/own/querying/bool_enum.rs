//! `enum :status, { enabled: true, disabled: false }`: an enum over a boolean column.
use loco_orm::fixtures::Fixtures;
use loco_orm::raw;

use super::*;

#[db_enum(bool, on(Lamp::power))]
pub enum Power {
    #[stored(true)]
    Enabled,
    #[stored(false)]
    Disabled,
}

const fn lit() -> Power {
    Power::Enabled
}

#[model(table_name = "lamps")]
pub struct Lamp {
    pub id: Id<Lamp>,
    #[column(initial = lit)]
    pub power: Power,
    pub spare: Option<Power>,
}

#[tokio::test]
async fn an_enum_over_a_boolean_column() {
    for options in targets("own_qb_lamps").await {
        let db = Db::connect_with(options).await.unwrap();
        let key = match db.dialect() {
            Dialect::Postgres => "bigserial PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        run(
            &db,
            &format!("CREATE TABLE lamps (id {key}, power boolean NOT NULL, spare boolean)"),
        )
        .await;

        let on = Lamp::new().create().on(&db).await.unwrap();
        assert!(on.is_enabled() && on.spare.is_none());
        let off = Lamp::new()
            .set(Lamp::power, Power::Disabled)
            .set(Lamp::spare, Power::Enabled);
        let off = off.create().on(&db).await.unwrap();
        let stored = "SELECT power, spare FROM lamps WHERE id = 2";
        let stored = raw::query::<(bool, bool)>(stored)
            .one()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(stored, (false, true));

        assert_eq!(Lamp::find(off.id).on(&db).await.unwrap(), off);
        assert_eq!(
            Lamp::disabled().all().on(&db).await.unwrap(),
            std::slice::from_ref(&off)
        );
        assert_eq!(Lamp::not_disabled().all().on(&db).await.unwrap(), [on]);
        let spare = Lamp::filter(Lamp::spare.eq(Power::Enabled))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(spare, std::slice::from_ref(&off));
        assert!(off.set_enabled().on(&db).await.unwrap().is_enabled());

        let names = [("enabled", Power::Enabled), ("disabled", Power::Disabled)];
        let set = Fixtures::new()
            .table::<Lamp>("a:\n  power: disabled\n")
            .unwrap()
            .enum_names_bool(Lamp::power, &names);
        set.load().on(&db).await.unwrap();
        assert_eq!(Lamp::disabled().count().on(&db).await.unwrap(), 1);
        db.close().await;
    }
    assert_eq!(Power::from_label("disabled"), Some(Power::Disabled));
    assert_eq!(Power::from_bool(true), Some(Power::Enabled));
    assert_eq!(Power::LABELS, ["enabled", "disabled"]);
}

#[db_enum(int)]
pub enum Size {
    #[label("9223372036854775808")]
    Large = 0,
    Small = 1,
}

/// `#[label]` names the key of an integer enum too, and the key may be a text that is no Rust name.
#[test]
fn an_integer_enum_has_labels() {
    use loco_orm::__private::{DbIntEnum, EnumLabels};
    assert_eq!(Size::LABELS, ["9223372036854775808", "small"]);
    assert_eq!(Size::from_label("9223372036854775808"), Some(Size::Large));
    assert_eq!(Size::from_label("large"), None);
    assert_eq!(Size::Large.as_int(), 0);
}
