use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item22")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item21_id: i32,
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
    #[sea_orm(belongs_to = "super::item21::Entity", from = "Column::Item21Id", to = "super::item21::Column::Id")]
    Item21,
    #[sea_orm(has_many = "super::item23::Entity")]
    Item23,
}

impl Related<super::item21::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item21.def()
    }
}
impl Related<super::item23::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item23.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
