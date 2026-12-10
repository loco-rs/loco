# Aggregatesx, ActiveRecord side (XF, D2506). `ruby run.rb <sqlite-path|pg-url> [AG01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares the model.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

NOW = Time.utc(2026, 12, 10, 12, 0, 0)
class << Time
  def now(**) = NOW.dup
end

class Entry < ActiveRecord::Base
end

def fx(v, n) = v.nil? ? nil : format("%.#{n}f", v)
def num(v) = v.nil? ? nil : v.to_i

STEPS = {}

STEPS["AG01"] = lambda do
  {
    qty: fx(Entry.average(:qty), 6), price: fx(Entry.average(:price), 6), ratio: fx(Entry.average(:ratio), 6),
    qty_dec: fx(Entry.average(:qty), 6), price_dec: fx(Entry.average(:price), 6),
    where: fx(Entry.where(grp: "a").average(:qty), 6)
  }
end

STEPS["AG02"] = lambda do
  {
    qty: [Entry.minimum(:qty), Entry.maximum(:qty)],
    price: [fx(Entry.minimum(:price), 2), fx(Entry.maximum(:price), 2)],
    ratio: [fx(Entry.minimum(:ratio), 3), fx(Entry.maximum(:ratio), 3)],
    born: [Entry.minimum(:born).to_s, Entry.maximum(:born).to_s],
    label: [Entry.minimum(:label), Entry.maximum(:label)],
    grp: [Entry.minimum(:grp), Entry.maximum(:grp)]
  }
end

STEPS["AG03"] = lambda do
  {
    qty: Entry.sum(:qty), price: fx(Entry.sum(:price), 2), ratio: fx(Entry.sum(:ratio), 3),
    expr: fx(Entry.sum("qty * price"), 2), scaled: fx(Entry.where(grp: "b").sum("price * 2"), 2)
  }
end

STEPS["AG04"] = lambda do
  {
    all: Entry.count(:all), qty: Entry.count(:qty), label: Entry.count(:label),
    distinct_grp: Entry.distinct.count(:grp), distinct_label: Entry.distinct.count(:label),
    sum_distinct_qty: Entry.distinct.sum(:qty), avg_distinct_qty: fx(Entry.distinct.average(:qty), 6),
    distinct_sum_qty: Entry.distinct.sum(:qty)
  }
end

STEPS["AG05"] = lambda do
  all = Entry.group(:grp).order(:grp).count(:all)
  qty = Entry.group(:grp).order(:grp).count(:qty)
  {
    by_grp: all.keys.map { |g| [g, all[g], qty[g]] },
    busy: Entry.group(:grp).having("COUNT(*) > 2").order(:grp).count(:all).to_a,
    by_qty: Entry.group(:grp).having("COUNT(qty) >= 2").order(:grp).count(:qty).to_a,
    pairs: Entry.group(:grp, :sub).order(:grp, :sub).count(:all).map { |(g, s), c| [g, s, c] }
  }
end

STEPS["AG06"] = lambda do
  q = Entry.where(id: 0)
  {
    count: q.count, count_qty: q.count(:qty), sum_qty: q.sum(:qty), sum_price: fx(q.sum(:price), 2),
    avg: fx(q.average(:qty), 6), min: q.minimum(:qty), max_price: fx(q.maximum(:price), 2),
    max_born: q.maximum(:born)&.to_s, max_label: q.maximum(:label)
  }
end

STEPS["AG07"] = lambda do
  avg = Entry.group(:grp).average(:qty)
  min = Entry.group(:grp).minimum(:price)
  max = Entry.group(:grp).maximum(:born)
  sum = Entry.group(:grp).sum(:qty)
  avg.keys.sort.map { |g| [g, fx(avg[g], 6), fx(min[g], 2), max[g].to_s, sum[g]] }
end

STEPS.each do |id, fn|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: fn.call })
end
