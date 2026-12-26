# Newsdesk, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Desk < ActiveRecord::Base; end
class Story < ActiveRecord::Base; end
class Byline < ActiveRecord::Base
  self.table_name = "editorial.bylines"
end
class Archived < ActiveRecord::Base
  self.table_name = "archive.stories"
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::Deadlocked then "deadlock"
  when ActiveRecord::QueryCanceled then "statement_timeout"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

def attempt
  yield
  "ok"
rescue ActiveRecord::ActiveRecordError => e
  label(e)
end

SKIPPED = { skipped: "postgres-only" }.freeze
STEPS = {}

def titles(rel) = rel.map(&:title)

STEPS["D01"] = lambda do
  binary = IS_PG ? 'title COLLATE "C"' : "title COLLATE BINARY"
  { default: titles(Story.order(:title, :id)), binary: titles(Story.order(Arel.sql(binary), :id)) }
end

STEPS["D02"] = lambda do
  if IS_PG
    { order: titles(Story.order(Arel.sql("lower(title)"), :id)),
      matches: Story.where("lower(title) = ?", "apple prices").count }
  else
    { order: titles(Story.order(Arel.sql("title COLLATE NOCASE"), :id)),
      matches: Story.where("title COLLATE NOCASE = ?", "apple prices").count }
  end
end

STEPS["D03"] = lambda do
  read = ->(s) { [s.title_len, s.headline] }
  before = Story.find(3)
  made = Story.create!(desk_id: 4, slug: "gen-new", title: "Gén-new", body: "b", priority: 0)
  made = Story.find(made.id)
  Story.where(id: made.id).update_all(title: "Gén-newer title")
  after = Story.find(made.id)
  Story.where(id: made.id).delete_all
  { seed: read.(before), created: read.(made), updated: read.(after) }
end

def search(q)
  if IS_PG
    sql = "SELECT id, ts_rank(search_vector, query)::float8 AS rank " \
          "FROM stories, websearch_to_tsquery('english', #{ActiveRecord::Base.connection.quote(q)}) AS query " \
          "WHERE search_vector @@ query " \
          "ORDER BY ts_rank(search_vector, query) DESC, id"
    ActiveRecord::Base.connection.select_rows(sql).map { |i, r| [i.to_i, format("%.4f", r.to_f)] }
  else
    rel = Story.where("id > 0")
    q.split.each do |t|
      pat = "%#{Story.sanitize_sql_like(t, "\\")}%"
      rel = rel.where("title LIKE ? ESCAPE '\\' OR body LIKE ? ESCAPE '\\'", pat, pat)
    end
    rel.order(:id).map { |a| [a.id] }
  end
end

STEPS["D04"] = -> { { search: search("search"), two: search("database search"), none: search("zeppelin") } }

STEPS["D05"] = lambda do
  unique = attempt { Story.create!(desk_id: 1, slug: "eclair", title: "dup", body: "b", priority: 0) }
  fk = attempt { Story.create!(desk_id: 999, slug: "fk-orphan", title: "orphan", body: "b", priority: 0) }
  not_null = attempt do
    Story.connection.execute("INSERT INTO stories (desk_id, slug, title, body, priority) VALUES (1, 'nn', NULL, 'b', 0)")
  end
  check = attempt { Story.create!(desk_id: 1, slug: "chk", title: "bad priority", body: "b", priority: 10) }
  { unique: unique, fk: fk, not_null: not_null, check: check, stories: Story.count }
end

class Gate
  def initialize(n)
    @n = n
    @c = 0
    @m = Mutex.new
    @cv = ConditionVariable.new
  end

  def wait
    @m.synchronize do
      @c += 1
      if @c >= @n then @cv.broadcast else @cv.wait(@m) while @c < @n end
    end
  end
end

STEPS["D06"] = lambda do
  next SKIPPED unless IS_PG

  gate = Gate.new(2)
  run = lambda do |first, second|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do
        attempt do
          ActiveRecord::Base.transaction do
            Desk.lock.find(first)
            gate.wait
            Desk.lock.find(second)
          end
        end
      end
    end
  end
  out = [run.(1, 2), run.(2, 1)].map(&:value).map { |r| r == "ok" ? "committed" : r }
  out.sort
end

STEPS["D07"] = lambda do
  next SKIPPED unless IS_PG

  err = attempt do
    ActiveRecord::Base.transaction do
      ActiveRecord::Base.connection.execute("SET LOCAL statement_timeout = 150")
      ActiveRecord::Base.connection.execute("SELECT pg_sleep(3)")
    end
  end
  # a timeout is not retryable: Rails raises QueryCanceled, which is not a TransactionRollbackError.
  { error: err, retryable: false, desks_after: Desk.count }
end

STEPS["D08"] = lambda do
  next SKIPPED unless IS_PG

  [[1, "Ana"], [1, "Bo"], [4, "Cy"]].each { |s, n| Byline.create!(story_id: s, name: n) }
  Byline.where(name: "Bo").update_all(name: "Bea")
  { bylines: Byline.order(:id).map { |b| [b.story_id, b.name] }, story_1: Byline.where(story_id: 1).count }
end

STEPS["D09"] = lambda do
  next SKIPPED unless IS_PG

  mv = lambda do |id|
    ActiveRecord::Base.transaction do
      s = Story.find(id)
      Archived.create!(id: s.id, slug: s.slug, title: s.title, archived_at: NOW)
      Story.where(id: id).delete_all
    end
    "moved"
  rescue ActiveRecord::ActiveRecordError => e
    label(e)
  end
  first = mv.(9)
  again = mv.(9)
  { first: first, again: again,
    archive: Archived.order(:id).map { |a| [a.id, a.slug, a.title, a.archived_at.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")] },
    public: Story.count }
end

STEPS["D10"] = lambda do
  Story.where("priority < 3").update_all(priority: 3)
  Story.group(:desk_id).order(:desk_id).pluck(:desk_id, Arel.sql("count(*)"), Arel.sql("sum(title_len)"))
       .map { |d, n, l| [d, n, l&.to_i] }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
