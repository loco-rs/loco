use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item06")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item05_id: i32,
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
    #[sea_orm(belongs_to = "super::item05::Entity", from = "Column::Item05Id", to = "super::item05::Column::Id")]
    Item05,
    #[sea_orm(has_many = "super::item07::Entity")]
    Item07,
    #[sea_orm(belongs_to = "super::item00::Entity", from = "Column::HubId", to = "super::item00::Column::Id")]
    Item00,
}

impl Related<super::item05::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item05.def()
    }
}
impl Related<super::item07::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item07.def()
    }
}
impl Related<super::item00::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item00.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
