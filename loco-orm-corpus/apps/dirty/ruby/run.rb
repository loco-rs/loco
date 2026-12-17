# Dirty, ActiveRecord side (XF, D1865). `ruby run.rb <sqlite-path|pg-url> [DY01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "bigdecimal"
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

class Gadget < ActiveRecord::Base
  attribute :tags, :json
end

$sql = []
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  s = payload[:sql]
  $sql << s if s.start_with?("UPDATE ", "INSERT ")
end

# The column names an INSERT lists or an UPDATE sets, in order.
def columns(sql)
  if sql.start_with?("INSERT INTO ")
    rest = sql.delete_prefix("INSERT INTO ")
    inner = rest[(rest.index("(") + 1)...(rest.index(") VALUES") || rest.length)]
    { insert: inner.split(",").map { |c| c.strip.delete('"') } }
  else
    { update: sql.scan(/(?:SET |, )"(\w+)" = /).flatten }
  end
end

def take
  all = $sql
  $sql = []
  all.map { |s| columns(s) }
end

def gadget(id) = Gadget.find(id)

STEPS = {}

STEPS["DY01"] = lambda do
  g = gadget(1)
  g.name = "rooster"
  g.legs = 2
  g.color = "red"
  { changed: g.changed, has_changes_to_save: g.changed?, will_name: g.will_save_change_to_name?, will_legs: g.will_save_change_to_legs?,
    name_was: g.name_was, name_change: g.attribute_change_to_be_saved("name"), legs_change: g.attribute_change_to_be_saved("legs") }
end

STEPS["DY02"] = lambda do
  g = gadget(1)
  orig = g.name
  g.name = "x"
  g.name = orig
  d = gadget(1)
  d.legs = 3
  d.color = "blue"
  d.legs = gadget(1).legs
  { name_back: g.changed?, name_changed: g.changed, legs_back: d.changed }
end

STEPS["DY03"] = lambda do
  g = gadget(1)
  take
  g.update!(legs: 4, name: "hen2")
  partial = take
  gadget(1).update!(legs: 4)
  { partial: partial, same_value: take }
end

STEPS["DY04"] = lambda do
  g = gadget(1)
  g.update!(color: "red", price: BigDecimal("2.50"))
  saved = g.saved_changes?
  first = { saved: saved, color: g.saved_change_to_color?, color_change: g.saved_change_to_color,
            price_change: g.saved_change_to_price&.map { |d| format("%.2f", d) }, color_before: g.color_before_last_save,
            names: g.saved_changes.keys }
  g.update!(color: "red")
  first.merge(second_save_has_changes: g.saved_changes?)
end

STEPS["DY05"] = lambda do
  g = gadget(2)
  g.color = "pink"
  g.legs = 8
  g.price = BigDecimal("9.00")
  before = g.changed
  g.restore_color!
  one = g.changed
  g.restore_attributes
  { before: before, restore_color: one, restore_all: g.changed? }
end

STEPS["DY06"] = lambda do
  g = gadget(2)
  g.color = "pink"
  was = g.changed?
  g.reload
  { dirty: was, after_reload: g.changed?, color: gadget(2).color }
end

STEPS["DY07"] = lambda do
  g = gadget(1)
  same = gadget(1)
  same.price = same.price
  spelled = gadget(1)
  spelled.price = BigDecimal("2.500")
  other = gadget(1)
  other.price = BigDecimal("2.51")
  { same: same.changed?, same_value_other_scale: spelled.changed?, other: other.changed?, price: format("%.2f", g.price) }
end

STEPS["DY08"] = lambda do
  g = gadget(3)
  g.tags << 3
  same = gadget(3)
  { in_place: g.changed?, will_tags: g.will_save_change_to_tags?, same: same.changed? }
end

STEPS["DY09"] = lambda do
  take
  gadget(2).touch
  take
end

STEPS["DY10"] = lambda do
  take
  gadget(2).update_columns(color: "teal")
  take
end

STEPS["DY11"] = lambda do
  take
  Gadget.where(id: 3).update_all(legs: 6, active: false)
  take
end

STEPS["DY12"] = lambda do
  take
  g = Gadget.create!(name: "new", color: "white", legs: 1, price: BigDecimal("3.00"), active: true)
  insert = take
  { insert: insert, saved_change_keys: g.saved_changes.keys.sort, has_saved_changes: g.saved_changes? }
end

STEPS["DY13"] = lambda do
  before = gadget(1).color
  rolled = begin
    Gadget.transaction do
      gadget(1).update!(color: "rolled")
      raise ActiveRecord::Rollback
    end
    true
  end
  { before: before, rolled_back: !rolled.nil?, after: gadget(1).color }
end

STEPS["DY14"] = lambda do
  g = gadget(1)
  same_date = gadget(1)
  same_date.born = same_date.born
  other_date = gadget(1)
  other_date.born = Date.new(2020, 5, 2)
  same_bool = gadget(1)
  same_bool.active = same_bool.active
  flip = gadget(1)
  flip.active = !g.active
  { same_date: same_date.changed?, other_date: other_date.changed?, same_bool: same_bool.changed?, flipped: flip.changed? }
end

STEPS["DY15"] = lambda do
  Gadget.order(:id).map { |g| { id: g.id, name: g.name, color: g.color, legs: g.legs, price: format("%.2f", g.price), active: g.active } }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
