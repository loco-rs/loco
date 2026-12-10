# Messaging, ActiveRecord side. `ruby run.rb <sqlite-path> [M02 ..]` prints one {"step","value"} line
# per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "digest"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
$db_path = path

# Concurrent steps give every task its own connection (CONVENTIONS section 9): pool of 48.
def connect(pool: 48, checkout_timeout: 30)
  ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: $db_path, timeout: 5000,
                                          pool: pool, checkout_timeout: checkout_timeout) unless $db_path.start_with?("postgres")
  ActiveRecord::Base.establish_connection(url: $db_path, pool: pool, checkout_timeout: checkout_timeout) if $db_path.start_with?("postgres")
  # with_connection returns the lease: a pool of 1 (M42) must stay free for the step's own threads.
  ActiveRecord::Base.with_connection do |c|
    c.execute($db_path.start_with?("postgres") ? "SET TIME ZONE 'UTC'" : "PRAGMA foreign_keys = ON")
  end
end
connect
DIALECT = $db_path.start_with?("postgres") ? :postgres : :sqlite
ActiveRecord.default_timezone = :utc

# AR drops a zero fraction when it quotes a Time ("2026-03-01 12:00:00"); Loco and gen.rs always
# write six digits. Every write here happens at NOW (zero fraction), so the AR side pads to the
# stored form. Harness normalisation, not a Loco defect (D676).
module PadFraction
  def quoted_date(value)
    result = super
    result.match?(/\.\d{6}\z/) ? result : "#{result}.000000"
  end
end
ActiveRecord::ConnectionAdapters::Quoting.prepend(PadFraction)
ActiveRecord::ConnectionAdapters::SQLite3::Quoting.prepend(PadFraction) rescue nil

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

def iso(t) = t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

def mention_handles(body)
  body.scan(/(?<![A-Za-z0-9_])@([a-z0-9_]+)/).flatten.select { |h| h.length <= 32 }
end

# R1 + R2.
def send_message(conv, sender, id, body, client_msg_id, parent = nil)
  ActiveRecord::Base.transaction do
    existing = Message.find_by(sender_id: sender, client_msg_id: client_msg_id)
    next [existing, []] if existing
    c = Conversation.lock.find(conv)
    seq = c.last_message_seq + 1
    m = Message.create!(id: id, conversation_id: conv, seq: seq, sender_id: sender, parent_id: parent,
                        body: body, client_msg_id: client_msg_id, reply_count: 0, created_at: NOW)
    c.update_columns(last_message_seq: seq, last_message_at: NOW, message_count: c.message_count + 1,
                     updated_at: NOW)
    Message.where(id: parent).update_all("reply_count = reply_count + 1") if parent
    handles = mention_handles(body).uniq.sort
    mentioned = []
    unless handles.empty?
      members = Membership.where(conversation_id: conv).pluck(:user_id)
      User.where(workspace_id: c.workspace_id, handle: handles).each do |user|
        next unless members.include?(user.id)
        Mention.create!(message_id: id, user_id: user.id)
        mentioned << user.handle
      end
    end
    [m, mentioned.sort]
  end
end

STEPS["M17"] = lambda do
  h = handles
  m, mentions = send_message(a(201), a(101), u(1), "hi @bob and @nobody and @carol", "m17")
  c = Conversation.find(a(201))
  { message: shape(m, h), conversation: { last_message_seq: c.last_message_seq, message_count: c.message_count },
    mentions: mentions }
end

STEPS["M18"] = lambda do
  h = handles
  first, = send_message(a(201), a(101), u(2), "once", "m18")
  second, = send_message(a(201), a(101), u(3), "once again", "m18")
  { first: shape(first, h), second: shape(second, h), rows: Message.where(client_msg_id: "m18").count }
end

STEPS["M19"] = lambda do
  h = handles
  reply, = send_message(a(203), a(102), u(4), "ack", "m19", a(301))
  { reply: shape(reply, h), root_reply_count: Message.find(a(301)).reply_count }
end

def tiny_msg(seq) = Message.find_by!(conversation_id: a(11), seq: seq)

