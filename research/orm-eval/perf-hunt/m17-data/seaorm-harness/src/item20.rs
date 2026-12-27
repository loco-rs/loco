use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item20")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item19_id: i32,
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
    #[sea_orm(belongs_to = "super::item19::Entity", from = "Column::Item19Id", to = "super::item19::Column::Id")]
    Item19,
    #[sea_orm(has_many = "super::item21::Entity")]
    Item21,
}

impl Related<super::item19::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item19.def()
    }
}
impl Related<super::item21::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item21.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
