use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item29")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub item28_id: i32,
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
    #[sea_orm(belongs_to = "super::item28::Entity", from = "Column::Item28Id", to = "super::item28::Column::Id")]
    Item28,
}

impl Related<super::item28::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item28.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
