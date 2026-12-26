# Geodata, ActiveRecord side (XF, D1837). `ruby run.rb <sqlite-path|pg-url> [GD01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "bigdecimal"
require "json"
require "securerandom"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Region < ActiveRecord::Base
  has_many :sites
  # `kind` is a plain string column here; the kinds are the closed set the migration checks.
end
class Site < ActiveRecord::Base
  belongs_to :region
end

def n_a
  { n_a: "sqlite" }
end

# AR reads inet/cidr as IPAddr: print address and prefix the way the Loco side does.
def net_s(ip)
  "#{ip}/#{ip.prefix}"
end

def json_doc(v)
  v.is_a?(String) ? JSON.parse(v) : v
end

STEPS = {}

STEPS["GD01"] = lambda do
  [["Greenmoor", "park", 0, { "tier" => "silver", "rank" => 3 }],
   ["Hollow Lake", "lake", 40, { "tier" => "gold", "rank" => 4 }],
   ["Iron Hill", "peak", 5, { "tier" => "bronze" }],
   ["Jadeport", "city", 210_000, { "tier" => "gold", "rank" => 1 }]].each do |name, kind, pop, meta|
    Region.create!(name: name, kind: kind, pop: pop, meta: meta)
  end
  Region.group(:kind).order(:kind).count.to_a
end

STEPS["GD02"] = lambda do
  Region.group(:kind).having("count(*) > 1").order(:kind).pluck(:kind, Arel.sql("count(*)"), Arel.sql("sum(pop)"))
end

STEPS["GD03"] = lambda do
  { band: Region.where(pop: 10..100_000).order(pop: :desc, name: :asc).pluck(:name, :pop),
    kinds: Region.distinct.order(:kind).pluck(:kind) }
end

STEPS["GD04"] = lambda do
  { sum: Region.sum(:pop), min: Region.minimum(:pop), max: Region.maximum(:pop),
    avg: format("%.2f", Region.average(:pop).round(2)), kinds: Region.distinct.count(:kind) }
end

STEPS["GD05"] = lambda do
  if IS_PG
    tier = "meta->>'tier'"
    rank = "(meta->>'rank')::float8"
  else
    tier = "json_extract(meta, '$.tier')"
    rank = "json_extract(meta, '$.rank')"
  end
  names = ->(sql) { Region.where(sql).order(:id).pluck(:name) }
  { gold: names.call("#{tier} = 'gold'"), rank_ge_3: names.call("#{rank} >= 3"),
    untiered: names.call("#{tier} IS NULL") }
end

STEPS["GD06"] = lambda do
  next n_a unless IS_PG

  [[1, "gate", %w[entry ticket], [3, 5], "10.1.2.7", "10.1.2.0/24", "00000000-0000-4000-8000-000000000003", { "tier" => "gold", "open" => true }, "calm"],
   [1, "plaza", %w[square wifi], [4], "10.1.3.9", "10.1.3.0/24", "00000000-0000-4000-8000-000000000001", { "tier" => "gold", "open" => false }, "busy"],
   [2, "dock", %w[water wifi], [5, 5, 1], "192.168.0.20", "192.168.0.0/16", "00000000-0000-4000-8000-000000000002", { "tier" => "silver" }, "busy"],
   [3, "trail", %w[hike], [2], "172.16.5.1", "172.16.0.0/12", "00000000-0000-4000-8000-000000000006", { "tier" => "bronze", "open" => true }, "closed"],
   [4, "pier", %w[water ticket], [], "10.1.2.200", "10.1.2.0/24", "00000000-0000-4000-8000-000000000005", { "tier" => "silver", "open" => true }, "calm"],
   [5, "hut", %w[hike entry], [1, 2, 3], "2001:db8::5", "2001:db8::/32", "00000000-0000-4000-8000-000000000004", { "tier" => "gold" }, "busy"]].each do |r, l, tags, scores, addr, net, token, attrs, mood|
    Site.create!(region_id: r, label: l, tags: tags, scores: scores, addr: addr, net: net, token: token, attrs: attrs, mood: mood)
  end
  Site.order(:id).map do |s|
    { id: s.id, region: s.region_id, label: s.label, tags: s.tags, scores: s.scores, addr: net_s(s.addr),
      net: net_s(s.net), token: s.token, attrs: json_doc(s.attrs), mood: s.mood }
  end
