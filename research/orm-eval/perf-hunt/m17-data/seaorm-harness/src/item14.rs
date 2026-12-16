use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item14")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item13_id: i32,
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
    #[sea_orm(belongs_to = "super::item13::Entity", from = "Column::Item13Id", to = "super::item13::Column::Id")]
    Item13,
    #[sea_orm(has_many = "super::item15::Entity")]
    Item15,
}

impl Related<super::item13::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item13.def()
    }
}
impl Related<super::item15::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item15.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
