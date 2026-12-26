# attrapi2, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Doc < ActiveRecord::Base; end

$writes = []
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, p|
  sql = p[:sql].to_s
  $writes << sql if sql.start_with?("UPDATE", "INSERT")
end

def columns_of(sql)
  return nil unless sql
  if sql.start_with?("UPDATE")
    sql[/SET (.*?) WHERE/m, 1].scan(/"(\w+)" =/).flatten
  else
    sql[/\((.*?)\) VALUES/m, 1].delete('"').split(", ")
  end
end

def saving
  $writes.clear
  yield
  [$writes.size, columns_of($writes.first)]
end

STEPS = {}

STEPS["Y01"] = lambda do
  d = Doc.find(1)
  d.title_will_change!
  changed = d.changed
  writes, cols = saving { d.save }
  { changed: changed, writes: writes, columns: cols, after: d.changed }
end

STEPS["Y02"] = lambda do
  d = Doc.find(1)
  d.title = "changed"
  d.clear_attribute_changes([:title])
  writes, cols = saving { d.save }
  { title: d.title, changed: d.changed?, writes: writes, columns: cols, stored: Doc.find(1).title }
end

STEPS["Y03"] = lambda do
  created = nil
  writes, cols = saving { created = Doc.create!(title: "new", body: "x", qty: 5) }
  on_create = created.saved_changes.except("id")
  created.update!(qty: 6)
  on_update = created.saved_changes.keys
  created.body_will_change!
  created.save
  on_forced = created.saved_changes.keys
  { create_columns: cols, on_create: on_create, on_update: on_update, on_forced: on_forced }
end

STEPS["Y04"] = lambda do
  d = Doc.find(2)
  d.title = "x"
  d.qty_will_change!
  before = [d.changed, d.title, d.qty]
  d.restore_attributes(["title"])
  mid = [d.changed, d.title]
  d.restore_attributes
  { before: before, mid: mid, after: [d.changed, d.title, d.changed?] }
end

STEPS["Y05"] = lambda do
  d = Doc.find(2)
  d.update!(qty: 9)
  after = [d.saved_changes.size, d.changed?]
  writes, = saving { d.save }
  { after: after, second_save_writes: writes }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
