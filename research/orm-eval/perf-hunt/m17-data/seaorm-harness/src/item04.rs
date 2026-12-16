use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item04")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item03_id: i32,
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
    #[sea_orm(belongs_to = "super::item03::Entity", from = "Column::Item03Id", to = "super::item03::Column::Id")]
    Item03,
    #[sea_orm(has_many = "super::item05::Entity")]
    Item05,
}

impl Related<super::item03::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item03.def()
    }
}
impl Related<super::item05::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item05.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
