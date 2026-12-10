# Touch, ActiveRecord side (XF, D1874). `ruby run.rb <sqlite-path|pg-url> [TC01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

unless DIALECT == :postgres
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

BASE = Time.utc(2026, 12, 10, 12, 0, 0)
$offset = 0
class << Time
  def now(**) = BASE + $offset * 60
end

# Run a block with the clock at NOW plus `mins` minutes (Loco: a second connection with that fixed clock).
def at(mins)
  old = $offset
  $offset = mins
  yield
ensure
  $offset = old
end

class Author < ActiveRecord::Base; end
class Editor < ActiveRecord::Base; end
class Post < ActiveRecord::Base
  belongs_to :author, touch: true
  belongs_to :editor, touch: :edited_at
end
class Comment < ActiveRecord::Base
  belongs_to :post, touch: true
end
class Stamp < ActiveRecord::Base
  self.record_timestamps = false
end
class VEditor < ActiveRecord::Base
  self.table_name = "editors"
  self.cache_versioning = true
  self.cache_timestamp_format = :number
end

$sql = []
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  s = payload[:sql]
  $sql << s if s.start_with?("UPDATE ", "INSERT ")
end

# {table, insert|update: [columns]} for one statement.
def columns(sql)
  if sql.start_with?("INSERT INTO ")
    rest = sql.delete_prefix("INSERT INTO ")
    table = rest.split.first.delete('"')
    inner = rest[(rest.index("(") + 1)...(rest.index(") VALUES") || rest.length)]
    { table: table, insert: inner.split(",").map { |c| c.strip.delete('"') } }
  else
    { table: sql[/\AUPDATE "(\w+)"/, 1], update: sql.scan(/(?:SET |, )"(\w+)" = /).flatten }
  end
end

def take
  all = $sql
  $sql = []
  all.map { |s| columns(s) }
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

def at_s(s) = Time.iso8601(s)

def state
  { authors: Author.order(:id).map { |a| [a.id, ts(a.created_at), ts(a.updated_at)] },
    editors: Editor.order(:id).map { |e| [e.id, ts(e.edited_at), ts(e.updated_at)] },
    posts: Post.order(:id).map { |p| [p.id, p.title, ts(p.seen_at), ts(p.created_at), ts(p.updated_at)] },
    comments: Comment.order(:id).map { |c| [c.id, c.body, ts(c.updated_at)] } }
end

STEPS = {}

STEPS["TC01"] = lambda do
  c = at(10) { Comment.create!(post_id: 1, body: "yo") }
  { created: [c.id, ts(c.created_at), ts(c.updated_at)], sql: take, state: state }
end

STEPS["TC02"] = lambda do
  p = Post.find(2)
  at(20) { p.update!(title: "second!") }
  { post: [p.title, ts(p.updated_at)], sql: take, state: state }
end

STEPS["TC03"] = lambda do
  p = Post.find(2)
  at(30) { p.update!(title: "second!") }
  noop = { updated_at: ts(p.updated_at), sql: take, state: state }
  c = Comment.find(2)
  at(40) { c.destroy }
  { noop: noop, destroy: { sql: take, state: state } }
end

STEPS["TC04"] = lambda do
  when_ = at_s("2026-12-11T08:30:00.250000Z")
  p = Post.find(1)
  at(50) { p.touch(time: when_) }
  timed = { updated_at: ts(p.updated_at), sql: take }
  p = Post.find(1)
  at(50) { p.touch(:seen_at) }
  extra = { updated_at: ts(p.updated_at), seen_at: ts(p.seen_at), sql: take }
  c = Comment.find(1)
  at(50) { c.touch(time: when_) }
  { time: timed, extra: extra, comment: { updated_at: ts(c.updated_at), sql: take }, state: state }
end

STEPS["TC05"] = lambda do
  p = Post.find(2)
  inside = nil
  at(60) do
    Post.transaction do
      p.touch_later
      p.touch_later(:seen_at)
      p.touch_later
      inside = { sql: take, post: ts(Post.find(2).updated_at) }
    end
  end
  { inside: inside, commit: take, state: state }
end

STEPS["TC06"] = lambda do
  p = Post.find(1)
  queued = nil
  at(70) do
    Post.transaction do
      p.touch_later
      queued = take
      raise ActiveRecord::Rollback
    end
  end
  { queued: queued, after: take, state: state }
