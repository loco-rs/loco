# serializex2, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [S01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "yaml"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class CsvCoder
  def self.dump(v) = v.nil? ? nil : v.join(",")
  def self.load(s) = s.nil? ? [] : s.split(",")
end

class Profile < ActiveRecord::Base
  serialize :prefs, type: Hash, coder: JSON
  serialize :tags, type: Array, coder: JSON
  serialize :notes, type: Hash, coder: YAML
  serialize :csv, coder: CsvCoder
  store :settings, accessors: [:color, :homepage], coder: JSON
  store_accessor :options, :language, prefix: true
  store_accessor :options, :sound, suffix: :pref
  attribute :meta, :json
end

def named(n) = Profile.find_by!(name: n)
def raw(id) = Profile.connection.select_one("SELECT * FROM profiles WHERE id = #{id.to_i}")
def parsed(t) = t.nil? ? nil : JSON.parse(t)

STEPS = {}

STEPS["V01"] = lambda do
  doc = { "theme" => "dark", "n" => 1, "ratio" => 1.5, "on" => true, "off" => nil, "list" => [1, "two", [3]], "nested" => { "a" => { "b" => [] } } }
  p = Profile.create!(name: "v01", prefs: doc)
  { "loaded" => named("v01").prefs, "stored" => raw(p.id)["prefs"] }
end

STEPS["V02"] = lambda do
  p = Profile.create!(name: "v02", notes: { "a" => 1, "b" => ["x", "z"], "c" => { "d" => "e" } })
  { "loaded" => named("v02").notes, "blank" => named("blank").notes, "stored_parsed" => YAML.safe_load(raw(p.id)["notes"]) }
end

STEPS["V03"] = lambda do
  p = Profile.create!(name: "v03")
  Profile.connection.execute("UPDATE profiles SET prefs = '[1,2]' WHERE id = #{p.id}")
  mismatch = begin
    Profile.find(p.id).prefs
    false
  rescue ActiveRecord::SerializationTypeMismatch
    true
  end
  { "mismatch" => mismatch }
end

STEPS["V04"] = lambda do
  a = Profile.create!(name: "v04a")
  b = Profile.create!(name: "v04b")
  first = Profile.find(a.id)
  second = Profile.find(b.id)
  first.tags << "x"
  { "first" => first.tags, "second" => second.tags, "again" => Profile.find(b.id).tags }
end

STEPS["V05"] = lambda do
  mutated = named("seeded")
  mutated.prefs["n"] = 2
  reverted = named("seeded")
  reverted.prefs["n"] = 2
  reverted.prefs.delete("n")
  nested = named("seeded")
  nested.prefs["deep"] = { "a" => [1] }
  { "mutated" => mutated.changed?, "reverted" => reverted.changed?, "nested" => nested.changed?, "was" => mutated.prefs_was }
end

STEPS["V06"] = lambda do
  seeded = named("seeded")
  r = raw(seeded.id)
  rb = raw(named("blank").id)
  { "prefs" => r["prefs"], "tags" => r["tags"], "notes" => r["notes"], "csv" => r["csv"], "settings" => r["settings"],
    "blank" => %w[prefs tags notes csv settings].map { |c| rb[c] } }
end

STEPS["V07"] = lambda do
  n = Profile.where(name: "blank").update_all(prefs: { "bulk" => true, "n" => [1, 2] })
  blank = named("blank")
  { "updated" => n, "prefs" => blank.prefs, "plucked" => Profile.where(name: "blank").pluck(:prefs), "stored" => raw(blank.id)["prefs"] }
end

STEPS["V08"] = lambda do
  empty = Profile.create!(name: "v08e", csv: [])
  many = Profile.create!(name: "v08m", csv: ["a", "b c"])
  { "empty_loaded" => named("v08e").csv, "empty_stored" => raw(empty.id)["csv"], "many_loaded" => named("v08m").csv,
    "many_stored" => raw(many.id)["csv"], "blank" => named("blank").csv }
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
