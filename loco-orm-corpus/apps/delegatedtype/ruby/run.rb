# delegated_type, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [T01 ..]` prints one {"step","value"} line per step.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Message < ActiveRecord::Base; end
class Comment < ActiveRecord::Base; end
class Post < ActiveRecord::Base; end

class Entry < ActiveRecord::Base
  delegated_type :entryable, types: %w[Message Comment]
  delegated_type :thing, types: %w[Post], foreign_key: :entryable_id, foreign_type: :entryable_type
end

class Receipt < ActiveRecord::Base
  delegated_type :entryable, types: %w[Message Comment], dependent: :destroy
end

STEPS = {}

STEPS["T01"] = lambda do
  Entry.order(:id).map do |e|
    { "id" => e.id, "class" => e.entryable_class.name, "name" => e.entryable_name.to_s, "message?" => e.message?,
      "comment?" => e.comment?, "post?" => e.post? }
  end
end

STEPS["T02"] = lambda do
  { "messages" => Entry.messages.order(:id).ids, "comments" => Entry.comments.order(:id).ids, "posts" => Entry.posts.order(:id).ids }
end

STEPS["T03"] = lambda do
  Entry.order(:id).map do |e|
    { "id" => e.id, "message_id" => e.message_id, "comment_id" => e.comment_id,
      "message" => e.message&.subject, "comment" => e.comment&.body }
  end
end

STEPS["T04"] = lambda do
  Entry.order(:id).map { |e| { "id" => e.id, "thing_class" => e.thing_class.name, "post?" => e.post? } }
end

STEPS["T05"] = lambda do
  { "entryable_types" => Entry.entryable_types, "thing_types" => Entry.thing_types,
    "build_message" => Entry.new(entryable_type: "Message").build_entryable.class.name,
    "build_comment" => Entry.new(entryable_type: "Comment").build_entryable.class.name }
end

STEPS["T06"] = lambda do
  m = Message.create!(subject: "new msg")
  c = Comment.create!(body: "new comment")
  em = Entry.create!(entryable: m)
  ec = Entry.create!(entryable: c)
  { "entry_message" => [em.entryable_class.name, em.message_id], "entry_comment" => [ec.entryable_class.name, ec.comment_id],
    "counts" => [Entry.count, Message.count, Comment.count] }
end

STEPS["T07"] = lambda do
  Entry.find(1).destroy
  { "entries" => Entry.count, "messages" => Message.count }
end

STEPS["T08"] = lambda do
  Receipt.find(1).destroy
  { "receipts" => Receipt.count, "messages" => Message.count, "comments" => Comment.count }
end

(wanted.empty? ? STEPS.keys.sort : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