STEPS["M20"] = lambda do
  h = handles
  id = tiny_msg(1).id
  ActiveRecord::Base.transaction do
    [["hello all", NOW], ["hello everyone", NOW + 1]].each_with_index do |(body, at), n|
      cur = Message.find(id)
      MessageEdit.create!(message_id: id, edit_no: n + 1, previous_body: cur.body.to_s, edited_at: at)
      Message.where(id: id).update_all(body: body, edited_at: at)
    end
  end
  edits = MessageEdit.where(message_id: id).order(:edit_no)
  { message: shape(Message.find(id), h),
    edits: edits.map { |e| { edit_no: e.edit_no, previous_body: e.previous_body, edited_at: iso(e.edited_at) } } }
end

STEPS["M21"] = lambda do
  h = handles
  id = tiny_msg(1).id
  ActiveRecord::Base.transaction do
    m = Message.find(id)
    Message.where(id: id).update_all(deleted_at: NOW, body: nil)
    Mention.where(message_id: id).delete_all
    Reaction.where(message_id: id).delete_all
    Message.where(id: m.parent_id).update_all("reply_count = reply_count - 1") if m.parent_id && m.deleted_at.nil?
  end
  m = Message.find(id)
  { message: shape(m, h), reactions: Reaction.where(message_id: id).count,
    mentions: Mention.where(message_id: id).count, attachments: Attachment.where(message_id: id).count,
    reply_count_of_parent: m.parent_id && Message.find(m.parent_id).reply_count }
end

STEPS["M22"] = lambda do
  msg, bob = tiny_msg(4).id, a(102)
  emoji = "\u{1f389}"
  count = -> { Reaction.where(message_id: msg, emoji: emoji).count }
  [true, true, false, false].map do |add|
    if add
      Reaction.insert_all([{ message_id: msg, user_id: bob, emoji: emoji, created_at: NOW }],
                          unique_by: [:message_id, :user_id, :emoji])
    else
      Reaction.where(message_id: msg, user_id: bob, emoji: emoji).delete_all
    end
    count.call
  end
end

STEPS["M23"] = lambda do
  conv, alice = a(202), a(101)
  [1040, 500, 2000].map do |n|
    n = [n, Conversation.find(conv).last_message_seq].min
    Membership.where(conversation_id: conv, user_id: alice).where("last_read_seq < ?", n)
              .update_all(last_read_seq: n)
    Membership.find_by!(conversation_id: conv, user_id: alice).last_read_seq
  end
end

def make_import_conv(id)
  now = NOW
  Conversation.create!(id: id, workspace_id: 2, kind: "channel", title: "import", dm_key: nil,
                       last_message_seq: 0, last_message_at: nil, message_count: 0, archived: false,
                       created_at: now, updated_at: now)
  Membership.create!(conversation_id: id, user_id: a(101), role: "owner", last_read_seq: 0,
                     muted: false, joined_at: now)
end

def import_chunk(conv, id_base, from, to)
  rows = (from..to).map do |i|
    { id: u(id_base + i), conversation_id: conv, seq: i, sender_id: i.odd? ? a(102) : a(101),
      body: "imported #{i}", reply_count: 0, created_at: ts(Time.utc(2025, 1, 1) + i) }
  end
  ActiveRecord::Base.transaction { Message.insert_all!(rows) }
end

def recount(conv)
  ms = Message.where(conversation_id: conv)
  last = ms.order(seq: :desc).first
  Conversation.where(id: conv).update_all(message_count: ms.count, last_message_seq: last ? last.seq : 0,
                                          last_message_at: last&.created_at)
end

def import_summary(conv)
  ms = Message.where(conversation_id: conv)
  c = Conversation.find(conv)
  { count: ms.count, min_seq: ms.order(seq: :asc).first&.seq, max_seq: ms.order(seq: :desc).first&.seq,
    last_message_at: c.last_message_at && iso(c.last_message_at), message_count: c.message_count }
end

STEPS["M24"] = lambda do
  conv = u(0x10)
  make_import_conv(conv)
  10.times { |k| import_chunk(conv, 0x10_0000, k * 1000 + 1, (k + 1) * 1000) }
  recount(conv)
  import_summary(conv)
end

