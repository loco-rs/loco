use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item16")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item15_id: i32,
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
    #[sea_orm(belongs_to = "super::item15::Entity", from = "Column::Item15Id", to = "super::item15::Column::Id")]
    Item15,
    #[sea_orm(has_many = "super::item17::Entity")]
    Item17,
}

impl Related<super::item15::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item15.def()
    }
}
impl Related<super::item17::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item17.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
