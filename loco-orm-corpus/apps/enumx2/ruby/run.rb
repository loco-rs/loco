# enumx2, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [S01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Post < ActiveRecord::Base
  enum :state, { draft: 0, published: 1, archived: 2 }, default: :draft
  enum :kind, { article: "article", note: "note", memo: "memo" }
  enum :level, { low: 0, high: 1 }, prefix: true
  enum :tier, { free: 0, paid: 1 }, suffix: true
  enum :stage, { early: 0, late: 1 }, prefix: :phase
  enum :grade, { gold: 0, silver: 1 }, suffix: :medal
  enum :visibility, { pub: 0, priv: 1 }, scopes: false, instance_methods: false
  enum :review, { pending: 0, ok: 1, bad: 2 }, validate: true, default: :pending
  enum :mood, { happy: "happy", sad: "sad", calm: "calm" }

  before_save { LOG << "bs:#{state.inspect}:#{state_changed?}:#{mood_changed?}" }
  after_save { LOG << "as:#{saved_change_to_state.inspect}" }
end

LOG = []
def log! = LOG.dup.tap { LOG.clear }

def rows(sql) = Post.connection.select_rows(sql)
def titles(rel) = rel.order(:id).pluck(:title)
def invalid_enum = { "error" => "validation:invalid_enum" }

STEPS = {}

# X01 dirty tracking before the save: labels, not integers, in every reader.
STEPS["X01"] = lambda do
  p1 = Post.find(1)
  p1.state = :published
  p1.kind = "note"
  p1.mood = :sad
  out = { changed: p1.changed.sort, state_changed: p1.state_changed?, state_was: p1.state_was, state_change: p1.state_change,
          will_save: p1.will_save_change_to_state?,
          from_to: [p1.state_changed?(from: "draft", to: "published"), p1.state_changed?(from: "archived"), p1.state_changed?(to: "archived")],
          changes: p1.changes.slice("state", "kind", "mood") }
  p1.restore_state!
  out.merge(restored: [p1.state, p1.changed.sort])
end

# X02 after the save: saved changes, previous values, the callbacks that read them.
STEPS["X02"] = lambda do
  LOG.clear
  p1 = Post.find(1)
  p1.update!(state: :archived, mood: :calm)
  l1 = log!
  { saved: p1.saved_changes.slice("state", "mood"), change: p1.saved_change_to_state, was: p1.state_previously_was,
    to: p1.saved_change_to_state?(to: "archived"), from: p1.saved_change_to_state?(from: "published"), log: l1 }
end

# X03 assigning what the column already holds is not a change, in whatever spelling.
STEPS["X03"] = lambda do
  p1 = Post.find(2)
  p1.state = "published"
  a = p1.changed?
  p1.state = :published
  b = p1.changed?
  p1.state = 1
  c = p1.changed?
  p1.state = :draft
  d = [p1.changed?, p1.state_was, p1.state]
  { same: [a, b, c], different: d }
end

# X04 in_order_of over an enum column keeps the rows named, in the order named.
STEPS["X04"] = lambda do
  { two: Post.in_order_of(:state, %i[archived draft]).pluck(:title),
    three: Post.in_order_of(:state, %w[published archived draft]).order(:id).pluck(:title),
    kind: Post.in_order_of(:kind, [:note, :article]).pluck(:title) }
end

# X05 find_or_create_by and create_with take labels.
STEPS["X05"] = lambda do
  a = Post.find_or_create_by(title: "alpha", state: :archived)
  b = Post.find_or_create_by(title: "fresh1", state: :published)
  c = Post.create_with(kind: :memo, state: :archived).find_or_create_by(title: "fresh2")
  d = Post.find_or_create_by(title: "fresh1", state: :published)
  { a: [a.persisted?, a.id], b: [b.state, b.kind], c: [c.state, c.kind], same: d.id == b.id }
end

