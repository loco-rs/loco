use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "item00")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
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
    #[sea_orm(has_many = "super::item01::Entity")]
    Item01,
    #[sea_orm(has_many = "super::item03::Entity")]
    Item03,
    #[sea_orm(has_many = "super::item06::Entity")]
    Item06,
    #[sea_orm(has_many = "super::item09::Entity")]
    Item09,
    #[sea_orm(has_many = "super::item12::Entity")]
    Item12,
    #[sea_orm(has_many = "super::item15::Entity")]
    Item15,
    #[sea_orm(has_many = "super::item18::Entity")]
    Item18,
    #[sea_orm(has_many = "super::item21::Entity")]
    Item21,
    #[sea_orm(has_many = "super::item24::Entity")]
    Item24,
    #[sea_orm(has_many = "super::item27::Entity")]
    Item27,
}

impl Related<super::item01::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item01.def()
    }
}
impl Related<super::item03::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item03.def()
    }
}
impl Related<super::item06::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item06.def()
    }
}
impl Related<super::item09::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item09.def()
    }
}
impl Related<super::item12::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item12.def()
    }
}
impl Related<super::item15::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item15.def()
    }
}
impl Related<super::item18::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item18.def()
    }
}
impl Related<super::item21::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item21.def()
    }
}
impl Related<super::item24::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item24.def()
    }
}
impl Related<super::item27::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Item27.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
