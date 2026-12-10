# Counters, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [K01 ..]` prints one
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

SEED = Time.utc(2026, 2, 1)

class Topic < ActiveRecord::Base
  has_many :replies, dependent: :destroy
  has_many :notes
  has_many :comments, as: :commentable
end

class Photo < ActiveRecord::Base
  has_many :comments, as: :commentable
end

class Reply < ActiveRecord::Base
  belongs_to :topic, counter_cache: true
end

class Note < ActiveRecord::Base
  belongs_to :topic, counter_cache: :notes_total, touch: true
end

class Comment < ActiveRecord::Base
  belongs_to :commentable, polymorphic: true, counter_cache: true
end

def label(e)
  case e
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  else "#{e.class}:#{e.message}"
  end
end

def reply(topic, body) = Reply.create!(topic_id: topic, body: body)

STEPS = {}

STEPS["K01"] = lambda do
  %w[r1 r2 r3].each { |b| reply(1, b) }
  nil
end

STEPS["K02"] = -> { Reply.find_by(body: "r3").destroy!; nil }
STEPS["K03"] = -> { Reply.find_by(body: "r2").update!(topic_id: 2); nil }

STEPS["K04"] = lambda do
  reply(2, "r4")
  { "deleted" => Reply.where(body: "r4").delete_all }
end

STEPS["K05"] = lambda do
  reply(2, "r5")
  gone = Topic.find(2).replies.destroy_all
  { "destroyed" => gone.size }
end

STEPS["K06"] = lambda do
  a = reply(1, "r6")
  b = reply(1, "r7")
  n = Topic.find(1).replies.delete(a, b).size
  { "deleted" => n }
end

STEPS["K07"] = lambda do
  Note.create!(topic_id: 1, body: "n1")
  Note.create!(topic_id: 1, body: "n2")
  nil
end

STEPS["K08"] = -> { Note.find_by(body: "n2").destroy!; nil }

STEPS["K09"] = lambda do
  Comment.create!(commentable: Topic.find(1), body: "c1")
  Comment.create!(commentable: Topic.find(1), body: "c2")
  Comment.create!(commentable: Photo.find(1), body: "c3")
  nil
end

STEPS["K10"] = -> { Comment.find_by(body: "c2").update!(commentable: Photo.find(1)); nil }
STEPS["K11"] = -> { Comment.find_by(body: "c3").destroy!; nil }

STEPS["K12"] = lambda do
  Topic.update_counters(1, replies_count: 40, comments_count: 50)
  Topic.reset_counters(1, :replies)
  Topic.reset_counters(1, :comments)
  nil
end

STEPS["K13"] = lambda do
  a = Topic.update_counters(2, replies_count: 3, notes_total: 2)
  b = Topic.update_counters(2, replies_count: -1, touch: true)
  { "first" => a, "touched" => b }
end

STEPS["K14"] = lambda do
  up = Topic.increment_counter(:comments_count, 1)
  down = Topic.decrement_counter(:comments_count, 1)
  missing = Topic.increment_counter(:comments_count, 99)
  { "up" => up, "down" => down, "missing" => missing }
end

STEPS["K15"] = -> { Topic.update_counters(2, notes_total: -10); nil }

STEPS["K16"] = lambda do
  err = begin
    Reply.create!(topic_id: 999, body: "orphan")
    nil
  rescue StandardError => e
    label(e)
  end
  { "error" => err }
end

STEPS["K17"] = lambda do
  failed = begin
    Reply.transaction do
      Reply.create!(topic_id: 1, body: "rolled")
      raise "rollback"
    end
    false
  rescue RuntimeError
    true
  end
  { "failed" => failed }
end

STEPS["K18"] = lambda do
  [1, 2].each do |id|
    Topic.reset_counters(id, :replies)
    Topic.reset_counters(id, :notes)
    Topic.reset_counters(id, :comments)
  end
  nil
end

def wrap(value)
  { "result" => value,
    "topics" => Topic.order(:id).map { |t| [t.id, t.replies_count, t.notes_total, t.comments_count, t.updated_at != SEED] },
    "photos" => Photo.order(:id).map { |p| [p.id, p.comments_count] } }
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => wrap(STEPS[id].call) })
end
