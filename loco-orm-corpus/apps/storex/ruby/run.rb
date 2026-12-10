# storex, ActiveRecord side (D2113). `ruby run.rb <sqlite-path|postgres-url> [Z01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Account < ActiveRecord::Base
  store :settings, accessors: [:color, :size], coder: JSON
  store_accessor :options, :language, :sound
  store :extras, coder: JSON
end

def named(n) = Account.find_by!(name: n)
def raw(id) = Account.connection.select_one("SELECT * FROM accounts WHERE id = #{id.to_i}")
def parsed(t) = t.nil? ? nil : (t.is_a?(String) ? JSON.parse(t) : t)
def na(why) = { "n_a" => why }

STEPS = {}

# Z01 a key written through its accessor: the others survive, the stored document is the store.
STEPS["Z01"] = lambda do
  a = named("seeded")
  a.update!(color: "blue")
  again = named("seeded")
  { color: again.color, size: again.size, raw: parsed(raw(a.id)["settings"]),
    from_blank: begin
      b = named("blank")
      b.update!(size: "S")
      [named("blank").size, named("blank").color, parsed(raw(b.id)["settings"])]
    end }
end

# Z02 the same on a json column.
STEPS["Z02"] = lambda do
  a = named("seeded")
  a.update!(language: "en")
  again = named("seeded")
  { language: again.language, sound: again.sound, raw: parsed(raw(a.id)["options"]),
    sound_false: begin
      a.update!(sound: false)
      [named("seeded").sound, parsed(raw(a.id)["options"])]
    end }
end

# Z03 dirty tracking of keys: the same value is no change.
STEPS["Z03"] = lambda do
  a = named("seeded")
  a.color = "blue"
  same = named("seeded")
  same.color = same.color
  changed = [a.color_changed?, a.color_was, a.color_change, a.size_changed?, a.settings_changed?]
  a.save!
  saved = [a.saved_change_to_color?, a.saved_change_to_color, a.color_before_last_save, a.saved_change_to_size?]
  { changed: changed, saved: saved, same_value: [same.color_changed?, same.settings_changed?, same.changed?] }
end

# Z04 a store with arbitrary keys: read, write, delete a key.
STEPS["Z04"] = lambda do
  a = named("seeded")
  a.extras["c"] = true
  a.extras.delete("a")
  a.save!
  again = named("seeded")
  { extras: again.extras, raw: parsed(raw(a.id)["extras"]), blank: named("blank").extras,
    dirty_in_place: begin
      b = named("seeded")
      b.extras["b"] = "y"
      [b.extras_changed?, b.changed?]
    end }
end

# Z05 replacing a whole store, and clearing it.
STEPS["Z05"] = lambda do
  a = named("seeded")
  a.settings = { "color" => "green" }
  a.save!
  replaced = [named("seeded").color, named("seeded").size, parsed(raw(a.id)["settings"])]
  a.settings = {}
  a.save!
  cleared = [named("seeded").color, parsed(raw(a.id)["settings"])]
  { replaced: replaced, cleared: cleared, blank_reads: [named("blank").color, named("blank").settings, named("blank").options, named("blank").language] }
end

# Z06 what a typed record does not have.
STEPS["Z06"] = lambda do
  raise "claim: stored_attributes lists the keys" unless Account.stored_attributes == { settings: [:color, :size], options: [:language, :sound] }
  a = named("seeded")
  raise "claim: indifferent access" unless a.settings[:color] == a.settings["color"]
  { stored_attributes: na("keys are the fields of the store's struct (or `Key` consts): there is no class-level list of them"),
    indifferent: na("a typed store reads a field; a dynamic store is a map with string keys") }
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
