//! Guild (D1841): habtm, has_one through, has_many through three hops, inverse_of, self-referential
//! and scoped associations. Migrations and models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateGuild;

impl Change for CreateGuild {
    fn change(&self, s: &mut Schema) {
        s.create_table("guilds", |t| {
            t.id();
            t.string("name").limit(40);
            t.integer("founded");
            t.unique("name");
        });
        s.create_table("members", |t| {
            t.id();
            t.big_integer("guild_id");
            t.big_integer("mentor_id").null();
            t.string("name").limit(40);
            t.integer("rank");
            t.index(&["guild_id"][..]);
            t.index(&["mentor_id"][..]);
            t.foreign_key("guild_id", "guilds", "id");
            t.foreign_key("mentor_id", "members", "id");
        });
        s.create_table("skills", |t| {
            t.id();
            t.string("name").limit(30);
            t.integer("tier");
            t.unique("name");
        });
        s.create_join_table("members", "skills", |t| {
            t.index(["skill_id", "member_id"]);
        });
        s.create_table("quests", |t| {
            t.id();
            t.big_integer("guild_id");
            t.string("title").limit(40);
            t.integer("reward");
            t.string("status").limit(8);
            t.index(&["guild_id"][..]);
            t.foreign_key("guild_id", "guilds", "id");
        });
        s.create_table("assignments", |t| {
            t.id();
            t.big_integer("member_id");
            t.big_integer("quest_id");
            t.integer("hours").default(0);
            t.index(&["member_id"][..]);
            t.index(&["quest_id"][..]);
            t.foreign_key("member_id", "members", "id");
            t.foreign_key("quest_id", "quests", "id");
        });
        s.create_table("badges", |t| {
            t.id();
            t.big_integer("member_id");
            t.string("title").limit(20);
            t.unique("member_id");
            t.foreign_key("member_id", "members", "id");
        });
        s.create_table("crests", |t| {
            t.id();
            t.big_integer("badge_id");
            t.string("motto").limit(40);
            t.unique("badge_id");
            t.foreign_key("badge_id", "badges", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000041, "create_guild", CreateGuild),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(members: Member, inverse_of = guild)]
#[has_many(quests: Quest, inverse_of = guild)]
#[has_many(veterans: Member, foreign_key = guild_id, scope = |q| q.filter(Member::rank.ge(3)).order_by(Member::id))]
#[has_many(open_quests: Quest, foreign_key = guild_id, scope = |q| q.filter(Quest::status.eq("open")).order_by(Quest::title))]
#[has_many(assignments: Assignment, through = members, source = assignments)]
#[has_many(quests_worked: Quest, through = assignments, source = quest)]
#[has_many(skills: Skill, through = members, source = skills)]
pub struct Guild {
    pub id: Id<Guild>,
    pub name: String,
    pub founded: i32,
}

#[model]
#[belongs_to(guild: Guild, inverse_of = members)]
#[belongs_to(mentor: Member, foreign_key = mentor_id)]
#[has_many(apprentices: Member, foreign_key = mentor_id)]
#[has_and_belongs_to_many(skills: Skill, join_table = "members_skills")]
#[has_many(assignments: Assignment)]
#[has_many(quests: Quest, through = assignments, source = quest)]
#[has_one(badge: Badge, dependent = delete)]
#[has_one(crest: Crest, through = badge)]
#[has_many(apprentice_skills: Skill, through = apprentices, source = skills)]
pub struct Member {
    pub id: Id<Member>,
    pub guild_id: Id<Guild>,
    pub mentor_id: Option<Id<Member>>,
    pub name: String,
    pub rank: i32,
}

#[model]
#[has_and_belongs_to_many(members: Member, join_table = "members_skills")]
pub struct Skill {
    pub id: Id<Skill>,
    pub name: String,
    pub tier: i32,
}

#[model]
#[belongs_to(guild: Guild)]
#[has_many(assignments: Assignment)]
#[has_many(members: Member, through = assignments, source = member)]
pub struct Quest {
    pub id: Id<Quest>,
    pub guild_id: Id<Guild>,
    pub title: String,
    pub reward: i32,
    pub status: String,
}

#[model]
#[belongs_to(member: Member)]
#[belongs_to(quest: Quest)]
pub struct Assignment {
    pub id: Id<Assignment>,
    pub member_id: Id<Member>,
    pub quest_id: Id<Quest>,
    #[column(default)]
    pub hours: i32,
}

#[model]
#[belongs_to(member: Member)]
#[has_one(crest: Crest, dependent = delete)]
pub struct Badge {
    pub id: Id<Badge>,
    pub member_id: Id<Member>,
    pub title: String,
}

#[model]
#[belongs_to(badge: Badge)]
pub struct Crest {
    pub id: Id<Crest>,
    pub badge_id: Id<Badge>,
    pub motto: String,
}
