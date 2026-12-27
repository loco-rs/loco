use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item25")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item24_id: i32,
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
    #[sea_orm(belongs_to = "super::item24::Entity", from = "Column::Item24Id", to = "super::item24::Column::Id")]
    Item24,
    #[sea_orm(has_many = "super::item26::Entity")]
    Item26,
}

impl Related<super::item24::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item24.def()
    }
}
impl Related<super::item26::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item26.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
