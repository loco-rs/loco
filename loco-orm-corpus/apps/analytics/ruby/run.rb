# Analytics, ActiveRecord side (PLAN 5A.3). `ruby run.rb <sqlite-path> [A01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres
require "bigdecimal"

# SQLite timestamps are text; the corpus stores the fixed 6-digit form (CONVENTIONS section 13.3),
# and AR omits ".000000" when usec = 0.
unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

R_START = Time.utc(2024, 12, 1)
NOW = Time.utc(2025, 1, 1, 0, 30, 0)
# Every timestamp a step writes is NOW (CONVENTIONS section 2).
class << Time
  def now(**) = NOW.dup
end

class Property < ActiveRecord::Base; end
class Visitor < ActiveRecord::Base; end
class Visit < ActiveRecord::Base; end
class Goal < ActiveRecord::Base; end
class GoalConversion < ActiveRecord::Base; end
class ImportJob < ActiveRecord::Base; end
class DailyRollup < ActiveRecord::Base
  self.table_name = "daily_rollups"
  self.primary_key = %w[property_id day metric dimension]
end

def ts(t)
  t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def dec(d, scale)
  d.nil? ? nil : format("%.#{scale}f", d.to_d.round(scale, half: :up))
end
class Event < ActiveRecord::Base
  self.inheritance_column = nil
end

def events_in_r
  Event.where(property_id: 1, is_bot: false, occurred_at: R_START...NOW)
end

def events_in_r_all
  Event.where(property_id: 1, is_bot: false)
end

def visits_in_r
  Visit.where(property_id: 1, started_at: R_START...NOW)
end

STEPS = {}

# A01 analytics.01 overview.
STEPS["A01"] = lambda do
  ev = events_in_r
  {
    pageviews: ev.where(name: "pageview").count,
    visits: ev.distinct.count(:visit_id),
    visitors: ev.distinct.count(:visitor_id),
    bounced: visits_in_r.where(bounced: true).count,
    visits_closed: visits_in_r.where.not(ended_at: nil).count,
  }
end

# A02 analytics.02 pageviews_by_day (typed date() on the loco side, D941).
STEPS["A02"] = lambda do
  events_in_r.where(name: "pageview")
    .group(Arel.sql("date(occurred_at)")).order(Arel.sql("date(occurred_at)"))
    .pluck(Arel.sql("date(occurred_at)"), Arel.sql("COUNT(*)"), Arel.sql("COUNT(DISTINCT visitor_id)"))
    .map { |d, pv, v| { day: d.to_s, pageviews: pv, visitors: v } }
end

# A07 analytics.07 top_pages.
STEPS["A07"] = lambda do
  events_in_r.where(name: "pageview").group(:path)
    .order(Arel.sql("COUNT(*) DESC, path")).limit(10)
    .pluck(:path, Arel.sql("COUNT(*)"), Arel.sql("COUNT(DISTINCT visitor_id)"))
    .map { |p, pv, v| { path: p, pageviews: pv, visitors: v } }
end

# A08 analytics.08 top_referrers.
STEPS["A08"] = lambda do
  visits_in_r.group(:referrer_host)
    .order(Arel.sql("COUNT(*) DESC, referrer_host IS NOT NULL, referrer_host"))
    .pluck(:referrer_host, Arel.sql("COUNT(*)"))
    .map { |h, n| { source: h || "(direct)", visits: n } }
end

# A09 analytics.09 utm_breakdown.
STEPS["A09"] = lambda do
  visits_in_r.group(:utm_source, :utm_medium, :utm_campaign)
    .order(Arel.sql("COUNT(*) DESC, utm_source IS NOT NULL, utm_source, utm_medium IS NOT NULL, utm_medium, utm_campaign IS NOT NULL, utm_campaign"))
    .pluck(:utm_source, :utm_medium, :utm_campaign, Arel.sql("COUNT(*)"))
    .map { |s, m, c, n| { source: s, medium: m, campaign: c, visits: n } }
end

# A17 analytics.17 goal_conversion_rates.
STEPS["A17"] = lambda do
  total = visits_in_r.count
  Goal.where(property_id: 1).order(:id).map do |g|
    n = GoalConversion.where(goal_id: g.id, visit_id: visits_in_r.select(:id)).count
    { goal: g.display_name, conversions: n, visits: total }
  end
end

# A18 analytics.18 promo_goal_like_escape.
STEPS["A18"] = lambda do
  pattern = Goal.find(4).path_pattern
  scope = events_in_r_all.where(name: "pageview").where("path LIKE ? ESCAPE '\\'", pattern)
  { pageviews: scope.count, paths: scope.distinct.order(:path).pluck(:path) }