STEPS["M25"] = lambda do
  now = NOW
  tokens = (1..500).map { |i| format("dev-%04d", i) }
  rows = tokens.map do |t|
    { user_id: a(105), token: t, platform: "ios", last_seen_at: now, created_at: now, updated_at: now }
  end
  Device.upsert_all(rows, unique_by: :token, update_only: [:user_id, :platform, :last_seen_at, :updated_at],
                    record_timestamps: false)
  inserted = tokens.each_slice(250).sum { |c| Device.where(token: c, created_at: ts(now)).count }
  { inserted: inserted, updated: 500 - inserted, erin_devices: Device.where(user_id: a(105)).count }
end

STEPS["M26"] = lambda do
  conv, now = a(201), NOW
  before = Membership.where(conversation_id: conv).count
  users = User.where(workspace_id: 2, deactivated_at: nil, is_bot: false).order(:id).limit(1000).to_a
  rows = users.map { |x| { conversation_id: conv, user_id: x.id, role: "member", last_read_seq: 0, muted: false, joined_at: now } }
  Membership.insert_all(rows, unique_by: [:conversation_id, :user_id])
  members = Membership.where(conversation_id: conv).count
  { members: members, new_members: members - before,
    owners: Membership.where(conversation_id: conv, role: "owner").count }
end

def alice_marks = alice_acme.to_h { |m, _| [m.conversation_id, m.last_read_seq] }

STEPS["M27"] = lambda do
  before = alice_marks
  Membership.where(user_id: a(101), conversation_id: Conversation.where(workspace_id: 2).select(:id))
            .update_all("last_read_seq = (SELECT last_message_seq FROM conversations WHERE conversations.id = memberships.conversation_id)")
  after = alice_marks
  { rows_changed: before.count { |k, v| after[k] != v }, unread_total_after: STEPS["M16"].call[:total] }
end

def promote_earliest(conv)
  m = Membership.where(conversation_id: conv).order(:joined_at, :user_id).first
  Membership.where(conversation_id: conv, user_id: m.user_id).update_all(role: "owner") if m
end

STEPS["M28"] = lambda do
  conv = a(209)
  ActiveRecord::Base.transaction do
    Membership.where(conversation_id: conv, user_id: a(101)).delete_all
    promote_earliest(conv)
  end
  h = handles
  Membership.where(conversation_id: conv).to_a.map { |m| [h[m.user_id], m.role] }.sort
            .map { |handle, role| { handle: handle, role: role } }
end

STEPS["M29"] = lambda do
  dave, now = a(104), NOW
  ActiveRecord::Base.transaction do
    User.where(id: dave).update_all(deactivated_at: now, updated_at: now)
    Device.where(user_id: dave).delete_all
    mine = Membership.where(user_id: dave).to_a
    Membership.where(user_id: dave).delete_all
    mine.select { |m| m.role == "owner" }.each do |m|
      promote_earliest(m.conversation_id) if Membership.where(conversation_id: m.conversation_id, role: "owner").count == 0
    end
  end
  { devices: Device.where(user_id: dave).count, memberships: Membership.where(user_id: dave).count,
    messages: Message.where(sender_id: dave).count }
end

STEPS["M30"] = lambda do
  conv = a(206)
  batches = 0
  loop do
    ids = Message.where(conversation_id: conv).order(:seq).limit(500).pluck(:id)
    break if ids.empty?
    batches += 1
    ActiveRecord::Base.transaction do
      MessageEdit.where(message_id: ids).delete_all
      Attachment.where(message_id: ids).delete_all
      Mention.where(message_id: ids).delete_all
      Reaction.where(message_id: ids).delete_all
      Message.where(id: ids).delete_all
    end
  end
  Membership.where(conversation_id: conv).delete_all
  Conversation.where(id: conv).delete_all
  { batches: batches, messages_left: Message.where(conversation_id: conv).count,
    conversation_exists: Conversation.where(id: conv).exists? }
end

def dm_key(x, y) = [x.downcase, y.downcase].sort.join(":")

def dm_get_or_create(x, y, cand)
  key = dm_key(x, y)
  c = Conversation.find_by(dm_key: key)
  return [c.id, false] if c
  begin
    ActiveRecord::Base.transaction do
      Conversation.create!(id: cand, workspace_id: 2, kind: "dm", title: nil, dm_key: key, last_message_seq: 0,
                           last_message_at: nil, message_count: 0, archived: false, created_at: NOW, updated_at: NOW)
      [x, y].each do |uid|
        Membership.create!(conversation_id: cand, user_id: uid, role: "member", last_read_seq: 0, muted: false, joined_at: NOW)
      end
    end
    [cand, true]
  rescue ActiveRecord::RecordNotUnique
    [Conversation.find_by!(dm_key: key).id, false]
  end
