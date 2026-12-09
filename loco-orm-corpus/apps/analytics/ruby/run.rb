# Analytics, ActiveRecord side (PLAN 5A.3). `ruby run.rb <sqlite-path> [A01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")

R_START = Time.utc(2024, 12, 1)
NOW = Time.utc(2025, 1, 1, 0, 30, 0)

class Property < ActiveRecord::Base; end
class Visitor < ActiveRecord::Base; end
class Visit < ActiveRecord::Base; end
class Goal < ActiveRecord::Base; end
class GoalConversion < ActiveRecord::Base; end
class DailyRollup < ActiveRecord::Base
  self.table_name = "daily_rollups"
  self.primary_key = nil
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
    .map { |d, pv, v| { day: d, pageviews: pv, visitors: v } }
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
    Event.where(Arel::Nodes::NamedFunction.new("json_extract", [col, path]).eq("pro")).count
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
  expr = Arel.sql("strftime('%Y-%m-%d %H:00:00', occurred_at)")
  Event.where(property_id: 1, is_bot: false, occurred_at: from...NOW).group(expr).order(expr).count.map do |h, n|
    { hour: h.sub(" ", "T").sub(/\z/, ".000000Z"), events: n }
  end
end

# A06 analytics.06 iso_week_buckets.
STEPS["A06"] = lambda do
  rows = Event.where(property_id: 1, is_bot: false, name: "pageview", occurred_at: Time.utc(2024, 12, 16)...Time.utc(2025, 1, 6)).pluck(:occurred_at)
  rows.group_by { |t| t.utc.strftime("%G-W%V") }.sort.map { |w, ts_| { week: w, pageviews: ts_.size } }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
