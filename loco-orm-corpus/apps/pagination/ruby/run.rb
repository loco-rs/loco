# pagination, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [P01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Item < ActiveRecord::Base
end

def na(why) = { "n_a" => why }
def ids(rel) = rel.pluck(:id)

STEPS = {}

# P01 offset without limit.
STEPS["P01"] = lambda do
  o = ->(n) { ids(Item.order(:id).offset(n)) }
  { "o20" => o.(20), "o0_len" => o.(0).size, "o24" => o.(24), "o25" => o.(25), "o30" => o.(30) }
end

# P02 limit(0).
STEPS["P02"] = lambda do
  r = Item.order(:id).limit(0)
  { "rows" => ids(r), "load_size" => r.to_a.size, "count" => r.count, "exists" => r.exists?,
    "sum" => Item.limit(0).sum(:grp), "first" => Item.order(:id).limit(0).first&.id }
end

# P03 negative limit and offset: Rails sends them; the dialects disagree.
STEPS["P03"] = lambda do
  neg = lambda do |rel|
    rel.pluck(:id).size
  rescue ActiveRecord::StatementInvalid
    "error"
  end
  lim = neg.(Item.order(:id).limit(-1))
  off = neg.(Item.order(:id).limit(5).offset(-3))
  if DIALECT == :sqlite
    raise "claim: sqlite reads a negative limit as unlimited" unless lim == 25
  else
    raise "claim: postgres refuses a negative limit" unless lim == "error"
  end
  na("limit and offset are unsigned in Rust; Rails sends a negative one (SQLite: unlimited, PostgreSQL: error)")
end

# P04 limit with offset.
STEPS["P04"] = lambda do
  p = ->(l, o) { ids(Item.order(:id).limit(l).offset(o)) }
  { "mid" => p.(5, 10), "partial" => p.(5, 22), "past" => p.(5, 25), "big" => p.(100, 0).size,
    "one" => p.(1, 24), "limit_only" => p.(3, 0) }
end

# P05 keyset pages.
STEPS["P05"] = lambda do
  pages = []
  last = 0
  loop do
    page = ids(Item.where("id > ?", last).order(:id).limit(7))
    break if page.empty?
    pages << page
    last = page.last
  end
  desc = []
  last = 26
  loop do
    page = ids(Item.where("id < ?", last).order(id: :desc).limit(10))
    break if page.empty?
    desc << page
    last = page.last
  end
  comp = []
  cursor = nil
  loop do
    rel = Item.order(:grp, :id).limit(6)
    rel = rel.where("grp > :g OR (grp = :g AND id > :i)", g: cursor[0], i: cursor[1]) if cursor
    rows = rel.pluck(:grp, :id)
    break if rows.empty?
    comp << rows.map { |g, i| [g, i] }
    cursor = rows.last
  end
  { "asc" => pages, "desc" => desc, "composite" => comp }
end

# P06 in_batches.
STEPS["P06"] = lambda do
  b = ->(**o) { Item.in_batches(**o).map { |rel| rel.pluck(:id) } }
  { "of10" => b.(of: 10), "of25" => b.(of: 25), "of30" => b.(of: 30),
    "range" => b.(of: 4, start: 8, finish: 17),
    "desc" => b.(of: 10, order: :desc), "desc_range" => b.(of: 4, start: 5, finish: 14, order: :desc),
    "limited" => Item.order(:id).limit(6).in_batches(of: 4).map { |rel| rel.pluck(:id) },
    "filtered" => Item.where(grp: 1).in_batches(of: 3).map { |rel| rel.pluck(:id) },
    "loaded" => Item.in_batches(of: 10, load: true).map { |rel| rel.records.size } }
end

# P07 find_each, each_slice, find_in_batches.
STEPS["P07"] = lambda do
  slices = Item.find_each(batch_size: 7).each_slice(3).map { |s| s.map(&:id) }
  batches = []
  Item.find_in_batches(batch_size: 10) { |g| batches << g.map(&:id).size }
  ranged = []
  Item.find_each(start: 5, finish: 9, batch_size: 2) { |r| ranged << r.id }
  desc = []
  Item.find_each(batch_size: 10, order: :desc) { |r| desc << r.id }
  { "slices" => slices, "batches" => batches, "ranged" => ranged, "desc_first" => desc.first(3), "desc_n" => desc.size }
end

# P08 count on a limited relation.
STEPS["P08"] = lambda do
  {
    "limit5" => Item.limit(5).count, "limit_offset" => Item.limit(5).offset(22).count, "limit0" => Item.limit(0).count,
    "offset20" => Item.offset(20).count, "offset25" => Item.offset(25).count,
    "name" => Item.limit(5).count(:name), "grp_distinct" => Item.select(:grp).distinct.count,
    "grp_distinct_limit" => Item.select(:grp).distinct.limit(3).count,
    "sum_limit" => Item.limit(5).sum(:grp), "sum_offset" => Item.offset(1).sum(:grp),
    "max_limit0" => Item.limit(0).maximum(:grp), "max_offset" => Item.offset(2).maximum(:grp),
    "avg_limit0" => Item.limit(0).average(:grp), "avg_limit" => Item.limit(2).average(:grp)&.to_f, "sum_all" => Item.sum(:grp),
    "exists_off24" => Item.offset(24).exists?, "exists_off25" => Item.offset(25).exists?,
    "ordered_limit" => Item.order(:name).limit(4).count
  }
end

# P09 in_batches delete_all (destructive: last).
STEPS["P09"] = lambda do
  a = Item.where("id <= 10").in_batches(of: 4).delete_all
  b = Item.in_batches(of: 5, start: 21).delete_all
  c = Item.order(:id).limit(2).in_batches(of: 1).delete_all
  { "first" => a, "tail" => b, "limited" => c, "left" => ids(Item.order(:id)) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 100]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