end

STEPS["M31"] = lambda do
  [["alice-bob", a(101), a(102)], ["alice-carol", a(101), a(103)]].map do |pair, x, y|
    id, created = dm_get_or_create(x, y, u(0x20))
    { pair: pair, id: id, created: created }
  end
end

STEPS["M32"] = lambda do
  Conversation.create!(id: u(0x21), workspace_id: 2, kind: "dm", title: nil, dm_key: dm_key(a(101), a(102)),
                       last_message_seq: 0, last_message_at: nil, message_count: 0, archived: false,
                       created_at: NOW, updated_at: NOW)
  { error: nil }
rescue ActiveRecord::RecordNotUnique
  { error: "unique_violation" }
end

STEPS["M33"] = lambda do
  changed = []
  ActiveRecord::Base.transaction do
    Conversation.where(workspace_id: 2).to_a.each do |c|
      ms = Message.where(conversation_id: c.id)
      last = ms.order(seq: :desc).first
      count, seq, at = ms.count, last ? last.seq : 0, last&.created_at
      next if count == c.message_count && seq == c.last_message_seq && at == c.last_message_at
      Conversation.where(id: c.id).update_all(message_count: count, last_message_seq: seq, last_message_at: at)
      changed << c.id
    end
  end
  changed.sort
end

STEPS["M34"] = lambda do
  root = a(301)
  cid = Message.find(root).conversation_id
  reply_ids = Message.where(parent_id: root).pluck(:id)
  ActiveRecord::Base.transaction { Message.where(id: root).delete_all }
  recount(cid)
  c = Conversation.find(cid)
  { replies_with_null_parent: Message.where(id: reply_ids, parent_id: nil).count,
    message_count: c.message_count, last_message_seq: c.last_message_seq }
end

STEPS["M35"] = lambda do
  msg = a(311)
  report = Attachment.find_by!(message_id: msg, filename: "report.pdf")
  Attachment.create!(id: u(0x30), message_id: msg, filename: "dup.pdf", content_type: "application/pdf",
                     byte_size: report.byte_size, sha256: report.sha256, metadata: nil, thumbnail: nil,
                     created_at: NOW)
  { error: nil }
rescue ActiveRecord::RecordNotUnique
  { error: "unique_violation" }
end

STEPS["M36"] = lambda do
  unit = ["a", "é", "𝄞", "👩\u200d💻", "\\", "%", "'", "\""].join.chars
  body = (unit * (100_000 / unit.size + 1)).first(100_000).join
  m, = send_message(a(201), a(101), u(5), body, "m36")
  stored = Message.find(m.id).body
  { code_points: stored.length, utf8_bytes: stored.bytesize, sha256: Digest::SHA256.hexdigest(stored) }
end

STEPS["M37"] = lambda do
  blobs = ["".b, "\x00".b, (0...1_048_576).map { |i| i % 251 }.pack("C*")]
  blobs.each_with_index do |b, k|
    Attachment.create!(id: u(0x31 + k), message_id: a(311), filename: "blob#{k}.bin",
                       content_type: "application/octet-stream", byte_size: b.bytesize,
                       sha256: Digest::SHA256.hexdigest(b), metadata: nil, thumbnail: b, created_at: NOW)
  end
  (0..2).map do |k|
    t = (Attachment.find(u(0x31 + k)).thumbnail || "").b
    { id: u(0x31 + k), length: t.bytesize, sha256: Digest::SHA256.hexdigest(t), head: t.byteslice(0, 16).unpack1("H*") }
  end
end

class Barrier
  def initialize(n)
    @n, @count, @gen = n, 0, 0
    @m, @cv = Mutex.new, ConditionVariable.new
  end

  def wait
    @m.synchronize do
      gen = @gen
      @count += 1
      if @count == @n
        @count = 0
        @gen += 1
        @cv.broadcast
      else
        @cv.wait(@m) while gen == @gen
      end
    end
  end
end

# N threads released together by a barrier, each on its own pooled connection.
def race(n)
  barrier = Barrier.new(n)
  (0...n).map do |k|
    Thread.new do
      Thread.current.report_on_exception = false
      ActiveRecord::Base.connection_pool.with_connection { yield k, barrier }
    end
  end.map(&:value)
