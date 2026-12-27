# Dirtyx2, ActiveRecord side (D2802). `ruby run.rb <db> [D01 ..]` prints one {"step","value"} line per step.
require "active_record"
require "bigdecimal"
require "json"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Note < ActiveRecord::Base
  attribute :meta, :json
  attribute :list, :json
end

def note(id) = Note.find(id)
def raw(id) = Note.connection.select_rows("SELECT title, body, score, ratio, price, meta, list, done, due FROM notes WHERE id = #{id}").first.each_with_index.map { |v, i| i == 7 && !v.nil? ? (v == true || v == 1) : v }.map { |v| v.is_a?(Hash) || v.is_a?(Array) ? JSON.generate(v) : fmt(v.is_a?(String) && v =~ /\A\d+\.\d+\z/ ? v.to_f : v) }
def fmt(v) = v.is_a?(BigDecimal) ? v.to_f : (v.respond_to?(:iso8601) ? v.iso8601 : v)
# attribute => [was, now], JSON-friendly.
def ch(h) = h.transform_values { |a| a.map { |v| fmt(v) } }.sort.to_h
def pair(a) = a&.map { |v| fmt(v) }

STEPS = {}

# D01 changes_to_save and its friends after assigning several attributes.
STEPS["D01"] = lambda do
  n = note(1)
  n.title = "gamma"
  n.score = 10
  n.body = n.body
  { has: n.has_changes_to_save?, names: n.changed_attribute_names_to_save.sort, changed: n.changed.sort, to_save: ch(n.changes_to_save),
    changes: ch(n.changes), any: n.changed? }
end

# D02 attributes_in_database and attribute_in_database: the stored values of the changed attributes only.
STEPS["D02"] = lambda do
  n = note(1)
  n.title = "gamma"
  n.score = 10
  { in_db: n.attributes_in_database.transform_values { |v| fmt(v) }.sort.to_h, one: [n.attribute_in_database(:title), n.attribute_in_database(:body), n.attribute_in_database(:score)],
    was: [n.title_was, n.title_in_database, n.score_was], will: [n.will_save_change_to_title?, n.will_save_change_to_body?] }
end

# D03 will_save_change_to_attribute? with from: and to:.
STEPS["D03"] = lambda do
  n = note(1)
  n.score = 5
  { plain: n.will_save_change_to_score?, from: [n.will_save_change_to_score?(from: 3), n.will_save_change_to_score?(from: 4)],
    to: [n.will_save_change_to_score?(to: 5), n.will_save_change_to_score?(to: 6)], both: [n.will_save_change_to_score?(from: 3, to: 5), n.will_save_change_to_score?(from: 3, to: 6)],
    changed_from_to: [n.score_changed?(from: 3, to: 5), n.score_changed?(from: 5)] }
end

# D04 restore_attributes: all, a list, one; restore_attribute! of an unchanged one.
STEPS["D04"] = lambda do
  n = note(1)
  n.title = "x"; n.score = 9; n.body = "z"
  n.restore_attributes([:title])
  after_one = [n.title, n.changed.sort]
  n.restore_score!
  after_two = [n.score, n.changed.sort]
  n.restore_attributes
  { after_one: after_one, after_two: after_two, all: [n.body, n.changed], untouched: n.restore_body! }
end

# D05 clear_attribute_changes keeps the in-memory value but drops it from the pending write.
STEPS["D05"] = lambda do
  n = note(1)
  n.title = "kept"; n.score = 8
  n.clear_attribute_changes([:title])
  state = [n.title, n.changed.sort, n.title_changed?]
  n.save!
  { state: state, saved: n.saved_changes.keys.sort, raw: raw(1) }
end

# D06 a string changed "in place" (the original is still the stored one).
STEPS["D06"] = lambda do
  n = note(1)
  n.title << "!"
  n.body = n.body + " more"
  { changed: n.changed.sort, title_was: n.title_was, change: n.title_change.map(&:dup), back: (n.title.chomp!("!"); [n.title_changed?, n.changed.sort]) }
end

# D07 JSON: in place, key order, nested arrays, nil to empty.
STEPS["D07"] = lambda do
  n = note(1)
  n.meta["c"] = 3
  a = [n.meta_changed?, n.meta_was]
  n.restore_meta!
  n.meta = { "b" => [1, 2], "a" => 1 }
  b = [n.meta_changed?, n.changed]
  n.meta = { "a" => 1, "b" => [2, 1] }
  c = [n.meta_changed?, n.meta_change]
  m = note(3)
  m.meta = nil
  e = note(2)
  e.meta = {}
  { in_place: a, same_reordered_keys: b, array_order: c, empty_to_nil: [m.meta_changed?, m.meta_change], nil_to_empty: [e.meta_changed?, e.meta_change] }
end

# D08 a JSON array: push, pop back, replace with equal.
STEPS["D08"] = lambda do
  n = note(1)
  n.list << "z"
  a = Marshal.load(Marshal.dump([n.list_changed?, n.list_was, n.list_change]))
  n.list.pop
  b = [n.list_changed?, n.changed]
  n.list = %w[x y]
  c = n.list_changed?
  n.list = %w[y x]
  { push: a, back: b, same: c, reordered: [n.list_changed?, n.list_change] }
