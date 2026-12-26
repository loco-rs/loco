use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item24")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item23_id: i32,
    pub hub_id: i32,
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
    #[sea_orm(belongs_to = "super::item23::Entity", from = "Column::Item23Id", to = "super::item23::Column::Id")]
    Item23,
    #[sea_orm(has_many = "super::item25::Entity")]
    Item25,
    #[sea_orm(belongs_to = "super::item00::Entity", from = "Column::HubId", to = "super::item00::Column::Id")]
    Item00,
}

impl Related<super::item23::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item23.def()
    }
}
impl Related<super::item25::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item25.def()
    }
}
impl Related<super::item00::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item00.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
