# Serialized columns and stores, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [S01 ..]` prints one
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

STEPS["S01"] = lambda do
  p = Profile.create!(name: "s01", prefs: { "theme" => "dark", "n" => 1 })
  { "prefs" => named("s01").prefs, "raw" => parsed(raw(p.id)["prefs"]) }
end

STEPS["S02"] = lambda do
  blank = named("blank")
  seeded = named("seeded")
  seeded.update!(prefs: {})
  { "blank_prefs" => blank.prefs, "blank_tags" => blank.tags, "cleared_raw" => raw(seeded.id)["prefs"] }
end

STEPS["S03"] = lambda do
  seeded = named("seeded")
  p = Profile.create!(name: "s03", notes: { "a" => 1, "b" => ["x", "z"] })
  { "seeded" => seeded.notes, "created" => named("s03").notes, "stored" => !raw(p.id)["notes"].nil? }
end

STEPS["S04"] = lambda do
  p = Profile.create!(name: "s04", csv: ["p", "q"])
  { "raw" => raw(p.id)["csv"], "blank" => named("blank").csv, "seeded" => named("seeded").csv }
end

STEPS["S05"] = lambda do
  p = Profile.create!(name: "s05")
  r = raw(p.id)
  again = named("s05")
  { "raw_nulls" => %w[prefs tags notes csv settings options meta].map { |c| r[c].nil? },
    "prefs" => again.prefs, "notes" => again.notes, "csv" => again.csv }
end

STEPS["S06"] = lambda do
  p = named("seeded")
  same = named("seeded")
  same.prefs = same.prefs.dup
  other = named("seeded")
  other.prefs = { "theme" => "light" }
  { "same" => same.changed?, "other" => other.changed?, "other_was" => other.prefs_was }
end

STEPS["S07"] = lambda do
  p = Profile.create!(name: "s07", color: "green")
  again = named("s07")
  { "color" => again.color, "homepage" => again.homepage, "raw" => parsed(raw(p.id)["settings"]) }
end

STEPS["S08"] = lambda do
  b = named("blank")
  { "color" => b.color, "homepage" => b.homepage, "language" => b.options_language, "sound" => b.sound_pref }
end

STEPS["S09"] = lambda do
  p = named("seeded")
  p.color = "blue"
  before = { "changed" => p.color_changed?, "was" => p.color_was, "change" => p.color_change }
  p.save!
  { "before" => before, "saved_change" => p.saved_change_to_color, "saved" => p.saved_change_to_color?,
    "before_last_save" => p.color_before_last_save }
end

STEPS["S10"] = lambda do
  o = named("seeded")
  { "options_language" => o.options_language, "sound_pref" => o.sound_pref }
end

STEPS["S11"] = lambda do
  p = named("seeded")
  p.options_language = "en"
  { "language_changed" => p.options_language_changed?, "sound_changed" => p.sound_pref_changed?,
    "language_was" => p.options_language_was }
end

STEPS["S12"] = lambda do
  p = Profile.create!(name: "s12", meta: { "n" => 2, "l" => [1, 2] })
  { "meta" => named("s12").meta, "blank" => named("blank").meta, "raw" => parsed(raw(p.id)["meta"]) }
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