end

# A23 analytics.23 json_property_filter.
STEPS["A23"] = lambda do
  col = Event.arel_table[:properties]
  count_for = lambda do |key|
    path = Arel::Nodes.build_quoted(%($."#{key}"))
    if IS_PG
      Event.where(Event.sanitize_sql(["properties ->> ? = 'pro'", key])).count
    else
      Event.where(Arel::Nodes::NamedFunction.new("json_extract", [col, path]).eq("pro")).count
    end
  end
  { plan: count_for.call("plan"), dotted: count_for.call("a.b") }
end

# A24 analytics.24 exists_and_count.
STEPS["A24"] = lambda do
  one = lambda do |pid|
    scope = Event.where(property_id: pid)
    { any: scope.exists?, capped_count: scope.limit(1001).count }
  end
  { p4: one.call(4), p1: one.call(1) }
end

# A25 analytics.25 distinct_paths_large.
STEPS["A25"] = lambda do
  scope = Event.where(property_id: 1)
  { distinct: scope.distinct.count(:path), first: scope.distinct.order(:path).limit(5).pluck(:path) }
end

# A12 analytics.12 visit_gaps.
STEPS["A12"] = lambda do
  rows = Visit.where(visitor_id: 1).order(:started_at, :id).pluck(:id, :started_at)
  prev = nil
  rows.map do |id, at|
    gap = prev && ((at - prev) * 1_000_000).round
    prev = at
    { visit_id: id, started_at: ts(at), gap_us: gap }
  end
end

# A13 analytics.13 running_revenue.
STEPS["A13"] = lambda do
  running = BigDecimal("0")
  events_in_r.where.not(revenue: nil)
    .group(Arel.sql("date(occurred_at)")).order(Arel.sql("date(occurred_at)"))
    .pluck(Arel.sql("date(occurred_at)"), Arel.sql("SUM(revenue)")).map do |d, r|
    running += r.to_d
    { day: d, revenue: dec(r, 4), running: dec(running, 4) }
  end
end

# A14 analytics.14 page_rank_dense.
STEPS["A14"] = lambda do
  counts = events_in_r.where(name: "pageview").group(:path).count
  ranks = counts.values.uniq.sort.reverse
  counts.map { |p, n| { path: p, pageviews: n, rank: ranks.index(n) + 1 } }
    .select { |r| r[:rank] <= 5 }.sort_by { |r| [r[:rank], r[:path]] }
end

# A15 analytics.15 median_duration.
STEPS["A15"] = lambda do
  d = visits_in_r.where.not(ended_at: nil).order(:duration_s, :id).pluck(:duration_s)
  next { visits: 0, median: nil } if d.empty?
  mid = d.size.odd? ? [d[d.size / 2]] : [d[d.size / 2 - 1], d[d.size / 2]]
  { visits: d.size, median: dec(mid.sum.to_d / mid.size, 1) }
end

# A26 analytics.26 float_roundtrip.
STEPS["A26"] = lambda do
  Visitor.where(id: 1..6).order(:id).pluck(:id, :screen_scale).map { |id, f| { id: id, screen_scale: f } }
end

# A27 analytics.27 device_mix_with_nulls.
STEPS["A27"] = lambda do
  order = %w[desktop mobile tablet bot other]
  rows = Visitor.where(id: visits_in_r.select(:visitor_id))
    .group(:device, Arel.sql("country_code IS NOT NULL")).count
  rows.map { |(d, k), n| { device: d, country_known: k.in?([true, 1]), visitors: n } }
    .sort_by { |r| [order.index(r[:device]) || 99, r[:country_known] ? 1 : 0] }
end

# A28 analytics.28 latest_event_per_visitor.
STEPS["A28"] = lambda do
  Event.where(property_id: 1).order(:visitor_id, occurred_at: :desc, id: :desc)
    .pluck(:visitor_id, :id, :name).uniq(&:first).first(20)
    .map { |v, e, n| { visitor_id: v, event_id: e, name: n } }
end

# A29 analytics.29 rollup_vs_raw.
STEPS["A29"] = lambda do
  (1..7).to_a.reverse.map do |back|
    day = (NOW.to_date - back)
    rollup = DailyRollup.where(property_id: 1, day: day, metric: "pageviews", dimension: "").pick(:value)
    raw = Event.where(property_id: 1, is_bot: false, name: "pageview", occurred_on: day).count
    { day: day.to_s, rollup: rollup, raw: raw }
  end
