use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item19")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item18_id: i32,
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
    #[sea_orm(belongs_to = "super::item18::Entity", from = "Column::Item18Id", to = "super::item18::Column::Id")]
    Item18,
    #[sea_orm(has_many = "super::item20::Entity")]
    Item20,
}

impl Related<super::item18::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item18.def()
    }
}
impl Related<super::item20::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item20.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
