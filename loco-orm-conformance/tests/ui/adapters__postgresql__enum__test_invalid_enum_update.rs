// postgresql/enum_test.rb:70 `enum.current_mood = "angry"` raises `ArgumentError` for a value the
// enum type does not have. The changeset setter takes the enum, whose variants are closed: a string
// is not one.

use loco_orm::prelude::*;

#[db_enum]
pub enum Mood {
    #[stored("sad")]
    Sad,
    #[stored("happy")]
    Happy,
}

#[model(table_name = "postgresql_enums")]
pub struct PostgresqlEnum {
    pub id: Id<PostgresqlEnum>,
    pub current_mood: Option<Mood>,
}

async fn update(record: PostgresqlEnum, db: &Db) -> Result<PostgresqlEnum> {
    record.change().set(PostgresqlEnum::current_mood, "angry").update().on(db).await
}

fn main() {}
// probe-expects: E0277
