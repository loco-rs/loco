# Guild, ActiveRecord side (D1841). `ruby run.rb <db> [G01 ..]` prints one {"step","value"} line per step.
# Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)

class Guild < ActiveRecord::Base
  has_many :members, inverse_of: :guild
  has_many :quests, inverse_of: :guild
  has_many :veterans, -> { where(rank: 3..).order(:id) }, class_name: "Member"
  has_many :open_quests, -> { where(status: "open").order(:title) }, class_name: "Quest"
  has_many :assignments, through: :members
  has_many :quests_worked, through: :assignments, source: :quest
  has_many :skills, through: :members
end
class Member < ActiveRecord::Base
  belongs_to :guild, inverse_of: :members
  belongs_to :mentor, class_name: "Member", optional: true
  has_many :apprentices, class_name: "Member", foreign_key: :mentor_id
  has_and_belongs_to_many :skills, join_table: "members_skills"
  has_many :assignments
  has_many :quests, through: :assignments
  has_one :badge, dependent: :destroy
  has_one :crest, through: :badge
  has_many :apprentice_skills, through: :apprentices, source: :skills
end
class Skill < ActiveRecord::Base
  has_and_belongs_to_many :members, join_table: "members_skills"
end
class Quest < ActiveRecord::Base
  belongs_to :guild
  has_many :assignments
  has_many :members, through: :assignments
end
class Assignment < ActiveRecord::Base
  belongs_to :member
  belongs_to :quest
end
class Badge < ActiveRecord::Base
  belongs_to :member
  has_one :crest, dependent: :destroy
end
class Crest < ActiveRecord::Base
  belongs_to :badge
end

def names(rel, col = :name) = rel.order(:id).pluck(col)
def join_rows = ActiveRecord::Base.connection.select_value("SELECT COUNT(*) FROM members_skills").to_i
def skill_ids(m) = m.skills.reload.pluck(:id).sort

STEPS = {}

# G01 habtm reads: both directions, preload, ids, per-skill counts through a left join.
STEPS["G01"] = lambda do
  m1 = Member.find(1)
  all = Member.includes(:skills).order(:id).map { |m| [m.name, m.skills.map(&:name).sort] }
  per = Skill.left_joins(:members).group("skills.name").order("skills.name").pluck("skills.name", Arel.sql("COUNT(members.id)"))
  { m1: m1.skills.order(:name).pluck(:name), alchemists: Skill.find(3).members.order(:name).pluck(:name),
    all: all, ids: m1.skill_ids.sort, per_skill: per }
end

# G02 has_one and has_one through: preload, missing, associated.
STEPS["G02"] = lambda do
  rows = Member.includes(:badge, :crest).order(:id).map { |m| [m.name, m.badge&.title, m.crest&.motto] }
  { rows: rows, no_badge: names(Member.where.missing(:badge)), no_crest: names(Member.where.missing(:crest)),
    with_crest: names(Member.where.associated(:crest)) }
end

# G03 has_many through three hops.
STEPS["G03"] = lambda do
  per = Guild.order(:id).map do |g|
    worked = g.quests_worked.order("quests.id").pluck(:title)
    [g.name, g.assignments.count, worked, g.quests_worked.distinct.count, g.quests.count]
  end
  { per_guild: per, hours: Guild.find(1).assignments.sum(:hours) }
end

# G04 nested preload through associations.
STEPS["G04"] = lambda do
  gs = Guild.includes(:quests_worked).order(:id).map { |g| [g.name, g.quests_worked.map(&:title).sort] }
  nested = Guild.includes(members: :skills).order(:id).map { |g| [g.name, g.members.sort_by(&:id).map { |m| m.skills.size }] }
  qs = Quest.includes(:members).order(:id).map { |q| [q.title, q.members.map(&:name).sort] }
  { quests_worked: gs, skill_counts: nested, members_of_quest: qs }
end