end

# D09 saved_changes after a save, and on the same record after a reload (empty).
STEPS["D09"] = lambda do
  n = note(1)
  n.update!(title: "delta", score: 4)
  saved = [ch(n.saved_changes), n.saved_change_to_title?, n.saved_change_to_title, n.title_before_last_save, n.saved_change_to_body?]
  n.reload
  { saved: saved, after_reload: [n.saved_changes, n.saved_change_to_title?, n.saved_change_to_title, n.title_before_last_save, n.previous_changes, n.changed] }
end

# D10 saved_change_to_attribute? with from:/to:, previously_changed?, previously_was.
STEPS["D10"] = lambda do
  n = note(1)
  n.update!(score: 11)
  { to: [n.saved_change_to_score?(to: 11), n.saved_change_to_score?(to: 3)], from: [n.saved_change_to_score?(from: 3), n.saved_change_to_score?(from: 4)],
    prev: [n.score_previously_changed?, n.score_previously_changed?(from: 3, to: 11), n.score_previously_was, n.title_previously_changed?, n.title_previously_was] }
end

# D11 numbers: the same value in another type is no change; a different one is.
STEPS["D11"] = lambda do
  n = note(1)
  n.score = 3; a = n.score_changed?
  n.score = 4; b = [n.score_changed?, n.score_change]
  n.restore_score!
  n.ratio = 0.5; c = n.ratio_changed?
  n.ratio = 0.5000000001; d = n.ratio_changed?
  n.restore_ratio!
  n.price = BigDecimal("1.5"); e = n.price_changed?
  n.price = BigDecimal("1.50"); f = n.price_changed?
  n.price = BigDecimal("1.501"); g = [n.price_changed?, pair(n.price_change)]
  { int_same: a, int_other: b, float_same: c, float_close: d, dec_short: e, dec_same: f, dec_more: g }
end

# D12 strings and nil: "" is not nil.
STEPS["D12"] = lambda do
  n = note(1)
  n.title = ""
  a = [n.title_changed?, n.title_change]
  n.title = nil
  b = [n.title_changed?, n.title_change]
  m = note(3)
  m.title = ""
  c = [m.title_changed?, m.title_change]
  m.title = nil
  d = m.title_changed?
  { to_empty: a, to_nil: b, nil_to_empty: c, nil_back: d }
end

# D13 booleans and nil.
STEPS["D13"] = lambda do
  n = note(1)
  out = {}
  n.done = false; out["false_again"] = n.done_changed?
  n.done = true; out["to_true"] = [n.done_changed?, n.done_change]
  n.done = nil; out["to_nil"] = [n.done_changed?, n.done_change]
  m = note(3)
  m.done = nil; out["nil_again"] = m.done_changed?
  m.done = false; out["nil_to_false"] = [m.done_changed?, m.done_change]
  out
end

# D14 dates.
STEPS["D14"] = lambda do
  n = note(1)
  n.due = Date.new(2026, 1, 15); a = n.due_changed?
  n.due = Date.new(2026, 1, 16); b = [n.due_changed?, pair(n.due_change)]
  n.due = nil; c = [n.due_changed?, pair(n.due_change)]
  m = note(2)
  m.due = Date.new(2026, 3, 1); d = [m.due_changed?, pair(m.due_change)]
  { same: a, other: b, nil: c, nil_to_date: d }
end

# D15 a new record: every assigned attribute is a change, the id appears after the save.
STEPS["D15"] = lambda do
  n = Note.new(title: "new", body: "b", score: 1, ratio: 0.0, price: 1)
  before = [n.new_record?, n.changed.sort, n.changes_to_save.keys.sort, n.title_change]
  n.save!
  { before: before, saved: n.saved_changes.keys.sort, id_change: n.saved_change_to_id.map { |v| v.nil? ? nil : 1 }, after: [n.changed, n.changes_to_save, n.has_changes_to_save?] }
end

# D16 a save with nothing to save clears the previous saved changes; assigning the held values is no change.
STEPS["D16"] = lambda do
  n = note(1)
  n.update!(score: 12)
  first = n.saved_changes.keys
  n.save!
  second = [n.saved_changes, n.saved_change_to_score?, n.previous_changes]
  n.score = 12; n.title = "alpha"; n.body = "first body"
  { first: first, second: second, no_op: [n.changed?, n.changes_to_save] }
end

# D17 clear_changes_information keeps the values in memory, drops every pending write; a save then writes nothing.
STEPS["D17"] = lambda do
  n = note(1)
  n.title = "memory"; n.score = 99
  n.clear_changes_information
  state = [n.title, n.score, n.changed, ch(n.changes), n.saved_changes, n.changes_to_save]
  n.save!
  { state: state, saved: n.saved_changes.keys, raw: raw(1) }
end

# D18 attribute_will_change!: the unchanged attribute is a change with the same value, and the save writes it.
STEPS["D18"] = lambda do
  n = note(1)
  n.title_will_change!
  state = [n.changed, n.has_changes_to_save?, ch(n.changes), n.will_save_change_to_title?]
  n.save!
  { state: state, saved: ch(n.saved_changes), after: [n.changed, n.saved_change_to_title?] }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