# X06 where.not, or, and chained scopes over several enum columns.
STEPS["X06"] = lambda do
  { not_in: titles(Post.where.not(state: %i[draft archived])),
    or: titles(Post.draft.or(Post.archived)),
    chain: titles(Post.published.where(kind: :note)),
    not_scopes: titles(Post.not_draft.not_archived),
    excluding: titles(Post.published.excluding(Post.find(2))),
    nil_or: titles(Post.where(state: [:draft, nil])) }
end

# X07 insert_all and upsert_all take labels as well as integers. (A hash holds only what it names: the attribute default
# `review: :pending` is named here because Loco's `Post::new()` shape starts with it.)
STEPS["X07"] = lambda do
  Post.insert_all([{ title: "ia1", state: "published", kind: "memo", mood: nil, review: "pending" }, { title: "ia2", state: 2, kind: "note", mood: "sad", review: "pending" }])
  Post.upsert_all([{ id: 1, title: "alpha", state: "draft", kind: "article", mood: "happy" }])
  { rows: rows("select title, state, kind, cast(mood as text) from posts where title in ('ia1','ia2','alpha') order by title") }
end

# X08 the mapping of an enum: keys, values, lookups both ways.
STEPS["X08"] = lambda do
  { keys: Post.states.keys, values: Post.states.values, draft: Post.states["draft"], key: Post.states.key(2), invert: Post.states.invert,
    kinds: Post.kinds.keys, mood: Post.moods.to_a }
end

# X09 grouping, having and ordering by an enum column.
STEPS["X09"] = lambda do
  { grouped: Post.group(:state).count.sort_by { |k, _| k.to_s }.to_h,
    having: Post.group(:state).having("count(*) > 1").count.sort_by { |k, _| k.to_s }.to_h,
    kinds: Post.group(:kind).count.transform_keys(&:to_s).sort.to_h,
    ordered: Post.where.not(state: nil).order(:state, :id).pluck(:title) }
end

# X10 an explicit nil is stored as NULL, the default only fills what was not given.
STEPS["X10"] = lambda do
  a = Post.create!(title: "x10a")
  b = Post.create!(title: "x10b", state: nil)
  c = Post.new(state: nil)
  { a: a.state, b: b.state, c: c.state, stored: rows("select title, state from posts where title like 'x10%' order by title") }
end

# X11 finders and counts by label.
STEPS["X11"] = lambda do
  { find_by: Post.find_by(state: :published)&.title, exists: [Post.exists?(state: "archived"), Post.exists?(state: :nope_not_checked)],
    count: [Post.where(state: :published).count, Post.count(:state), Post.where(state: nil).count],
    ids: Post.where(state: 1).order(:id).ids, first_or_init: Post.where(state: :archived).first_or_initialize(title: "never").state }
end

# X12 the callbacks see labels, and the dirty flags of the save in progress.
STEPS["X12"] = lambda do
  LOG.clear
  p1 = Post.find(3)
  p1.update!(state: :published)
  p1.update!(state: :published)
  p1.update!(mood: :happy)
  { log: log! }
end

# X13 update_columns and update_attribute skip what they skip; toggled labels read back.
STEPS["X13"] = lambda do
  LOG.clear
  p1 = Post.find(4)
  p1.update_columns(state: :archived)
  l1 = log!
  p1.update_attribute(:state, :draft)
  l2 = log!
  p1.update_columns(state: 2)
  { columns: l1, attribute: l2, now: Post.find(4).state }
end

# X14 distinct and pluck of two enum columns.
STEPS["X14"] = lambda do
  pairs = Post.distinct.pluck(:state, :kind).sort_by { |a, b| [a.nil? ? -1 : Post.states[a], b.to_s] }
  { pairs: pairs.map { |a| a.map(&:to_s) }, moods: Post.distinct.pluck(:mood).map(&:to_s).sort,
    max: [Post.maximum(:state), Post.minimum(:state)] }
end

# X15 a scope builds with its label, a negative scope does not.
STEPS["X15"] = lambda do
  a = Post.published.new
  b = Post.not_published.new
  c = Post.published.create!(title: "x15")
  d = Post.archived.where(kind: :note).new(title: "x15b")
  { a: [a.state, a.kind], b: [b.state], c: [c.state, c.title], d: [d.state, d.kind] }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