end

STEPS["GD07"] = lambda do
  next n_a unless IS_PG

  pick = ->(rel) { rel.order(:id).pluck(:id) }
  { wifi: pick.call(Site.where("tags @> ARRAY['wifi']::text[]")),
    water_wifi: pick.call(Site.where("tags @> ARRAY['water','wifi']::text[]")),
    any_hike_entry: pick.call(Site.where("tags && ARRAY['hike','entry']::text[]")),
    score_5: pick.call(Site.where("5 = ANY(scores)")),
    no_scores: pick.call(Site.where(scores: [])) }
end

STEPS["GD08"] = lambda do
  next n_a unless IS_PG

  pick = ->(rel) { rel.order(:id).pluck(:id) }
  { in_10_1_2: pick.call(Site.where("addr <<= '10.1.2.0/24'::cidr")),
    in_10: pick.call(Site.where("addr <<= '10.0.0.0/8'::cidr")),
    net_holds: pick.call(Site.where("net >>= '10.1.3.9'::inet")),
    masklen: Site.order(:id).pluck(:id, Arel.sql("masklen(net)")) }
end

STEPS["GD09"] = lambda do
  next n_a unless IS_PG

  pick = ->(rel) { rel.order(:id).pluck(:id) }
  { open: pick.call(Site.where("attrs::jsonb @> ?::jsonb", { open: true }.to_json)),
    gold_open: pick.call(Site.where("attrs::jsonb @> ?::jsonb", { tier: "gold", open: true }.to_json)),
    tiers: Site.group(Arel.sql("attrs->>'tier'")).having("count(*) >= 2").order(Arel.sql("attrs->>'tier'"))
               .pluck(Arel.sql("attrs->>'tier'"), Arel.sql("count(*)")) }
end

STEPS["GD10"] = lambda do
  next n_a unless IS_PG

  Site.group(:mood).having("count(*) >= 2").order(:mood).pluck(:mood, Arel.sql("count(*)"), Arel.sql("count(distinct region_id)"))
end

STEPS["GD11"] = lambda do
  next n_a unless IS_PG

  Site.order(:token).pluck(:token, :addr, :tags, :scores).map { |t, a, g, s| [t, net_s(a), g, s] }
end

STEPS["GD12"] = lambda do
  next n_a unless IS_PG

  Site.find(1).update!(scores: [9, 9], mood: "closed")
  n = Site.where("tags && ARRAY['water']::text[]").update_all(mood: "closed")
  { updated: n, moods: Site.order(:id).map { |s| [s.id, s.mood, s.scores] } }
end

STEPS["GD13"] = lambda do
  next n_a unless IS_PG

  Site.joins(:region).order("regions.name", "sites.label").pluck("regions.name", "sites.label", "sites.mood")
end

STEPS["GD14"] = lambda do
  next n_a unless IS_PG

  Site.joins(:region).group("sites.mood").order("sites.mood").pluck("sites.mood", Arel.sql("sum(regions.pop)"), Arel.sql("count(*)"))
end

STEPS["GD15"] = lambda do
  next n_a unless IS_PG

  before = Site.count
  gone = Site.where("tags && ARRAY['hike']::text[]").delete_all
  { before: before, deleted: gone, after: Site.count }
end

STEPS["GD16"] = lambda do
  { regions: Region.count, by_kind: Region.group(:kind).order(:kind).count.to_a, sites: IS_PG ? Site.count : n_a }
end

# GD17: scalars out of a json (not jsonb) column: a number written 1e2 and a duplicate key.
STEPS["GD17"] = lambda do
  if IS_PG
    num = "(meta::jsonb ->> 'n')::float8"
    dup = "meta::jsonb ->> 'dup'"
  else
    num = "json_extract(meta, '$.n')"
    dup = "json_extract(meta, '$.dup')"
  end
  { number: Region.where(name: "Gull Bay").pick(Arel.sql(num)), dup: Region.where(name: "Heron Bay").pick(Arel.sql(dup)) }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
