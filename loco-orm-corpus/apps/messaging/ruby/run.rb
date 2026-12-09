# Messaging, ActiveRecord side. `ruby run.rb <sqlite-path> [M02 ..]` prints one {"step","value"} line
# per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "digest"

path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path, timeout: 5000)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")
ActiveRecord.default_timezone = :utc

def a(n) = format("00000000-0000-4000-8000-%012x", 0x1_0000_0000 + n)
def u(k) = format("00000000-0000-4000-8000-%012x", k)

class Workspace < ActiveRecord::Base; end
class User < ActiveRecord::Base; end
class Device < ActiveRecord::Base; end
class Conversation < ActiveRecord::Base; end
class Membership < ActiveRecord::Base
  self.primary_key = [:conversation_id, :user_id]
end
class Message < ActiveRecord::Base; end
class Reaction < ActiveRecord::Base; end
class Mention < ActiveRecord::Base
  self.primary_key = [:message_id, :user_id]
end
class Attachment < ActiveRecord::Base; end
class MessageEdit < ActiveRecord::Base
  self.table_name = "message_edits"
  self.primary_key = [:message_id, :edit_no]
end

def handles = User.pluck(:id, :handle).to_h

def shape(m, h)
  { id: m.id, seq: m.seq, sender: h[m.sender_id], parent_id: m.parent_id, body: m.body,
    edited: !m.edited_at.nil?, deleted: !m.deleted_at.nil? }
end

STEPS = {}

STEPS["M02"] = lambda do
  h = handles
  Message.where(conversation_id: a(202)).order(seq: :desc).limit(50).map { |m| shape(m, h) }
end

# Timestamps are stored as `YYYY-MM-DD HH:MM:SS.ffffff` text; AR drops a zero fraction when quoting a
# Time, which breaks text comparison, so keyset bounds are bound in the stored form.
def ts(t) = t.utc.strftime("%Y-%m-%d %H:%M:%S.%6N")

def keyset_after(scope, last)
  return scope unless last
  x = ts(last.created_at)
  scope.where("created_at > ? OR (created_at = ? AND seq > ?)", x, x, last.seq)
end

def ordered(scope) = scope.order(:created_at, :seq)

STEPS["M03"] = lambda do
  out = []
  last = nil
  loop do
    page = ordered(keyset_after(Message.where(conversation_id: a(202)), last)).limit(100).to_a
    break if page.empty?
    out << { first_seq: page.first.seq, last_seq: page.last.seq, count: page.size }
    last = page.last
  end
  out
end

STEPS["M04"] = lambda do
  base = Message.where(conversation_id: a(202))
  by_offset = ordered(base).limit(100).offset(600).map(&:seq)
  l6 = ordered(base).offset(599).first
  by_key = ordered(keyset_after(base, l6)).limit(100).map(&:seq)
  { offset_seqs: by_offset, keyset_seqs: by_key, equal: by_offset == by_key }
end

STEPS["M05"] = lambda do
  h = handles
  root = Message.find(a(301))
  replies = Message.where(parent_id: root.id).order(:seq).map { |m| shape(m, h) }
  { root: shape(root, h), replies: replies }
end

def unread(conv, user, read)
  Message.where(conversation_id: conv).where("seq > ?", read).where(deleted_at: nil).where.not(sender_id: user).count
end

def alice_acme
  ms = Membership.where(user_id: a(101)).to_a
  convs = Conversation.where(id: ms.map(&:conversation_id), workspace_id: 2, archived: false).to_a
  convs.map { |c| [ms.find { |m| m.conversation_id == c.id }, c] }
end

STEPS["M01"] = lambda do
  rows = alice_acme.sort_by { |_, c| [c.last_message_at.nil? ? 1 : 0, c.last_message_at ? -c.last_message_at.to_r : 0, c.id] }
  rows.map do |m, c|
    { id: c.id, kind: c.kind, title: c.title, last_message_seq: c.last_message_seq,
      unread: unread(c.id, a(101), m.last_read_seq), muted: m.muted }
  end
end

STEPS["M10"] = lambda do
  Attachment.where(message_id: a(311)).order(:filename).map do |r|
    { id: r.id, filename: r.filename, byte_size: r.byte_size, sha256: r.sha256,
      metadata: r.metadata,
      thumbnail: r.thumbnail.nil? ? nil : r.thumbnail.unpack1("H*") }
  end
end

def seqs_in(ids)
  return { found: 0, seqs: [] } if ids.empty?
  seqs = Message.where(id: ids).pluck(:seq).sort
  { found: seqs.size, seqs: seqs }
