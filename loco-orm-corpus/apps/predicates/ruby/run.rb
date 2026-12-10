# Predicates, ActiveRecord side (D1905). `ruby run.rb <db> [P01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require_relative "../../stats"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

class Item < ActiveRecord::Base; end

def t = Item.arel_table
def ids(rel) = rel.order(:id).pluck(:id)
def lit(x) = Item.sanitize_sql_like(x, "!")
# contains / starts_with / ends_with: LIKE with the escape character `!` (case-sensitive form of `matches`)
def contains(x) = t[:name].matches("%#{lit(x)}%", "!", true)
def starts(x) = t[:name].matches("#{lit(x)}%", "!", true)
def ends(x) = t[:name].matches("%#{lit(x)}", "!", true)

STEPS = {}

STEPS["P01"] = lambda do
  { endless: ids(Item.where(a: 3..)), beginless: ids(Item.where(a: ..3)), beginless_excl: ids(Item.where(a: ...3)) }
end
STEPS["P02"] = -> { { closed: ids(Item.where(a: 2..5)), exclusive: ids(Item.where(a: 2...5)) } }
STEPS["P03"] = -> { { unbounded: ids(Item.where(a: nil..nil)), strings: ids(Item.where(name: "a"..."c")) } }
STEPS["P04"] = -> { { not_closed: ids(Item.where.not(a: 2..5)), not_endless: ids(Item.where.not(a: 3..)) } }
STEPS["P05"] = -> { ids(Item.where.not(a: [1, 2])) }
STEPS["P06"] = lambda do
  { not_one_or_nil: ids(Item.where.not(a: [1, nil])), not_nil_only: ids(Item.where.not(a: [nil])), not_nil: ids(Item.where.not(a: nil)) }
end
STEPS["P07"] = -> { ids(Item.where.not(a: nil, b: 1)) }
STEPS["P08"] = -> { { nand: ids(Item.where.not(a: 2, b: 2)), chained: ids(Item.where.not(a: 2).where.not(b: 2)) } }
STEPS["P09"] = lambda do
  { plain: ids(Item.where(a: 2).or(Item.where(b: 1))),
    common: ids(Item.where(a: 2, b: 2).or(Item.where(a: 2, b: nil))) }
end
STEPS["P10"] = -> { ids(Item.where(a: 2).or(Item.where(a: 3)).where(b: nil)) }
STEPS["P11"] = lambda do
  { not_then_or: ids(Item.where.not(a: 2).or(Item.where(b: 3))),
    or_then_not: ids(Item.where(a: 2).or(Item.where(a: 3)).where.not(b: 2)) }
end
STEPS["P12"] = lambda do
  { and: ids(Item.where(a: 2..).and(Item.where(b: ..1))),
    not_group: ids(Item.where(t[:a].eq(2).or(t[:b].eq(1)).not)) }
end
STEPS["P13"] = lambda do
  { one_and_nil: ids(Item.where(a: [1, nil])), nil_only: ids(Item.where(a: [nil])), empty: ids(Item.where(a: [])),
    plain: ids(Item.where(a: [1, 2, 3])), two_and_nil: ids(Item.where(a: [2, 3, nil])) }
end
STEPS["P14"] = lambda do
  { percent: ids(Item.where(contains("%"))), underscore: ids(Item.where(contains("_"))), backslash: ids(Item.where(contains("\\"))),
    bang: ids(Item.where(starts("!"))), lead_percent: ids(Item.where(starts("%"))),
    trail_underscore: ids(Item.where(ends("_"))), quote: ids(Item.where(contains("'"))) }
end
STEPS["P15"] = lambda do
  { wild: ids(Item.where(t[:name].matches("a_b", nil, true))),
    percent_wild: ids(Item.where(t[:name].matches("%\\%%", nil, true))),
    escaped: ids(Item.where(t[:name].matches("100!%", "!", true))),
    escaped_underscore: ids(Item.where(t[:name].matches("a!_b", "!", true))) }
end
STEPS["P16"] = lambda do
  { ilike_upper: ids(Item.where(t[:name].matches("PLAIN"))), ilike_prefix: ids(Item.where(t[:name].matches("P%"))) }
end
STEPS["P17"] = lambda do
  { not_like: ids(Item.where(t[:name].does_not_match("%\\%%", nil, true))),
    not_ilike: ids(Item.where(t[:name].does_not_match("%A%"))) }
end
STEPS["P18"] = lambda do
  { range_and_nil_b: ids(Item.where(a: 2.., b: nil)),
    list_or_range: ids(Item.where(a: [1, 6]).or(Item.where(b: ..1))),
    not_name_list: ids(Item.where.not(name: ["plain", nil])) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
