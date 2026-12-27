use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item10")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item09_id: i32,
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
    #[sea_orm(belongs_to = "super::item09::Entity", from = "Column::Item09Id", to = "super::item09::Column::Id")]
    Item09,
    #[sea_orm(has_many = "super::item11::Entity")]
    Item11,
}

impl Related<super::item09::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item09.def()
    }
}
impl Related<super::item11::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item11.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
