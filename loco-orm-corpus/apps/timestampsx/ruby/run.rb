# timestampsx, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
ar_connect(path)

class Entry < ActiveRecord::Base; end

def row(e)
  ts = ->(t) { t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ") }
  [e.title, e.hits, ts.(e.created_at), ts.(e.updated_at), e.created_on&.to_s, e.updated_on&.to_s]
end

# See steps.rs: insert_all / upsert_all stamp with the database clock, so a bulk-written value is "stamped".
def bulk_row(e, stamped)
  v = row(e)
  stamped.each { |i| v[2 + i] = "stamped" unless v[2 + i].nil? }
  v << (!e.created_at.nil? && e.created_at == e.updated_at)
end

def by_title(t) = Entry.find_by!(title: t)

STEPS = {}

STEPS["S01"] = lambda do
  e = Entry.create!(title: "third", hits: 0)
  { created: row(e), reloaded: row(by_title("third")) }
end

STEPS["S02"] = lambda do
  travel_to(NOW + 1500 * 60) do
    e = by_title("third")
    e.update!(title: "third!")
    { updated: row(e), reloaded: row(by_title("third!")) }
  end
end

STEPS["S03"] = lambda do
  travel_to(NOW + 3000 * 60) do
    e = by_title("third!")
    e.hits = 5
    e.save(touch: false)
    { saved: row(e), reloaded: row(by_title("third!")) }
  end
end

STEPS["S04"] = lambda do
  travel_to(NOW + 4500 * 60) do
    by_title("third!").update_columns(hits: 7)
    row(by_title("third!"))
  end
end

STEPS["S05"] = lambda do
  travel_to(NOW + 6000 * 60) do
    Entry.insert_all([{ title: "a", hits: 1 }, { title: "b", hits: 2 }])
    Entry.insert_all([{ title: "c", hits: 3 }, { title: "d", hits: 4 }], record_timestamps: false)
    %w[a b c d].map { |t| bulk_row(by_title(t), [0, 1, 2, 3]) }
  end
end

STEPS["S06"] = lambda do
  travel_to(NOW + 7500 * 60) do
    Entry.upsert_all([{ title: "first", hits: 9 }, { title: "second", hits: 0 }, { title: "fifth", hits: 1 }],
                     unique_by: :title)
    [["first", [1, 3]], ["second", []], ["fifth", [0, 1, 2, 3]]].map { |t, st| bulk_row(by_title(t), st) }
  end
end

STEPS["S07"] = lambda do
  Entry.order(:id).map do |e|
    case e.title
    when "a", "b", "fifth" then bulk_row(e, [0, 1, 2, 3])
    when "first" then bulk_row(e, [1, 3])
    else bulk_row(e, [])
    end
  end
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
