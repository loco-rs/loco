use loco_orm::prelude::*;
use loco_orm::Key;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub color: Option<String>,
}

#[model(table_name = "members")]
pub struct Member {
    pub id: Id<Member>,
    pub settings: Json<Settings>,
}

#[model(table_name = "groups")]
pub struct Group {
    pub id: Id<Group>,
    pub name: String,
}

fn another_models_key(group: Group) {
    let color: Key<Member, Settings, Option<String>> =
        Key::new(Member::settings, |s| s.color.clone());
    // A key of a member's document is not a key of a group's changeset.
    let _ = group.change().will_save_change_to_key(color);
}

fn main() {}
