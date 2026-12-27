use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item13")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item12_id: i32,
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
    #[sea_orm(belongs_to = "super::item12::Entity", from = "Column::Item12Id", to = "super::item12::Column::Id")]
    Item12,
    #[sea_orm(has_many = "super::item14::Entity")]
    Item14,
}

impl Related<super::item12::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item12.def()
    }
}
impl Related<super::item14::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item14.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
