use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item05")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item04_id: i32,
    pub name: String,
    pub slug: String,
    pub body: Option<String>,
    pub hits: i32,
    pub active: bool,
    pub score: f64,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(belongs_to = "super::item04::Entity", from = "Column::Item04Id", to = "super::item04::Column::Id")]
    Item04,
    #[sea_orm(has_many = "super::item06::Entity")]
    Item06,
}

impl Related<super::item04::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item04.def()
    }
}
impl Related<super::item06::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item06.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
