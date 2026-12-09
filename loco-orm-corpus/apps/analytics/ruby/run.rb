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

# A02 analytics.02 pageviews_by_day (raw SQL on the loco side: deferred(date-functions)).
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

def ts(t) = t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

# A12 visit_gaps.
STEPS["A12"] = lambda do
  prev = nil
  Visit.where(visitor_id: 1).order(:started_at, :id).map do |v|
    gap = prev && ((v.started_at - prev) * 1_000_000).round
    prev = v.started_at
    { visit_id: v.id, started_at: ts(v.started_at), gap_us: gap }
  end
end

# A26 float_roundtrip.
STEPS["A26"] = lambda do
  Visitor.where(id: 1..6).order(:id).map { |v| { id: v.id, screen_scale: v.screen_scale } }
end

# A27 device_mix_with_nulls.
STEPS["A27"] = lambda do
  order = %w[desktop mobile tablet bot unknown]
  ids = Visit.where(property_id: 1, started_at: R_START...NOW).select(:visitor_id)
  m = Hash.new(0)
  Visitor.where(id: ids).group(:device, :country_code).count.each do |(d, c), n|
    m[[order.index(d), !c.nil?]] += n
  end
  m.sort_by { |(d, k), _| [d, k ? 1 : 0] }.map { |(d, k), n| { device: order[d], country_known: k, visitors: n } }
end

# A28 latest_event_per_visitor.
STEPS["A28"] = lambda do
  seen = {}
  Event.where(property_id: 1).order(:visitor_id, occurred_at: :desc, id: :desc).pluck(:visitor_id, :id, :name).each do |v, id, name|
    seen[v] ||= { visitor_id: v, event_id: id, name: name }
  end
  seen.values.first(20)
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