# G05 self-referential belongs_to / has_many.
STEPS["G05"] = lambda do
  dara = Member.find(4)
  { mentor: dara.mentor.name, grand: dara.mentor.mentor.name, great: dara.mentor.mentor.mentor&.name,
    apprentices_of_1: names(Member.find(1).apprentices), apprentices_of_2: names(Member.find(2).apprentices),
    roots: names(Member.where(mentor_id: nil)), leaves: names(Member.where.missing(:apprentices)),
    mentors: Member.where.associated(:apprentices).distinct.order(:name).pluck(:name),
    tree: Member.includes(:mentor, :apprentices).order(:id).map { |m| [m.name, m.mentor&.name, m.apprentices.map(&:name).sort] } }
end

# G06 through a habtm and through a self-reference.
STEPS["G06"] = lambda do
  m1 = Member.find(1)
  e = Member.find(5)
  { apprentice_skills: m1.apprentice_skills.order("skills.id").pluck(:name),
    distinct: m1.apprentice_skills.distinct.order("skills.name").pluck(:name),
    elio: e.apprentice_skills.order("skills.id").pluck(:name),
    guild_skills: Guild.find(2).skills.distinct.order("skills.name").pluck(:name),
    guild1_count: Guild.find(1).skills.count,
    preload: Member.includes(:apprentice_skills).order(:id).map { |m| [m.name, m.apprentice_skills.map(&:name).sort] } }
end

# G07 scoped associations.
STEPS["G07"] = lambda do
  g = Guild.find(1)
  { veterans: g.veterans.pluck(:name), open: g.open_quests.pluck(:title), vcount: g.veterans.count,
    narrowed: g.veterans.where(rank: ..3).pluck(:name),
    preload: Guild.includes(:veterans, :open_quests).order(:id).map { |x| [x.name, x.veterans.map(&:name), x.open_quests.map(&:title)] },
    joined: Guild.joins(:veterans).group("guilds.name").order("guilds.name").pluck("guilds.name", Arel.sql("COUNT(*)")),
    open_joined: Guild.joins(:open_quests).distinct.order(:name).pluck(:name) }
end

# G08 inverse_of: a loaded child carries its parent.
STEPS["G08"] = lambda do
  gs = Guild.includes(:members).order(:id).to_a
  { loaded: gs.all? { |g| g.members.all? { |m| m.association(:guild).loaded? } },
    names: gs.map { |g| g.members.map { |m| m.guild.name }.uniq },
    same: gs.all? { |g| g.members.all? { |m| m.guild.equal?(g) } } }
end

# G09 exists, empty and size over associations; missing.
STEPS["G09"] = lambda do
  m = Member.find(9)
  e = Member.find(1)
  { empty: m.skills.empty?, size: e.skills.size, exists: e.skills.exists?(name: "runes"),
    none: m.skills.exists?, no_members: names(Guild.where.missing(:members)), no_assignments: names(Quest.where.missing(:assignments), :title),
    unused: names(Skill.where.missing(:members)), g1_members: Guild.find(1).members.size,
    rank5: Guild.find(1).members.exists?(rank: 5), rank6: Guild.find(1).members.exists?(rank: 6) }
end

# G10 aggregates across joined associations.
STEPS["G10"] = lambda do
  hours = Quest.joins(:assignments).group("quests.title").order("quests.title").pluck("quests.title", Arel.sql("SUM(assignments.hours)"))
  workers = Quest.joins(:members).group("quests.title").order("quests.title").pluck("quests.title", Arel.sql("COUNT(DISTINCT members.id)"))
  by_guild = Guild.joins(:members).group("guilds.name").order("guilds.name").pluck("guilds.name", Arel.sql("AVG(members.rank)")).map { |n, a| [n, format("%.2f", a.to_d.round(2))] }
  { hours: hours, workers: workers, avg_rank: by_guild,
    cross: Guild.joins(:quests_worked).where(quests: { status: "open" }).distinct.order(:name).pluck(:name) }
end

