# Bulkops, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [B01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

NOW = Time.utc(2026, 3, 1, 12, 0, 0)
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers
ActiveRecord.default_timezone = :utc
travel_to NOW

def ts(t) = t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

class Team < ActiveRecord::Base
  has_many :members
end

class Member < ActiveRecord::Base
  belongs_to :team
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  else "#{e.class}:#{e.message}"
  end
end

def row(m) = [m.id, m.email, m.score, m.visits, m.active]
def rows(rel) = rel.order(:id).map { |m| row(m) }

def nm(team_id, email, name, score)
  { team_id: team_id, email: email, name: name, score: score, visits: 0, active: true }
end

SEED = Time.utc(2026, 2, 1)

# Rows whose updated_at moved off the seed stamp, then the stamp put back (see the Loco side).
def settle
  # compared in Ruby: SQLite keeps timestamps as text, so a SQL comparison with SEED is by spelling
  ids = Member.all.reject { |m| m.updated_at == SEED }.map(&:id)
  Member.where(id: ids).update_all(updated_at: SEED)
  ids.size
end

STEPS = {}

STEPS["B01"] = lambda do
  res = Member.insert_all([nm(1, "j@x.io", "jo", 1), nm(1, "k@x.io", "kim", 2), nm(2, "l@x.io", "lee", 3)],
                          returning: %w[id])
  ids = res.rows.flatten.sort
  made = Member.where(id: ids).order(:id).to_a
  stamped = made.all? { |m| m.created_at > SEED && m.created_at == m.updated_at }
  Member.where(id: ids).update_all(created_at: SEED)
  { "ids" => ids, "stamped" => stamped }
end

STEPS["B02"] = lambda do
  r = nm(3, "m@x.io", "max", 4).merge(created_at: Time.utc(2026, 1, 15), updated_at: Time.utc(2026, 1, 16))
  res = Member.insert_all([r], record_timestamps: false, returning: %w[id])
  m = Member.find_by(email: "m@x.io")
  { "inserted" => res.length, "created" => ts(m.created_at), "updated" => ts(m.updated_at) }
end

STEPS["B03"] = lambda do
  before = Member.count
  res = Member.insert_all([nm(1, "a@x.io", "dup", 99), nm(1, "n@x.io", "nat", 5)], returning: %w[id])
  { "returned" => res.length, "added" => Member.count - before, "ann_score" => Member.find_by(email: "a@x.io").score }
end

STEPS["B04"] = lambda do
  before = Member.count
  err = begin
    Member.insert_all!([nm(1, "o@x.io", "oz", 6), nm(1, "b@x.io", "dup", 99)])
    nil
  rescue StandardError => e
    label(e)
  end
  { "error" => err, "added" => Member.count - before }
end

STEPS["B05"] = lambda do
  res = Member.upsert_all([nm(1, "a@x.io", "ann2", 11), nm(1, "p@x.io", "pat", 7)],
                          unique_by: :email, returning: %w[email name score])
  res.rows.map { |r| r }
end

STEPS["B06"] = lambda do
  Member.upsert_all([nm(1, "b@x.io", "bob2", 21)], unique_by: :email, update_only: %i[score])
  b = Member.find_by(email: "b@x.io")
  [b.name, b.score, b.updated_at > SEED]
end

STEPS["B07"] = lambda do
  Member.upsert_all([nm(2, "d@x.io", "di", 5), nm(2, "e@x.io", "ed", 6)], unique_by: :email,
                    on_duplicate: Arel.sql("score = members.score + excluded.score"))
  rows(Member.where(email: %w[d@x.io e@x.io]))
end

STEPS["B08"] = lambda do
  n = Member.where(team_id: 3).update_all(score: 1)
  { "updated" => n, "rows" => rows(Member.where(team_id: 3)) }
end

STEPS["B09"] = lambda do
  { "updated" => Member.where("score > 10000").update_all(score: 0),
    "deleted" => Member.where("score > 10000").delete_all }
end

STEPS["B10"] = lambda do
  n = Member.joins(:team).where(teams: { name: "red" }).update_all(score: 0)
  { "updated" => n, "rows" => rows(Member.where(team_id: 1)) }
end

STEPS["B11"] = lambda do
  n = Member.order(:id).limit(2).update_all(active: false)
  { "updated" => n, "active" => Member.where(active: false).count }
end

STEPS["B12"] = lambda do
  n = Member.joins(:team).where(teams: { name: "green" }).delete_all
  { "deleted" => n, "left" => Member.count }
end

STEPS["B13"] = lambda do
  n = Member.order(id: :desc).limit(2).delete_all
  { "deleted" => n, "left" => Member.count }
end

STEPS["B14"] = lambda do
  id = Member.find_by(email: "a@x.io").id
  plain = Member.update_counters(id, visits: 2, score: -1)
  after_plain = rows(Member.where(id: id))
  touched = Member.update_counters(id, visits: 1, touch: true)
  { "plain" => plain, "after_plain" => after_plain, "touched" => touched, "after_touch" => rows(Member.where(id: id)) }
end

STEPS["B15"] = lambda do
  m = Member.find_by(email: "b@x.io")
  m.increment!(:visits, 3)
  m.decrement!(:visits)
  back = Member.find(m.id)
  back.visits
end

STEPS["B16"] = lambda do
  n = Member.where(team_id: 2).in_batches(of: 2).update_all(score: 7)
  { "updated" => n, "rows" => rows(Member.where(team_id: 2)) }
end

STEPS["B17"] = lambda do
  n = Member.where(score: 7).in_batches(of: 2).delete_all
  { "deleted" => n, "left" => Member.count }
end

STEPS["B19"] = lambda do
  # the same values again: nothing changes, so updated_at is not touched
  same = Member.find_by(email: "a@x.io")
  Member.upsert_all([nm(same.team_id, "a@x.io", same.name, same.score).merge(visits: same.visits, active: same.active)], unique_by: :email)
  [same.score]
end

STEPS["B18"] = -> { rows(Member.all) }

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  v = STEPS[id].call
  puts JSON.generate({ "step" => id, "value" => { "result" => v, "touched" => settle } })
end