end

# A30 analytics.30 visitors_by_ids_in_list.
STEPS["A30"] = lambda do
  uuids = (1..300).map { |k| format("00000000-0000-4000-8000-%012d", k) }
  {
    empty: Visitor.where(id: []).count,
    one: Visitor.where(id: [1]).count,
    huge: Visitor.where(id: (1..100_000).to_a).count,
    by_uuid: Visitor.where(anonymous_id: uuids).count,
  }
end

class Funnel < ActiveRecord::Base; end
class FunnelStep < ActiveRecord::Base; end

# A05 analytics.05 local_day_buckets (America/Los_Angeles bounds fixed in UTC, as on the loco side).
STEPS["A05"] = lambda do
  [
    ["2024-11-02", Time.utc(2024, 11, 2, 7), Time.utc(2024, 11, 3, 7)],
    ["2024-11-03", Time.utc(2024, 11, 3, 7), Time.utc(2024, 11, 4, 8)],
    ["2024-11-04", Time.utc(2024, 11, 4, 8), Time.utc(2024, 11, 5, 8)],
  ].map do |day, s, e|
    n = Event.where(property_id: 1, is_bot: false, name: "pageview", occurred_at: s...e).count
    { local_day: day, utc_start: ts(s), utc_end: ts(e), pageviews: n }
  end
end

# A10 analytics.10 first_touch_attribution.
STEPS["A10"] = lambda do
  convs = GoalConversion.where(goal_id: 2, converted_at: R_START...NOW).pluck(:visit_id, :revenue)
  visitor_of = Visit.where(id: convs.map(&:first)).pluck(:id, :visitor_id).to_h
  first = {}
  Visit.where(visitor_id: visitor_of.values).order(:started_at, :id).pluck(:visitor_id, :referrer_host).each do |v, h|
    first[v] = h unless first.key?(v)
  end
  groups = Hash.new { |h, k| h[k] = [0, BigDecimal("0")] }
  convs.each do |visit, rev|
    g = groups[first[visitor_of[visit]]]
    g[0] += 1
    g[1] += (rev || 0).to_d
  end
  groups.sort_by { |src, (_, rev)| [-rev, src.nil? ? 0 : 1, src.to_s] }.map do |src, (n, rev)|
    { source: src, conversions: n, revenue: dec(rev, 4) }
  end
end

# A11 analytics.11 retention_cohorts.
STEPS["A11"] = lambda do
  month = ->(m) { Time.utc(2024 + (m - 1) / 12, (m - 1) % 12 + 1, 1) }
  [10, 11, 12].map do |m|
    cohort = Visitor.where(property_id: 1, first_seen_at: month.(m)...month.(m + 1))
    ret = [1, 2].map do |k|
      a, b = month.(m + k), month.(m + k + 1)
      next nil if b > NOW
      cohort.where(id: Visit.where(property_id: 1, started_at: a...b).select(:visitor_id)).count
    end
    { cohort: format("2024-%02d", m), size: cohort.count, m1: ret[0], m2: ret[1] }
  end
end

# A16 analytics.16 funnel_conversion.
STEPS["A16"] = lambda do
  window = Funnel.find(1).window_minutes
  prev = nil
  first = nil
  FunnelStep.where(funnel_id: 1).order(:position).map do |st|
    g = Goal.find(st.goal_id)
    q = events_in_r
    q = g.kind == "pageview" ? q.where(name: "pageview").where("path LIKE ? ESCAPE '\\'", g.path_pattern) : q.where(name: g.event_name)
    times = q.group(:visit_id).minimum(:occurred_at)
    reached =
      if prev.nil?
        first = times
        times
      else
        times.select { |v, t| prev.key?(v) && t >= prev[v] && (t - first[v]) * 1_000_000 <= window * 60_000_000 }
      end
    prev = reached
    { position: st.position, goal: g.display_name, visits: reached.size }
  end
end

# A19 analytics.19 batch_scan_revenue.
STEPS["A19"] = lambda do
  rows = 0
  revenue = BigDecimal("0")
  value_int = 0
  Event.where(property_id: 1).find_each(batch_size: 10_000) do |e|
    rows += 1
    revenue += (e.revenue || 0).to_d
    value_int += e.value_int || 0
  end
  { rows: rows, revenue_sum: dec(revenue, 4), value_int_sum: value_int.to_s }
end

