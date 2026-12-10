# Nullrel, ActiveRecord side (XF, D1926). `ruby run.rb <sqlite-path|pg-url> [NR01 ..]` prints one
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

class Thing < ActiveRecord::Base; end

$sql = []
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  s = payload[:sql]
  $sql << s if s.start_with?("SELECT ", "INSERT ", "UPDATE ", "DELETE ") && payload[:name] != "SCHEMA"
end

def tail(sql)
  sql = sql.split(" RETURNING ").first
  sql.start_with?("SELECT ") && sql.include?(" FROM ") ? sql[sql.index(" FROM ")..] : sql
end

def sent
  all = $sql
  $sql = []
  all.map { |s| tail(s) }
end

def ids(rows) = rows.map(&:id)

STEPS = {}

STEPS["NR01"] = lambda do
  n = Thing.none
  { all: ids(n.to_a), count: n.count, sum: n.sum(:qty), average: n.average(:qty), minimum: n.minimum(:qty),
    maximum: n.maximum(:qty), pluck: n.pluck(:name), ids: n.ids, exists: n.exists?, first: n.first&.id,
    last: n.last&.id, sent: sent }
end

STEPS["NR02"] = lambda do
  a = Thing.none.where(qty: 3).order(:id).limit(1).to_a
  b = Thing.none.offset(1).distinct.to_a
  c = Thing.none.where(name: "a").count
  d = Thing.none.select(:id, :name).to_a
  { where_order_limit: ids(a), offset_distinct: ids(b), where_count: c, select_pairs: d.length, sent: sent }
end

STEPS["NR03"] = lambda do
  left = Thing.none.or(Thing.where(qty: 3)).order(:id).to_a
  right = Thing.where(qty: 3).or(Thing.none).order(:id).to_a
  both = Thing.none.or(Thing.none).to_a
  { none_or_where: ids(left), where_or_none: ids(right), none_or_none: ids(both), sent: sent }
end

STEPS["NR04"] = lambda do
  updated = Thing.none.update_all(qty: 9)
  deleted = Thing.none.delete_all
  touched = Thing.none.touch_all
  { update_all: updated, delete_all: deleted, touch_all: touched, sent: sent }
end

STEPS["NR05"] = lambda do
  empty = Thing.where(id: [])
  not_empty = Thing.where.not(id: [])
  sql = [tail(empty.to_sql), tail(not_empty.to_sql)]
  { to_sql: sql, empty: empty.count, not_empty: not_empty.count, sent: sent }
end

STEPS["NR06"] = lambda do
  one = Thing.where(qty: [3])
  many = Thing.where(qty: [1, 2, 3])
  nulls = Thing.where(qty: [1, nil])
  sql = [tail(one.to_sql), tail(many.to_sql), tail(nulls.to_sql)]
  counts = [one.count, many.count, nulls.count]
  { to_sql: sql, counts: counts, sent: sent, dialect_pg: DIALECT == :postgres }
end

STEPS["NR07"] = lambda do
  pairs = Thing.none.pluck(:name, :qty)
  grouped = Thing.none.group(:qty).count
  { pairs: pairs.length, grouped: grouped.length, sent: sent }
end

STEPS["NR08"] = lambda do
  Thing.order(:id).map { |t| [t.id, t.name, t.qty] }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
