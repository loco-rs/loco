use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item09")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item08_id: i32,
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
    #[sea_orm(belongs_to = "super::item08::Entity", from = "Column::Item08Id", to = "super::item08::Column::Id")]
    Item08,
    #[sea_orm(has_many = "super::item10::Entity")]
    Item10,
    #[sea_orm(belongs_to = "super::item00::Entity", from = "Column::HubId", to = "super::item00::Column::Id")]
    Item00,
}

impl Related<super::item08::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item08.def()
    }
}
impl Related<super::item10::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item10.def()
    }
}
impl Related<super::item00::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item00.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