end

def busy?(e) = e.message.match?(/locked|busy/i)

STEPS["M38"] = lambda do
  conv = a(210)
  sent = race(32) do |k, barrier|
    barrier.wait
    ok = false
    5.times do
      send_message(conv, a(501 + k), u(0x40 + k), "race #{k}", "m38-#{k}")
      ok = true
      break
    rescue ActiveRecord::StatementInvalid, ActiveRecord::Deadlocked => e
      raise unless e.is_a?(ActiveRecord::Deadlocked) || busy?(e)
    end
    ok
  end
  seqs = Message.where(id: (0...32).map { |k| u(0x40 + k) }).pluck(:seq).sort
  c = Conversation.find(conv)
  { sent: sent.count(true), seqs_contiguous: seqs == (11..42).to_a, last_message_seq: c.last_message_seq,
    message_count: c.message_count }
end

STEPS["M39"] = lambda do
  res = race(8) do |t, barrier|
    barrier.wait
    dm_get_or_create(a(101), a(105), u(0x60 + t))
  end
  { dm_rows: Conversation.where(dm_key: dm_key(a(101), a(105))).count,
    distinct_ids_returned: res.map(&:first).uniq.size,
    outcomes: res.map { |_, created| created ? "created" : "existing" }.sort }
end

STEPS["M40"] = lambda do
  seq4, tiny_c, popular = tiny_msg(4).id, a(3), a(321)
  react = lambda do |msg, user, emoji|
    Reaction.insert_all([{ message_id: msg, user_id: user, emoji: emoji, created_at: NOW }],
                        unique_by: [:message_id, :user_id, :emoji])
  end
  race(16) do |k, barrier|
    barrier.wait
    react.call(seq4, tiny_c, "\u{1f525}")
    barrier.wait
    react.call(popular, a(501 + k), "\u{1f680}")
  end
  { same_user_rows: Reaction.where(message_id: seq4, emoji: "\u{1f525}").count,
    distinct_user_rows: Reaction.where(message_id: popular, emoji: "\u{1f680}").count }
end

STEPS["M41"] = lambda do
  conv, alice = a(202), a(101)
  race(8) do |t, barrier|
    barrier.wait
    n = [1000 + 5 * (t + 1), Conversation.find(conv).last_message_seq].min
    Membership.where(conversation_id: conv, user_id: alice).where("last_read_seq < ?", n).update_all(last_read_seq: n)
  end
  Membership.find_by!(conversation_id: conv, user_id: alice).last_read_seq
end

STEPS["M42"] = lambda do
  connect(pool: 1, checkout_timeout: 60)
  # pool of 1: tasks queue for the single connection, so no barrier inside the lease.
  res = (0...8).map do
    Thread.new do
      Thread.current.report_on_exception = false
      ActiveRecord::Base.connection_pool.with_connection { STEPS["M16"].call }
    end
  end.map(&:value)
  connect
  { completed: res.size, all_equal: res.all? { |r| r == res[0] } }
end

class Cancelled < StandardError; end

STEPS["M43"] = lambda do
  conv = u(0x11)
  make_import_conv(conv)
  2.times { |k| import_chunk(conv, 0x20_0000, k * 1000 + 1, (k + 1) * 1000) }
  reached = Queue.new
  t = Thread.new do
    Thread.current.report_on_exception = false
    rows = (2001..3000).map do |i|
      { id: u(0x20_0000 + i), conversation_id: conv, seq: i, sender_id: i.odd? ? a(102) : a(101),
        body: "imported #{i}", reply_count: 0, created_at: ts(Time.utc(2025, 1, 1) + i) }
    end
    ActiveRecord::Base.connection_pool.with_connection do
      ActiveRecord::Base.transaction do
        Message.insert_all!(rows)
        reached << true
        Queue.new.pop # parked until cancelled
      end
    end
  end
  reached.pop
  t.raise(Cancelled)
  begin
    t.join
  rescue Cancelled
    nil
  end
  recount(conv)
  c = Conversation.find(conv)
  { messages: Message.where(conversation_id: conv).count, message_count: c.message_count,
    open_transactions: Message.where(conversation_id: conv).where("seq > 2000").count > 0 }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
