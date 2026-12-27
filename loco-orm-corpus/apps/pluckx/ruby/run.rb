# pluckx, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
ar_connect(path)

class Category < ActiveRecord::Base
  has_many :items
end

class Item < ActiveRecord::Base
  belongs_to :category
end

STEPS = {}

STEPS["K01"] = lambda do
  Item.order(:id).pluck(:name, :qty, :active)
end

STEPS["K02"] = lambda do
  Item.order(:id).limit(5).pluck(:price, :weight, :made_on, :stocked_at, :active).map do |p, w, d, t, a|
    [p.to_f, w, d.to_s, t&.utc&.strftime("%Y-%m-%d %H:%M:%S"), a]
  end
end

STEPS["K03"] = lambda do
  { doubled: Item.order(:id).limit(4).pluck(Arel.sql("level * 2")),
    shout: Item.order(:id).limit(3).pluck(Arel.sql("upper(name)"), Arel.sql("level * 10")),
    grouped: Item.group(:kind).order(:kind).pluck(:kind, Arel.sql("count(*)")) }
end

STEPS["K04"] = lambda do
  { qualified: Item.joins(:category).where(active: true).order(:id).pluck("categories.name", "items.name"),
    plain: Item.joins(:category).where(categories: { name: "toys" }).order(:id).pluck(:name) }
end

STEPS["K05"] = lambda do
  Item.select(:kind).order(:id).limit(4).pluck(:name)
end

STEPS["K06"] = lambda do
  { kinds: Item.distinct.order(:kind).pluck(:kind),
    page: Item.distinct.order(:kind).limit(2).offset(1).pluck(:kind),
    levels: Item.distinct.order(level: :desc).pluck(:level) }
end

STEPS["K07"] = lambda do
  { top: Item.order(level: :desc).pick(:name),
    null_qty: Item.where(name: "saw").pick(:qty),
    none: Item.where(name: "nothing").pick(:name),
    inactive: Item.where(active: false).order(:id).ids,
    limited: Item.order(id: :desc).limit(3).ids,
    empty_ids: Item.where(kind: "wood").ids,
    empty_pluck: Item.where(kind: "wood").pluck(:name) }
end

STEPS["K08"] = lambda do
  toys = Category.find_by!(name: "toys")
  empty = Category.find_by!(name: "empty")
  { names: toys.items.order(:id).pluck(:name),
    kinds: toys.items.distinct.order(:kind).pluck(:kind),
    none: empty.items.pluck(:name),
    empty_ids: empty.items.ids }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