end

STEPS["M11"] = lambda do
  ids = Message.where(conversation_id: a(202)).where("seq <= 900").order(seq: :desc).pluck(:id)
  ids += (1..100).map { |k| u(0x7f0000 + k) }
  { thousand: seqs_in(ids), empty: seqs_in([]) }
end

STEPS["M12"] = lambda do
  [a(205).upcase, "{#{a(202)}}"].each_with_index.map do |raw, i|
    c = Conversation.find(raw.delete("{}").downcase)
    { input_index: i, id: c.id, title: c.title }
  end
end

STEPS["M14"] = lambda do
  h = handles
  by = Reaction.where(message_id: a(321)).to_a.group_by(&:emoji)
  by.map { |e, rs| [e, rs.map { |r| h[r.user_id] }.sort] }
    .sort_by { |e, us| [-us.size, e.codepoints] }
    .map { |e, us| { emoji: e, count: us.size, first_users: us.first(3) } }
end

STEPS["M16"] = lambda do
  total = 0
  convs = 0
  alice_acme.each do |m, c|
    next if m.muted
    un = unread(c.id, a(101), m.last_read_seq)
    total += un
    convs += 1 if un > 0
  end
  { total: total, conversations: convs }
end

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

def reactions_of(msg_id, h)
  rs = Reaction.where(message_id: msg_id).to_a.sort_by { |r| [r.emoji.codepoints, h[r.user_id]] }
  rs.map do |r|
    tokens = Device.where(user_id: r.user_id).pluck(:token).sort
    { emoji: r.emoji, user: { handle: h[r.user_id], devices: tokens } }
  end
end

STEPS["M06"] = lambda do
  h = handles
  ws = Workspace.find_by!(slug: "tiny")
  convs = Conversation.where(workspace_id: ws.id).to_a.sort_by { |c| c.title.to_s.bytes }
  { slug: ws.slug, conversations: convs.map do |c|
    roots = Message.where(conversation_id: c.id, parent_id: nil, deleted_at: nil).order(:seq)
    { title: c.title, messages: roots.map do |m|
      replies = Message.where(parent_id: m.id).order(:seq).map do |r|
        { seq: r.seq, sender: h[r.sender_id], body: r.body, reactions: reactions_of(r.id, h) }
      end
      { seq: m.seq, sender: h[m.sender_id], body: m.body, replies: replies, reactions: reactions_of(m.id, h) }
    end }
  end }
end

def inbox(handle)
  user = User.find_by!(handle: handle)
  ids = Mention.where(user_id: user.id).pluck(:message_id)
  return [] if ids.empty?
  Message.where(id: ids).order(created_at: :desc, seq: :desc, id: :asc).limit(20).map do |m|
    { conversation: Conversation.find(m.conversation_id).title, seq: m.seq, body: m.body }
  end
end

STEPS["M07"] = lambda { { tiny: inbox("tiny_a"), acme: inbox("alice") } }

def like_contains(needle)
  Message.where(conversation_id: a(204))
    .where("body LIKE ? ESCAPE '\\'", "%#{Message.sanitize_sql_like(needle)}%")
    .to_a.select { |m| m.body&.include?(needle) }.map(&:seq).sort
end

STEPS["M08"] = lambda { like_contains("Caf\u00e9") }
STEPS["M09"] = lambda do
  { percent_underscore: like_contains("50%_off"), backslash: like_contains("a\\b"), underscore: like_contains("_") }
end

STEPS["M13"] = lambda do
  acme = Conversation.where(workspace_id: 2).pluck(:id)
  Attachment.joins("JOIN messages ON messages.id = attachments.message_id")
    .where("messages.conversation_id IN (?)", acme)
    .where.not(metadata: nil).to_a
    .select { |r| r.metadata.is_a?(Hash) && r.metadata["width"].is_a?(Numeric) && r.metadata["width"] >= 1000 }
    .map(&:id).sort
end

STEPS["M15"] = lambda do
  acme = Conversation.where(workspace_id: 2).pluck(:id)
  rows = Message.where(conversation_id: acme)
    .where("created_at >= ? AND created_at < ?", ts(NOW - 7 * 86400), ts(NOW))
    .pluck(:conversation_id, :sender_id)
  rows.group_by(&:first).map { |c, rs| [c, rs.map(&:last).uniq.size] }
    .sort_by { |c, n| [-n, c] }.first(25).map { |c, n| { id: c, senders: n } }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