# A20 analytics.20 stream_export_digest. JSON is written with keys sorted (CONVENTIONS section 3).
def deep_sort(v)
  case v
  when Hash then v.sort_by { |k, _| k }.to_h { |k, x| [k, deep_sort(x)] }
  when Array then v.map { |x| deep_sort(x) }
  else v
  end
end

STEPS["A20"] = lambda do
  require "digest"
  h = Digest::SHA256.new
  rows = 0
  Event.where(property_id: 1).find_each(batch_size: 10_000) do |e|
    rows += 1
    cols = [
      e.id, e.property_id, e.visit_id, e.visitor_id, e.name, ts(e.occurred_at), e.occurred_on.strftime("%Y-%m-%d"),
      ts(e.received_at), e.path, e.query_string, e.title, e.referrer_url, e.referrer_host, e.utm_source, e.utm_medium,
      e.utm_campaign, e.country_code, e.device, e.browser, e.browser_version, e.os, e.os_version, e.screen_width,
      e.screen_height, e.viewport_width, e.duration_ms, e.scroll_depth, e.revenue && dec(e.revenue, 4), e.value_int,
      e.properties && JSON.generate(deep_sort(e.properties.is_a?(String) ? JSON.parse(e.properties) : e.properties)), e.is_bot,
    ].map { |v| v.nil? ? "\\N" : v.to_s }
    h.update(cols.join("\t") + "\n")
  end
  { rows: rows, sha256: h.hexdigest }
end

# A21 analytics.21 replica_dashboard: A01 on the reading role (the replica is the same snapshot).
STEPS["A21"] = lambda do
  ActiveRecord::Base.while_preventing_writes { STEPS["A01"].call }
end

# A22 analytics.22 replica_write_rejected.
STEPS["A22"] = lambda do
  ActiveRecord::Base.while_preventing_writes do
    Event.create!(property_id: 1, visit_id: 1, visitor_id: 1, name: "pageview", occurred_at: NOW, occurred_on: NOW.to_date,
                  received_at: NOW, path: "/replica", device: "desktop", is_bot: false)
  end
  { error: "none" }
rescue ActiveRecord::ReadOnlyError
  { error: "read_only" }
end

# A03 analytics.03 gap_filled_series.
STEPS["A03"] = lambda do
  counts = STEPS["A02"].call.to_h { |r| [r[:day], r] }
  (R_START.to_date..NOW.to_date).map do |d|
    counts[d.to_s] || { day: d.to_s, pageviews: 0, visitors: 0 }
  end
end

# A04 analytics.04 hourly_buckets.
STEPS["A04"] = lambda do
  from = Time.utc(2024, 12, 31)
  expr = Arel.sql(IS_PG ? "to_char(occurred_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:00:00')" : "strftime('%Y-%m-%d %H:00:00', occurred_at)")
  Event.where(property_id: 1, is_bot: false, occurred_at: from...NOW).group(expr).order(expr).count.map do |h, n|
    { hour: h.sub(" ", "T").sub(/\z/, ".000000Z"), events: n }
  end
end

# A06 analytics.06 iso_week_buckets.
STEPS["A06"] = lambda do
  rows = Event.where(property_id: 1, is_bot: false, name: "pageview", occurred_at: Time.utc(2024, 12, 16)...Time.utc(2025, 1, 6)).pluck(:occurred_at)
  rows.group_by { |t| t.utc.strftime("%G-W%V") }.sort.map { |w, ts_| { week: w, pageviews: ts_.size } }
end

# ---- writes -----------------------------------------------------------------------------------

def anon(k) = format("00000000-0000-4000-8000-%012d", k)

def with_retry
  tries = 0
  begin
    yield
  rescue ActiveRecord::Deadlocked, ActiveRecord::StatementTimeout, ActiveRecord::LockWaitTimeout, SQLite3::BusyException
    tries += 1
    retry if tries <= 3
    raise
  end
end

# n threads released together by a start latch; each result is the block's value (or raises).
def concurrently(n)
  latch = Queue.new
  threads = (0...n).map do |k|
    Thread.new do
      latch.pop
      ActiveRecord::Base.connection_pool.with_connection { with_retry { yield k } }
    end
  end
  n.times { latch << true }
  threads.map(&:value)
end

