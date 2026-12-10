# Statements, ActiveRecord side (XF, D1901). `ruby run.rb <sqlite-path|pg-url> [ST01 ..]` prints one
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

NOW = Time.utc(2026, 12, 10, 12, 0, 0)
class << Time
  def now(**) = NOW.dup
end

class Widget < ActiveRecord::Base; end

# A session of one connection with its own config, like Loco's `session(prepared, limit)`.
class Session < ActiveRecord::Base
  self.abstract_class = true
end

$sql = []
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  s = payload[:sql]
  $sql << s if s.start_with?("SELECT ", "INSERT ", "UPDATE ", "DELETE ") && payload[:name] != "SCHEMA"
end

# Loco lists the columns where Rails writes `"t".*`, and reads rows back with RETURNING where Rails asks for the key:
# compare from the first ` FROM ` of a SELECT and before ` RETURNING `.
def tail(sql)
  sql = sql.split(" RETURNING ").first.sub(/\A"\$user", public-/, "")
  sql.start_with?("SELECT ") && sql.include?(" FROM ") ? sql[sql.index(" FROM ")..] : sql
end

def taken
  all = $sql
  $sql = []
  all.map { |s| tail(s) }
end

# Run the block on a fresh one-connection pool configured with `extra`; models read through `Widget`.
def session(**extra)
  base = ActiveRecord::Base.connection_db_config.configuration_hash
  Widget.establish_connection(base.merge(pool: 1, **extra))
  Widget.connection_pool.disconnect!
  $sql = []
  yield
ensure
  Widget.connection_pool.disconnect!
  ActiveRecord::Base.connection_pool.disconnect! if false
end

def statements = Widget.connection.instance_variable_get(:@statements)

def registry
  keys = statements.send(:cache).keys.map { |s| tail(s) }
  { len: keys.length, entries: keys }
end

def pg_count
  return nil unless DIALECT == :postgres

  Widget.connection.select_value(
    "SELECT count(*) FROM pg_prepared_statements WHERE statement LIKE '%\"widgets\"%' AND statement NOT LIKE '%pg_prepared%'"
  ).to_i
end

def by_name(name) = Widget.where(name: name).to_a.length

# Timestamps come from the clock: hide them so the statements compare.
def scrub(sql) = sql.gsub(/'20\d\d-[^']*'/, "'<ts>'")

STEPS = {}

STEPS["ST01"] = lambda do
  session do
    found = %w[w1 w2 w3 w4 o'brien].sum { |n| by_name(n) }
    ran = taken
    { found: found, executed: ran, registry: registry, pg: pg_count }
  end
end

STEPS["ST02"] = lambda do
  session(prepared_statements: false) do
    found = %w[w1 o'brien].sum { |n| by_name(n) }
    found += Widget.where(qty: 2..).to_a.length
    { found: found, enabled: Widget.connection.prepared_statements, executed: taken, registry: registry, pg: pg_count }
  end
end

STEPS["ST03"] = lambda do
  session(statement_limit: 3) do
    by_name("w1")
    Widget.where(qty: 2).to_a
    Widget.where(name: "w3", qty: 3).to_a
    after_three = registry
    Widget.where(qty: 3..).to_a
    Widget.order(:id).limit(1).to_a
    after_five = registry
    by_name("w2")
    { after_three: after_three, after_five: after_five, again: registry, executed: taken, pg: pg_count }
  end
end

STEPS["ST04"] = lambda do
  session do
    q1 = Widget.where(name: "o'brien")
    q2 = Widget.where(qty: 2..).order(:id).limit(2)
    q3 = Widget.where(qty: [1, 3])
    inline = [tail(q1.to_sql), tail(q2.to_sql), tail(q3.to_sql)]
    q1.to_a
    q2.to_a
    q3.to_a
    { to_sql: inline, executed: taken }
  end
end

STEPS["ST05"] = lambda do
  prepared = session do
    w = Widget.create!(name: "p1", qty: 7)
    w.update!(qty: 8)
    { executed: taken.map { |s| scrub(s) }, registry: registry[:len] }
  end
  unprepared = session(prepared_statements: false) do
    w = Widget.create!(name: "p2", qty: 7)
    w.update!(qty: 9)
    { executed: taken.map { |s| scrub(s) }, registry: registry[:len] }
  end
  { prepared: prepared, unprepared: unprepared }
end

STEPS["ST06"] = lambda do
  session do
    by_name("w1")
    Widget.where(qty: 2).to_a
    before = registry
    Widget.connection.clear_cache!
    cleared = registry
    by_name("w2")
    { before: before, cleared: cleared, reused: registry, executed: taken, pg: pg_count }
  end
end

STEPS["ST07"] = lambda do
  session { Widget.order(:id).map { |w| [w.id, w.name, w.qty] } }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
