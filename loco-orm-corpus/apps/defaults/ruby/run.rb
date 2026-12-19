# defaults, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [F01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

$ticket = 0

class Item < ActiveRecord::Base
  attribute :color, :string, default: "red"
  attribute :ticket, :string, default: -> { "T#{$ticket += 1}" }
end

class BigItem < ActiveRecord::Base
  self.table_name = "items"
  attribute :qty, :integer, default: 10
end

TOKEN = /\A[0-9a-f-]{32,36}\z/
def recent?(t) = !t.nil? && (Time.now.utc - t.utc).abs < 3600
def raw(id) = Item.connection.select_rows("select qty, status, note, token is not null, stamped_at is not null, total from items where id = #{id}").first.map { |v| v == true ? 1 : (v == false ? 0 : v) }
def view(i)
  { "name" => i.name, "qty" => i.qty, "status" => i.status, "note" => i.note, "total" => i.total,
    "token" => i.token.nil? ? nil : !!(i.token.to_s =~ TOKEN), "stamped" => i.stamped_at.nil? ? nil : recent?(i.stamped_at) }
end

STEPS = {}

# F01 new: schema defaults are there, function defaults and generated columns are not.
STEPS["F01"] = lambda do
  $ticket = 0
  i = Item.new
  v = view(i)
  v["color"] = i.color
  v["ticket"] = i.ticket
  v["persisted"] = i.persisted?
  v["count"] = Item.count
  v
end

# F02 create: the schema defaults apply, the database's function defaults and generated columns come back.
STEPS["F02"] = lambda do
  i = Item.create!(name: "a")
  { "created" => view(i), "reread" => view(Item.find(i.id)), "raw" => raw(i.id) }
end

# F03 an explicit nil beats the default.
STEPS["F03"] = lambda do
  i = Item.create!(name: "b", qty: nil, status: nil)
  { "created" => view(i), "raw" => raw(i.id) }
end

# F04 an attribute default overrides the schema default.
STEPS["F04"] = lambda do
  n = BigItem.new
  b = BigItem.create!(name: "c")
  { "new_qty" => n.qty, "created" => [b.qty, b.status, b.total], "raw" => raw(b.id) }
end

# F05 an update does not refresh a generated column; a reload does.
STEPS["F05"] = lambda do
  i = Item.create!(name: "d", qty: 3)
  before = i.total
  i.update!(qty: 4)
  stale = i.total
  i.reload
  { "before" => before, "after_update" => stale, "after_reload" => i.total, "raw" => raw(i.id) }
end

# F06 new does not save; save does.
STEPS["F06"] = lambda do
  n0 = Item.count
  i = Item.new(name: "e")
  n1 = Item.count
  i.save!
  { "before" => n1 - n0, "after" => Item.count - n0, "persisted" => i.persisted?, "view" => view(i) }
end

# F07 a proc default runs per instance.
STEPS["F07"] = lambda do
  $ticket = 0
  a = Item.new
  b = Item.new
  [a.ticket, b.ticket, a.ticket, Item.new.color]
end

# F08 the defaults a class reports.
STEPS["F08"] = lambda do
  d = Item.column_defaults
  { "item" => d.slice("name", "qty", "status", "note", "token", "stamped_at", "total", "color"),
    "big_qty" => BigItem.column_defaults["qty"] }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 80]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
