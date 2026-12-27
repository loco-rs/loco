use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item28")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item27_id: i32,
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
    #[sea_orm(belongs_to = "super::item27::Entity", from = "Column::Item27Id", to = "super::item27::Column::Id")]
    Item27,
    #[sea_orm(has_many = "super::item29::Entity")]
    Item29,
}

impl Related<super::item27::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item27.def()
    }
}
impl Related<super::item29::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item29.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
