use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item01")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item00_id: i32,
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
    #[sea_orm(belongs_to = "super::item00::Entity", from = "Column::Item00Id", to = "super::item00::Column::Id")]
    Item00,
    #[sea_orm(has_many = "super::item02::Entity")]
    Item02,
}

impl Related<super::item00::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item00.def()
    }
}
impl Related<super::item02::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item02.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