# Rebuild property 1's rollups of one UTC day (A33, A48, A49): delete, then insert the metrics from events.
def rebuild_day(day)
  deleted = DailyRollup.where(property_id: 1, day: day).delete_all
  base = Event.where(property_id: 1, is_bot: false, occurred_on: day)
  rows = []
  add = ->(metric, dim, value) { rows << { property_id: 1, day: day, metric: metric, dimension: dim, value: value, updated_at: NOW } }
  pv = base.where(name: "pageview")
  n = pv.count
  add.("pageviews", "", n) if n > 0
  pv.group(:path).count.each { |path, c| add.("pageviews", "path:#{path}", c) }
  rev = base.where.not(revenue: nil).pluck(:path, :revenue)
  unless rev.empty?
    scaled = ->(d) { (d * 10_000).round(0, half: :up).to_i }
    add.("revenue", "", scaled.(rev.sum(BigDecimal("0")) { |_, r| r }))
    rev.group_by(&:first).each { |path, rs| add.("revenue", "path:#{path}", scaled.(rs.sum(BigDecimal("0")) { |_, r| r })) }
  end
  vs = base.distinct.count(:visit_id)
  add.("visits", "", vs) if vs > 0
  vr = base.distinct.count(:visitor_id)
  add.("visitors", "", vr) if vr > 0
  DailyRollup.insert_all!(rows) unless rows.empty?
  [deleted, rows.size]
end

def bump(day, metric, dim, by)
  # The composite key has no index AR can name for `unique_by`, so the upsert is written out.
  DailyRollup.connection.execute(DailyRollup.sanitize_sql([
    "INSERT INTO daily_rollups (property_id, day, metric, dimension, value, updated_at) VALUES (1, ?, ?, ?, ?, ?) " \
    "ON CONFLICT (property_id, day, metric, dimension) DO UPDATE SET value = daily_rollups.value + excluded.value, updated_at = excluded.updated_at",
    day, metric, dim, by, NOW
  ]))
end

def rollup_value(day, metric, dim)
  DailyRollup.where(property_id: 1, day: day, metric: metric, dimension: dim).pick(:value)
end

# A32 analytics.32 visitor_upsert.
STEPS["A32"] = lambda do
  ids = (1..20).map { |k| anon(k) }
  existing = Visitor.where(property_id: 1, anonymous_id: ids).count
  rows = ids.map do |a|
    { property_id: 1, anonymous_id: a, first_seen_at: NOW, last_seen_at: NOW, device: "unknown", visits_count: 0,
      created_at: NOW, updated_at: NOW }
  end
  Visitor.upsert_all(rows, unique_by: %i[property_id anonymous_id], record_timestamps: false,
                           on_duplicate: Arel.sql("last_seen_at = #{IS_PG ? "GREATEST" : "max"}(visitors.last_seen_at, excluded.last_seen_at), updated_at = excluded.updated_at"))
  { inserted: 20 - existing, updated: existing }
end

# A33 analytics.33 rollup_rebuild_day.
STEPS["A33"] = lambda do
  d, i = ActiveRecord::Base.transaction { rebuild_day("2024-12-31") }
  { deleted: d, inserted: i }
end

# A34 analytics.34 rollup_incremental_upsert.
STEPS["A34"] = lambda do
  bump("2024-12-31", "pageviews", "", 5)
  { value: rollup_value("2024-12-31", "pageviews", "") }
end

# A35 analytics.35 concurrent_rollup_upsert.
STEPS["A35"] = lambda do
  concurrently(8) { |_| bump("2025-01-01", "pageviews", "path:/new", 1) }
  { value: rollup_value("2025-01-01", "pageviews", "path:/new") }
end

# Backfill goal conversions: first matching non-bot event per visit without a conversion yet.
def backfill_goal(goal_id)
  pattern = Goal.find(goal_id).path_pattern
  c = ActiveRecord::Base.connection
  c.exec_update(Event.sanitize_sql([
    "INSERT INTO goal_conversions (goal_id, visit_id, converted_at, revenue) " \
    "SELECT ?, e.visit_id, MIN(e.occurred_at), NULL FROM events e " \
    "WHERE e.property_id = 1 AND e.is_bot = ? AND e.name = 'pageview' AND e.path LIKE ? ESCAPE '\\' " \
    "AND NOT EXISTS (SELECT 1 FROM goal_conversions gc WHERE gc.goal_id = ? AND gc.visit_id = e.visit_id) " \
    "GROUP BY e.visit_id ORDER BY e.visit_id",
    goal_id, false, pattern, goal_id
  ]))
end

# A38 analytics.38 goal_backfill.
STEPS["A38"] = lambda do
  n = ActiveRecord::Base.transaction do
    GoalConversion.where(goal_id: 3).delete_all
    backfill_goal(3)
  end
  { inserted: n }
end

