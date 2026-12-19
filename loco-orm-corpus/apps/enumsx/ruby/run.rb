# enumsx, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [S01 ..]` prints one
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
end

def rows(sql) = Post.connection.select_rows(sql)
def titles(rel) = rel.order(:id).pluck(:title)
def invalid_enum = { "error" => "validation:invalid_enum" }

STEPS = {}

# S01 the attribute default of an integer enum, and what an insert stores.
STEPS["S01"] = lambda do
  fresh = Post.new
  a = Post.create!(title: "s01a")
  b = Post.create!(title: "s01b", state: :published)
  { "new" => fresh.state, "created" => [a.state, b.state],
    "stored" => rows("select title, state from posts where title like 's01%' order by id") }
end

# S02 integer backing: label out, integer in the column; assign by label, by string, by integer.
STEPS["S02"] = lambda do
  p1 = Post.find(1)
  p1.state = :archived
  p1.save!
  p2 = Post.find(2)
  p2.state = "draft"
  p2.save!
  p3 = Post.find(3)
  p3.state = 1
  p3.save!
  { "labels" => Post.where(id: [1, 2, 3]).order(:id).map(&:state),
    "stored" => rows("select id, state from posts where id in (1,2,3) order by id") }
end

# S03 string backing: the label is the stored text; nil stays nil.
STEPS["S03"] = lambda do
  Post.find(3).update!(kind: :memo)
  Post.find(4).update!(kind: nil)
  { "kinds" => Post.order(:id).limit(6).map(&:kind),
    "stored" => rows("select id, kind from posts where id <= 6 order by id") }
end

# S04 scopes and the not_ scopes.
STEPS["S04"] = lambda do
  { "published" => titles(Post.published), "not_published" => titles(Post.not_published),
    "draft" => titles(Post.draft), "not_draft" => titles(Post.not_draft),
    "article" => titles(Post.article), "not_note" => titles(Post.not_note),
    "chain" => titles(Post.not_draft.not_archived) }
end

# S05 predicates and bang setters.
STEPS["S05"] = lambda do
  p = Post.order(:id).find_by!(title: "beta")
  before = [p.draft?, p.published?, p.archived?]
  p.archived!
  after = [p.draft?, p.published?, p.archived?, Post.find(p.id).archived?]
  p.published!
  { "before" => before, "after" => after, "back" => Post.find(p.id).state,
    "kind" => [p.note?, p.article?] }
end

# S06 prefix: true.
STEPS["S06"] = lambda do
  p = Post.order(:id).find_by!(title: "alpha")
  { "high" => titles(Post.level_high), "not_low" => titles(Post.not_level_low),
    "pred" => [p.level_low?, p.level_high?],
    "bang" => (p.level_high!; [Post.find(p.id).level, p.level_high?]) }
end

# S07 suffix: true, custom prefix and custom suffix.
STEPS["S07"] = lambda do
  p = Post.order(:id).find_by!(title: "gamma")
  { "free_tier" => titles(Post.free_tier), "not_paid_tier" => titles(Post.not_paid_tier),
    "phase_late" => titles(Post.phase_late), "not_phase_early" => titles(Post.not_phase_early),
    "silver_medal" => titles(Post.silver_medal), "not_gold_medal" => titles(Post.not_gold_medal),
    "pred" => [p.free_tier?, p.phase_early?, p.gold_medal?],
    "bang" => (p.paid_tier!; p.phase_late!; p.silver_medal!;
               q = Post.find(p.id); [q.tier, q.stage, q.grade]) }
end

# S08 scopes: false and instance_methods: false: the attribute still maps, where works, nothing is generated.
STEPS["S08"] = lambda do
  p = Post.order(:id).find_by!(title: "alpha")
  p.update!(visibility: :priv)
  { "pub" => titles(Post.where(visibility: :pub)), "priv" => titles(Post.where(visibility: :priv)),
    "value" => Post.find(p.id).visibility,
    "stored" => rows("select id, visibility from posts where id <= 6 order by id") }
end

# S09 validate: true: a bad value is a validation error, not an exception; the others raise on assignment.
STEPS["S09"] = lambda do
  bad = Post.new(title: "s09", review: "bogus")
  ok = bad.valid?
  errors = bad.errors.details.flat_map { |attr, ds| ds.map { |d| [attr.to_s, d[:error].to_s] } }
  saved = bad.save
  good = Post.new(title: "s09ok", review: :ok)
  raised = begin
    Post.new(title: "s09x", state: "bogus")
    nil
  rescue ArgumentError
    invalid_enum
  end
  { "valid" => ok, "errors" => errors, "saved" => saved, "raised" => raised,
    "good_valid" => good.valid?, "count" => Post.where(title: %w[s09 s09ok s09x]).count }
end

# S10 where with a symbol, a string, an array, nil, and where.not.
STEPS["S10"] = lambda do
  { "symbol" => titles(Post.where(state: :published)), "string" => titles(Post.where(state: "published")),
    "array" => titles(Post.where(state: [:draft, :archived])), "mixed" => titles(Post.where(state: ["draft", :published])),
    "nil" => titles(Post.where(state: nil)), "kind_nil" => titles(Post.where(kind: nil)),
    "not" => titles(Post.where.not(state: :draft)), "not_array" => titles(Post.where.not(state: [:draft, :published])),
    "kind" => titles(Post.where(kind: [:note, "memo"])), "or_nil" => titles(Post.where(kind: :article).or(Post.where(kind: nil))) }
end

# S11 enum keys in group, pluck, order, distinct.
STEPS["S11"] = lambda do
  { "group" => Post.group(:state).count.sort_by { |k, _| k.to_s }.to_h,
    "group_kind" => Post.group(:kind).count.sort_by { |k, _| k.to_s }.to_h,
    "pluck" => Post.order(:id).limit(6).pluck(:state), "pluck_two" => Post.order(:id).limit(3).pluck(:title, :kind),
    "distinct" => Post.distinct.pluck(:state).sort_by { |k| k.nil? ? -1 : Post.states[k] },
    "order" => Post.where.not(state: nil).order(:state, :id).limit(6).pluck(:title),
    "min" => Post.minimum(:state), "max_level" => Post.maximum(:level) }
end

# S12 a PostgreSQL enum type (a text column with a check on SQLite).
STEPS["S12"] = lambda do
  Post.create!(title: "s12", mood: :calm)
  { "happy" => titles(Post.happy), "not_sad" => titles(Post.not_sad), "calm" => titles(Post.calm),
    "where" => titles(Post.where(mood: [:sad, "calm"])), "nil" => titles(Post.where(mood: nil)),
    "group" => Post.group(:mood).count.sort_by { |k, _| k.to_s }.to_h,
    "stored" => rows("select title, mood from posts where title in ('alpha','s12','delta') order by id") }
end

# S13 update_all and update_columns with labels; a scope's create attributes.
STEPS["S13"] = lambda do
  moved = Post.published.update_all(state: :archived)
  cols = Post.order(:id).find_by!(title: "alpha").update_columns(kind: :note, level: :low)
  built = Post.published.build
  made = Post.not_draft.new
  { "moved" => moved, "cols" => cols, "stored" => rows("select id, state, kind, level from posts where id <= 6 order by id"),
    "built" => built.state, "not_scope_build" => made.state }
end

# S14 an invalid integer in the table: Rails reads it as nil.
STEPS["S14"] = lambda do
  Post.connection.execute("insert into posts (title, state, level) values ('s14', 9, 7)")
  p = Post.order(:id).find_by!(title: "s14")
  { "state" => p.state, "level" => p.level, "stored" => rows("select state, level from posts where title = 's14'") }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 80]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