# G11 filter through a join chain.
STEPS["G11"] = lambda do
  { open_work: Guild.joins(:quests_worked).where(quests: { status: "open" }).distinct.order(:name).pluck(:name),
    smith_guilds: Guild.joins(members: :skills).where(skills: { name: "smithing" }).distinct.order(:name).pluck(:name),
    crest_members: Member.joins(:crest).order(:id).pluck(:name),
    left_crest: Member.left_joins(:crest).where(crests: { id: nil }).order(:id).pluck(:name),
    dragon_slayers: Member.joins(:quests).where(quests: { title: "Dragon" }).order(:id).pluck(:name) }
end

# G12 find through an association; not_found outside it.
STEPS["G12"] = lambda do
  g = Guild.find(1)
  other = begin
    g.members.find(5).name
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  { own: g.members.find(2).name, other: other, via_quest: Member.find(1).quests.find(1).title,
    outside: (Member.find(1).quests.find(3) rescue "not_found") }
end

# G13 habtm writers: <<, delete, assignment, ids=.
STEPS["G13"] = lambda do
  m = Member.find(9)
  out = {}
  m.skills << Skill.find(1)
  m.skills << Skill.find(2)
  out[:pushed] = skill_ids(m)
  m.skills.delete(Skill.find(2))
  out[:deleted] = skill_ids(m)
  m.skills = [Skill.find(3), Skill.find(5)]
  out[:replaced] = skill_ids(m)
  m.skill_ids = [1, 4]
  out[:set_ids] = skill_ids(m)
  m.skills.concat(Skill.find(6), Skill.find(2))
  out[:concat] = skill_ids(m)
  m.skills.delete(Skill.find(6), Skill.find(2))
  out[:delete_two] = skill_ids(m)
  out[:join_rows] = join_rows
  out[:skill4] = Skill.find(4).members.order(:id).pluck(:id)
  out
end

# G14 destroying a record removes its habtm join rows.
STEPS["G14"] = lambda do
  t = Member.create!(guild_id: 3, name: "Temp", rank: 1)
  t.skills << Skill.find(1)
  t.skills << Skill.find(6)
  before = join_rows
  t.destroy
  { before: before, after: join_rows, gone: Member.where(name: "Temp").exists?, falconry: Skill.find(6).members.count }
end

# G15 has_one replace with dependent destroy, and destroy of the owner.
STEPS["G15"] = lambda do
  m = Member.create!(guild_id: 3, name: "Nova", rank: 2)
  b = m.create_badge(title: "Tin")
  b.create_crest(motto: "Dust")
  before = [Badge.count, Crest.count]
  m.badge = Badge.new(title: "Tungsten")
  mid = [Badge.count, Crest.count, m.reload.badge.title, m.crest]
  m.destroy
  { before: before, mid: mid, after: [Badge.count, Crest.count], gone: Member.where(name: "Nova").exists? }
end

# G16 has_many through writers.
STEPS["G16"] = lambda do
  m = Member.find(9)
  q = Quest.find(5)
  m.quests << q
  m.quests << Quest.find(6)
  rows = Assignment.where(member_id: 9).order(:quest_id).pluck(:quest_id, :hours)
  m.quests.delete(q)
  after = Assignment.where(member_id: 9).order(:quest_id).pluck(:quest_id)
  m.quest_ids = [1, 2]
  { rows: rows, after_delete: after, set_ids: Assignment.where(member_id: 9).order(:quest_id).pluck(:quest_id),
    quest_ids: m.quest_ids.sort }
end

# G17 a rolled-back transaction leaves habtm and through rows alone.
STEPS["G17"] = lambda do
  m = Member.find(9)
  before = [skill_ids(m), m.quest_ids.sort]
  begin
    ActiveRecord::Base.transaction do
      m.skills = [Skill.find(5)]
      m.quest_ids = [3]
      raise "boom"
    end
  rescue RuntimeError
    nil
  end
  { before: before, after: [skill_ids(Member.find(9)), Member.find(9).quest_ids.sort] }
end

# G18 closing state.
STEPS["G18"] = lambda do
  { members: Member.count, badges: Badge.count, crests: Crest.count, assignments: Assignment.count, joins: join_rows,
    skills_of: Member.order(:id).map { |m| [m.name, m.skills.order(:id).pluck(:id)] } }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