# A39 analytics.39 concurrent_goal_backfill.
STEPS["A39"] = lambda do
  GoalConversion.where(goal_id: 3).delete_all
  concurrently(2) do |_|
    begin
      ActiveRecord::Base.transaction { backfill_goal(3) }
    rescue ActiveRecord::RecordNotUnique
      ActiveRecord::Base.transaction { backfill_goal(3) }
    end
  end
  { rows: GoalConversion.where(goal_id: 3).count }
end

# A36 analytics.36 close_stale_visits (SQLite seconds-between variant).
STEPS["A36"] = lambda do
  last = "(SELECT MAX(e.occurred_at) FROM events e WHERE e.visit_id = visits.id)"
  cutoff = NOW - 30 * 60
  closed = Visit.where(ended_at: nil).where("#{last} < ?", cutoff).update_all([
    "ended_at = #{last}, " \
    "duration_s = #{IS_PG ? "CAST(TRUNC(EXTRACT(EPOCH FROM (#{last} - visits.started_at))) AS BIGINT)" : "CAST((julianday(#{last}) - julianday(visits.started_at)) * 86400 AS INTEGER)"}, " \
    "bounced = (pageviews = 1 AND events_count = 1), updated_at = ?", NOW
  ])
  { closed: closed }
end

# A37 analytics.37 retention_purge.
STEPS["A37"] = lambda do
  events = visits = rollups = batches = 0
  [[2, 365], [3, 30]].each do |property, days|
    cutoff = NOW - days * 86_400
    loop do
      ids = Event.where(property_id: property).where("occurred_at < ?", cutoff).order(:id).limit(5000).pluck(:id)
      break if ids.empty?
      ActiveRecord::Base.transaction { events += Event.where(id: ids).delete_all }
      batches += 1
    end
    visits += Visit.where(property_id: property)
                   .where("NOT EXISTS (SELECT 1 FROM events e WHERE e.visit_id = visits.id)").delete_all
    Visitor.where(property_id: property).update_all([
      "visits_count = (SELECT COUNT(*) FROM visits v WHERE v.visitor_id = visitors.id), updated_at = ?", NOW
    ])
    rollups += DailyRollup.where(property_id: property).where("day < ?", cutoff.to_date).delete_all
  end
  { events_deleted: events, visits_deleted: visits, rollups_deleted: rollups, batches: batches }
end

# A40/A41 analytics.40/41 resumable_import: one transaction per 1,000-row chunk (row 7500 of A41 is out of smallint range).
def import_run(bad_row)
  chunks = 0
  (4001...10000).step(1000) do |from|
    to = from + 999
    begin
      ActiveRecord::Base.transaction do
        (from..to).each do |r|
          at = Time.utc(2024, 11, 1) + r * 60
          width = r == bad_row ? 40000 : 1280
          raise ArgumentError, "out_of_range" unless width.between?(-32768, 32767)
          path = "/imp/#{r}"
          v = Visit.create!(property_id: 2, visitor_id: 5, started_at: at, landing_path: path, pageviews: 1, events_count: 1)
          Event.create!(property_id: 2, visit_id: v.id, visitor_id: 5, name: "pageview", occurred_at: at,
                        occurred_on: at.to_date, received_at: at, path: path, device: "desktop",
                        screen_width: width, is_bot: false)
        end
        ImportJob.where(id: 2).update_all(["cursor = ?, imported_rows = imported_rows + ?, updated_at = ?", to.to_s, to - from + 1, NOW])
      end
      chunks += 1
    rescue ArgumentError => e
      return [chunks, "chunk #{to / 1000}: #{e.message}"]
    end
  end
  [chunks, nil]
end

STEPS["A40"] = lambda do
  chunks, = import_run(nil)
  ImportJob.where(id: 2).update_all(status: "completed", finished_at: NOW, updated_at: NOW)
  j = ImportJob.find(2)
  { chunks: chunks, imported_rows: j.imported_rows, status: j.status }
end

STEPS["A41"] = lambda do
  _, err = import_run(7500)
  ImportJob.where(id: 2).update_all(status: "failed", error: err, updated_at: NOW) if err
  j = ImportJob.find(2)
  { status: j.status, cursor: j.cursor, imported_rows: j.imported_rows, error: j.error }
end

# A42 analytics.42 savepoint_event_batch: each event in its own savepoint; two are out of range.
STEPS["A42"] = lambda do
  ActiveRecord::Base.transaction do
    visit = Visit.create!(property_id: 2, visitor_id: 5, started_at: NOW, landing_path: "/sp/0", pageviews: 0, events_count: 0)
    inserted = 0
    errors = []
    5.times do |i|
      begin
        ActiveRecord::Base.transaction(requires_new: true) do
          value_int = i == 2 ? 2**63 : i
          scroll = i == 3 ? 32768 : 10 * i
          raise ArgumentError, "out_of_range" unless value_int.between?(-2**63, 2**63 - 1) && scroll.between?(-32768, 32767)
          Event.create!(property_id: 2, visit_id: visit.id, visitor_id: 5, name: "pageview", occurred_at: NOW,
                        occurred_on: NOW.to_date, received_at: NOW, path: "/sp/#{i}", device: "desktop",
                        value_int: value_int, scroll_depth: scroll, is_bot: false)
        end
        inserted += 1
      rescue ArgumentError => e
        errors << { index: i, error: e.message }
      end
    end
    Visit.where(id: visit.id).update_all(events_count: inserted, pageviews: inserted, updated_at: NOW)
    { inserted: inserted, errors: errors }
  end
end

# A31 analytics.31 ingest_batch: sessionise 1,000 events (SPEC 2.11), insert in chunks of 500, SQL-increment counters.
STEPS["A31"] = lambda do
  ActiveRecord::Base.transaction do
    open_state = {}
    (1..3).each do |v|
      latest = Visit.where(visitor_id: v).order(:started_at, :id).last
      last = latest && latest.ended_at.nil? ? Event.where(visit_id: latest.id).maximum(:occurred_at) : nil
      open_state[v] = last && [latest.id, last]
    end
    evs = []
    new_visits = Hash.new(0)
    1000.times do |k|
      visitor = 1 + k % 3
      at = NOW - (1000 - k)
      purchase = (k % 50).zero?
      path = "/p/#{k % 37}"
      st = open_state[visitor]
      visit_id = if st && at - st[1] <= 30 * 60
                   st[0]
                 else
                   new_visits[visitor] += 1
                   Visit.create!(property_id: 1, visitor_id: visitor, started_at: at, landing_path: path, pageviews: 0, events_count: 0).id
                 end
      open_state[visitor] = [visit_id, at]
      evs << { visit_id: visit_id, visitor_id: visitor, at: at, purchase: purchase, path: path,
               revenue: purchase ? BigDecimal(k) / 10000 : nil }
    end
    inserted = 0
    evs.each_slice(500) do |chunk|
      Event.insert_all(chunk.map do |e|
        { property_id: 1, visit_id: e[:visit_id], visitor_id: e[:visitor_id], name: e[:purchase] ? "purchase" : "pageview",
          occurred_at: e[:at], occurred_on: e[:at].to_date, received_at: e[:at], path: e[:path], device: "desktop",
          revenue: e[:revenue], is_bot: false }
      end)
      inserted += chunk.size
    end
    per_visit = evs.group_by { |e| e[:visit_id] }.sort.to_h
    per_visit.each do |id, es|
      Visit.where(id: id).update_all(["pageviews = pageviews + ?, events_count = events_count + ?, revenue = revenue + ?, updated_at = ?",
                                      es.count { |e| !e[:purchase] }, es.size, es.sum { |e| e[:revenue] || 0 }, NOW])
    end
    (1..3).each do |v|
      latest = evs.select { |e| e[:visitor_id] == v }.map { |e| e[:at] }.max
      Visitor.where(id: v).update_all(["visits_count = visits_count + ?, last_seen_at = ?, updated_at = ?", new_visits[v], latest, NOW])
    end
    { inserted: inserted, new_visits: new_visits.values.sum, touched_visits: per_visit.size }
  end
end

# A43 analytics.43 merge_visitor_identity.
STEPS["A43"] = lambda do
  ActiveRecord::Base.transaction do
    seen = Visitor.where(id: [2, 3]).pluck(:first_seen_at, :last_seen_at)
    first = seen.map(&:first).min
    last = seen.map(&:last).max
    visits = Visit.where(visitor_id: 3).update_all(visitor_id: 2, updated_at: NOW)
    events = Event.where(visitor_id: 3).update_all(visitor_id: 2)
    count = Visit.where(visitor_id: 2).count
    Visitor.where(id: 2).update_all(first_seen_at: first, last_seen_at: last, visits_count: count, updated_at: NOW)
    Visitor.where(id: 3).delete_all
    { visits_moved: visits, events_moved: events, visits_count: count }
  end
end

# A44 analytics.44 delete_property_manual_cascade.
STEPS["A44"] = lambda do
  ActiveRecord::Base.transaction do
    events = Event.where(property_id: 3).count
    visitors = Visitor.where(property_id: 3).count
    loop do
      ids = Event.where(property_id: 3).order(:id).limit(5000).pluck(:id)
      break if ids.empty?
      Event.where(id: ids).delete_all
    end
    Property.where(id: 3).delete_all
    { events_deleted: events, visitors_deleted: visitors }
  end
end

class Funnel < ActiveRecord::Base; end unless defined?(Funnel)
class FunnelStep < ActiveRecord::Base; end unless defined?(FunnelStep)

def funnel_steps
  FunnelStep.where(funnel_id: 1).order(:position).pluck(:position, :goal_id).map { |p, g| { position: p, goal_id: g } }
end

# A45 analytics.45 funnel_reorder.
STEPS["A45"] = lambda do
  ActiveRecord::Base.transaction do
    FunnelStep.where(funnel_id: 1).update_all(["position = 0 - position, updated_at = ?", NOW])
    [3, 1, 2].each_with_index { |id, i| FunnelStep.where(id: id).update_all(position: i + 1, updated_at: NOW) }
  end
  funnel_steps
end

# A46 analytics.46 funnel_insert_step.
STEPS["A46"] = lambda do
  ActiveRecord::Base.transaction do
    FunnelStep.where(funnel_id: 1).where("position >= 2").order(position: :desc).pluck(:id, :position).each do |id, pos|
      FunnelStep.where(id: id).update_all(position: pos + 1, updated_at: NOW)
    end
    FunnelStep.create!(funnel_id: 1, position: 2, goal_id: 5)
  end
  funnel_steps
end

# A47 analytics.47 ingest_float_specials: non-finite floats are rejected before the database.
STEPS["A47"] = lambda do
  [Float::NAN, Float::INFINITY, 1e-320].map do |v|
    next { error: "validation" } unless v.finite?
    Visitor.where(id: 1).update_all(screen_scale: v, updated_at: NOW)
    { screen_scale: Visitor.find(1).screen_scale }
  end
end

# A48 analytics.48 bulk_device_update.
STEPS["A48"] = lambda do
  ids = (1..300).map { |k| anon(k) }
  ActiveRecord::Base.transaction do
    chosen = Visitor.where(property_id: 1, anonymous_id: ids)
    theirs = Event.where(property_id: 1, visitor_id: chosen.select(:id))
    days = theirs.where(is_bot: false).where("occurred_on < ?", "2025-01-01").distinct.order(:occurred_on).pluck(:occurred_on)
    visitors = chosen.update_all(device: "bot", updated_at: NOW)
    events = theirs.update_all(is_bot: true)
    days.each { |d| rebuild_day(d) }
    { visitors: visitors, events: events, days_rebuilt: days.size }
  end
end

# A49 analytics.49 dedupe_events.
STEPS["A49"] = lambda do
  ActiveRecord::Base.transaction do
    Event.where(property_id: 1, is_bot: false).where("occurred_on < ?", "2025-01-01").order(:id).limit(4).to_a.each do |e|
      Event.create!(property_id: e.property_id, visit_id: e.visit_id, visitor_id: e.visitor_id, name: e.name,
                    occurred_at: e.occurred_at, occurred_on: e.occurred_on, received_at: e.received_at,
                    path: e.path, device: e.device, is_bot: false)
      Visit.where(id: e.visit_id).update_all(["events_count = events_count + 1, pageviews = pageviews + ?, updated_at = ?",
                                              e.name == "pageview" ? 1 : 0, NOW])
    end
    dups = Event.connection.select_rows(<<~SQL)
      SELECT id, visit_id, occurred_on FROM (
        SELECT id, visit_id, occurred_on,
               ROW_NUMBER() OVER (PARTITION BY visit_id, name, path, occurred_at ORDER BY id) AS rn
        FROM events WHERE property_id = 1) d
      WHERE rn > 1 ORDER BY id
    SQL
    deleted = Event.where(id: dups.map(&:first)).delete_all
    visits = dups.map { |r| r[1] }.uniq.sort
    visits.each do |v|
      Visit.where(id: v).update_all(events_count: Event.where(visit_id: v).count,
                                    pageviews: Event.where(visit_id: v, name: "pageview").count, updated_at: NOW)
    end
    days = dups.map { |r| r[2].to_s }.uniq.sort.select { |d| d < "2025-01-01" }
    days.each { |d| rebuild_day(d) }
    { deleted: deleted, visits_fixed: visits.size, days_rebuilt: days.size }
  end
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
