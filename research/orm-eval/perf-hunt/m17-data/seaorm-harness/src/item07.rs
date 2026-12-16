use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item07")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item06_id: i32,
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
    #[sea_orm(belongs_to = "super::item06::Entity", from = "Column::Item06Id", to = "super::item06::Column::Id")]
    Item06,
    #[sea_orm(has_many = "super::item08::Entity")]
    Item08,
}

impl Related<super::item06::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item06.def()
    }
}
impl Related<super::item08::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item08.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