end

STEPS["TC07"] = lambda do
  c = at(80) { Post.no_touching { Comment.create!(post_id: 1, body: "quiet") } }
  on_model = { id: c.id, sql: take, state: state }
  inside = nil
  c = at(80) do
    ActiveRecord::Base.no_touching do
      inside = ActiveRecord::NoTouching.applied_to?(Post)
      Comment.create!(post_id: 2, body: "silent")
    end
  end
  global = { id: c.id, sql: take, no_touching: inside, state: state }
  { model: on_model, global: global, outside: ActiveRecord::NoTouching.applied_to?(Post) }
end

STEPS["TC08"] = lambda do
  n = at(90) { Author.insert_all([{ name: "cy" }, { name: "di" }]).rows.length }
  ins = { n: n, sql: take }
  old2 = at_s("2026-12-02T00:00:00Z")
  n = at(90) { Stamp.insert_all([{ label: "a", created_at: old2, updated_at: old2 }]).rows.length }
  plain = { n: n, sql: take }
  n = at(90) { Stamp.insert_all([{ label: "b" }], record_timestamps: true).rows.length }
  forced = { n: n, sql: take }
  at(100) { Author.upsert_all([{ id: 1, name: "ann" }, { id: 2, name: "bobby" }], unique_by: :id) }
  upsert = { sql: take }
  old = at_s("2026-12-01T09:00:00Z")
  seen = { authors: Author.order(:id).map { |a| [a.id, a.name, a.created_at != old, a.updated_at != old] },
           stamps: Stamp.order(:id).map { |s| [s.id, s.label, s.created_at != old2, s.updated_at != old2] } }
  # Rails stamps these from the database clock: fix them to one reading so the table dump compares.
  fixed = at_s("2026-12-10T13:30:00Z")
  Author.where(id: [3, 4]).update_all(created_at: fixed, updated_at: fixed)
  Author.where(id: 2).update_all(updated_at: fixed)
  Stamp.where(id: 2).update_all(created_at: fixed, updated_at: fixed)
  take
  { insert: ins, plain: plain, forced: forced, upsert: upsert, seen: seen }
end

STEPS["TC09"] = lambda do
  old = at_s("2026-12-02T00:00:00Z")
  s = at(110) { Stamp.create!(label: "c", created_at: old, updated_at: old) }
  created = { sql: take, stamps: [ts(s.created_at), ts(s.updated_at)] }
  at(110) { s.update!(label: "c2") }
  updated = { sql: take, stamps: [ts(s.created_at), ts(s.updated_at)] }
  at(110) { s.touch }
  { create: created, update: updated, touch: { sql: take, stamps: [ts(s.created_at), ts(s.updated_at)] }, key: s.cache_key }
end

STEPS["TC10"] = lambda do
  a = Author.find(1)
  e = VEditor.find(1)
  plain = [a.cache_key, a.cache_version, a.cache_key_with_version]
  versioned = [e.cache_key, e.cache_version, e.cache_key_with_version]
  t = at_s("2026-12-12T01:02:03.456789Z")
  at(120) { a.touch(time: t) }
  at(120) { e.touch(time: t) }
  { plain: plain,
    moved: [a.cache_key, a.cache_version, a.cache_key_with_version],
    versioned: versioned,
    versioned_moved: [e.cache_key, e.cache_version, e.cache_key_with_version],
    sql: take }
end

STEPS["TC11"] = lambda do
  n = at(130) { Post.where(id: 1).update_all(title: "first!") }
  all = { n: n, sql: take }
  n = at(130) { Post.where(id: 1).update_all(seen_at: at_s("2026-12-13T00:00:00Z")) }
  col = { n: n, sql: take }
  n = at(130) { Post.all.touch_all }
  touch = { n: n, sql: take }
  n = at(130) { Post.all.touch_all(time: at_s("2026-12-14T00:00:00Z")) }
  { update_all: all, update_all_col: col, touch_all: touch, touch_all_time: { n: n, sql: take }, state: state }
end

STEPS["TC12"] = lambda do
  p = Post.find(1)
  at(140) { p.update!(author_id: 2) }
  { post: [p.author_id, ts(p.updated_at)], sql: take, state: state }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
