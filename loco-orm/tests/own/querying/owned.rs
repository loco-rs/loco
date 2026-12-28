//! The owner of a built record, as Rails' `inverse_of` gives it: `car.bulbs.build.car`, in validations too.
use loco_orm::validate::Validator;
use loco_orm::Error;

use super::*;

#[model(table_name = "own_cars")]
#[has_many(bulbs: Bulb, foreign_key = car_id)]
#[has_one(spare: Bulb, foreign_key = car_id)]
pub struct Car {
    pub id: Id<Car>,
    pub name: String,
    pub dark: bool,
}

#[model(table_name = "own_bulbs", validate = lit)]
#[belongs_to(car: Car)]
pub struct Bulb {
    pub id: Id<Bulb>,
    pub car_id: Option<Id<Car>>,
    pub color: String,
}

fn lit(bulb: &Validator<'_, Bulb>) {
    assert!(bulb.owner::<Shop>().is_none());
    if bulb.owner::<Car>().is_some_and(|car| car.dark) {
        bulb.error(Bulb::color, "is off");
    }
}

#[tokio::test]
async fn a_built_record_knows_its_owner() {
    for options in targets("own_qb_owned").await {
        let db = Db::connect_with(options).await.unwrap();
        let key = match db.dialect() {
            Dialect::Postgres => "bigserial PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        run(
            &db,
            &format!("CREATE TABLE own_cars (id {key}, name text NOT NULL, dark boolean NOT NULL)"),
        )
        .await;
        run(
            &db,
            &format!("CREATE TABLE own_bulbs (id {key}, car_id bigint, color text NOT NULL)"),
        )
        .await;
        let car = |dark| Car::new().set(Car::name, "honda").set(Car::dark, dark);
        let bulb = || Bulb::new().set(Bulb::color, "red");
        let (light, dark) = (
            car(false).create().on(&db).await.unwrap(),
            car(true).create().on(&db).await.unwrap(),
        );

        let built = dark.assoc(Car::bulbs).build(bulb());
        assert_eq!(built.owner::<Car>(), Some(&dark));
        assert!(built.owner::<Shop>().is_none());
        assert!(built.validate().is_err() && built.clone().validate().is_err());
        let one = dark.assoc(Car::spare).build(bulb());
        assert_eq!(one.owner::<Car>(), Some(&dark));
        let refused = |made: Result<Bulb>, how: &str| {
            assert!(
                matches!(
                    made,
                    Err(Error::Validation(_) | Error::HasOneNotSaved { .. })
                ),
                "{how}: {made:?}"
            );
        };
        refused(built.create().on(&db).await, "build, create");
        refused(
            dark.assoc(Car::bulbs).create(bulb()).on(&db).await,
            "has_many create",
        );
        refused(
            dark.assoc(Car::spare).create(bulb()).on(&db).await,
            "has_one create",
        );
        refused(
            dark.assoc(Car::spare).set_new(bulb()).on(&db).await,
            "has_one set_new",
        );

        let mut bulbs = dark.assoc(Car::bulbs).collection();
        assert_eq!(bulbs.build(bulb()).owner::<Car>(), Some(&dark));
        let saved = bulbs.save_built().on(&db).await;
        assert!(matches!(saved, Err(Error::Validation(_))), "{saved:?}");
        assert_eq!(bulbs.built().len(), 1);

        assert!(light.assoc(Car::bulbs).build(bulb()).validate().is_ok());
        let made = light
            .assoc(Car::bulbs)
            .create(bulb())
            .on(&db)
            .await
            .unwrap();
        assert_eq!(made.car_id, Some(light.id));
        light
            .assoc(Car::bulbs)
            .build(bulb())
            .create()
            .on(&db)
            .await
            .unwrap();
        // The owner is no column: the shape goes into a bulk write as before.
        let rows = [light.assoc(Car::bulbs).build(bulb())];
        Bulb::insert_all(rows).run().on(&db).await.unwrap();
        assert_eq!(Bulb::query().count().on(&db).await.unwrap(), 3);
        db.close().await;
    }
}

#[model(table_name = "own_signs")]
#[has_many(notes: SignNote, as = subject)]
pub struct Sign {
    pub id: Id<Sign>,
    pub name: String,
}

#[model(table_name = "own_sign_notes")]
pub struct SignNote {
    pub id: Id<SignNote>,
    #[polymorphic(Sign)]
    pub subject: Subject,
}

#[tokio::test]
async fn a_row_built_for_a_polymorphic_association_knows_its_owner() {
    for options in targets("own_qb_owned_as").await {
        let db = Db::connect_with(options).await.unwrap();
        let key = match db.dialect() {
            Dialect::Postgres => "bigserial PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        run(
            &db,
            &format!("CREATE TABLE own_signs (id {key}, name text NOT NULL)"),
        )
        .await;
        let sign = Sign::new()
            .set(Sign::name, "stop")
            .create()
            .on(&db)
            .await
            .unwrap();
        let built = sign.assoc(Sign::notes).build(SignNote::new());
        assert_eq!(built.owner::<Sign>(), Some(&sign));
        assert!(built.owner::<Car>().is_none());
        db.close().await;
    }
}

#[model(table_name = "own_clubs")]
#[has_many(players: ClubPlayer, foreign_key = club_id)]
pub struct Club {
    pub id: Id<Club>,
    pub name: String,
}

#[model(table_name = "own_club_players")]
#[belongs_to(club: Club)]
#[has_secure_password(algorithm = argon2id, cost = 4)]
pub struct ClubPlayer {
    pub id: Id<ClubPlayer>,
    pub club_id: Option<Id<Club>>,
    #[validate(uniqueness)]
    pub email: String,
}

/// A refused `save_built` keeps the new records with their passwords, and the next one saves them.
#[tokio::test]
async fn built_records_keep_their_passwords() {
    for options in targets("own_qb_passwords").await {
        let db = Db::connect_with(options).await.unwrap();
        let key = match db.dialect() {
            Dialect::Postgres => "bigserial PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        for sql in [
            format!("CREATE TABLE own_clubs (id {key}, name text NOT NULL)"),
            format!(
                "CREATE TABLE own_club_players (id {key}, club_id bigint, email text NOT NULL, \
                 password_digest text NOT NULL)"
            ),
        ] {
            run(&db, &sql).await;
        }
        let new = |email: &str, password: &str| {
            ClubPlayer::new()
                .set(ClubPlayer::email, email)
                .set(ClubPlayer::password, password)
        };
        let taken = new("two@x.io", "taken").create().on(&db).await.unwrap();
        let club = Club::new().set(Club::name, "chess");
        let club = club.create().on(&db).await.unwrap();
        let mut players = club.assoc(Club::players).collection();
        players.build(new("one@x.io", "first"));
        players.build(new("two@x.io", "second"));

        let refused = players.save_built().on(&db).await;
        assert!(matches!(refused, Err(Error::Validation(_))), "{refused:?}");
        assert_eq!(players.built().len(), 2);
        assert_eq!(ClubPlayer::query().count().on(&db).await.unwrap(), 1);

        taken.delete().on(&db).await.unwrap();
        assert_eq!(players.save_built().on(&db).await.unwrap(), 2);
        assert!(players.built().is_empty());
        for (email, password) in [("one@x.io", "first"), ("two@x.io", "second")] {
            let row = ClubPlayer::find_by(ClubPlayer::email.eq(email));
            let row = row.on(&db).await.unwrap().unwrap();
            assert_eq!(row.club_id, Some(club.id));
            assert!(row.authenticate(password), "{email}");
        }
        db.close().await;
    }
}
