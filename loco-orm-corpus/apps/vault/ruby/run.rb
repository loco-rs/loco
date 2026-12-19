# Vault, ActiveRecord side (KPI 17 workload): Active Record Encryption end to end. Loco's
# migrations own the schema; the keys are the ones the Loco side builds its Encryptors from.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

ActiveRecord::Encryption.configure(
  primary_key: "vault-primary", deterministic_key: "vault-det",
  key_derivation_salt: "vault-salt", support_unencrypted_data: true, extend_queries: true
)

# `extend_queries` is wired by Rails' railtie; outside Rails the app installs it.
ActiveRecord::Encryption::ExtendedDeterministicQueries.install_support

class Member < ActiveRecord::Base
  encrypts :ssn, deterministic: true, previous: { deterministic: true, key: "vault-old" }
  encrypts :email, deterministic: true, ignore_case: true, previous: { deterministic: true, key: "vault-old", downcase: true }
  encrypts :notes, previous: { key: "vault-old" }
end

class OldKeyMember < ActiveRecord::Base
  self.table_name = "members"
  encrypts :ssn, deterministic: true, key: "vault-old"
  encrypts :notes, key: "vault-old"
end

class Stored < ActiveRecord::Base
  self.table_name = "members"
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

def view(m)
  { id: m.id, handle: m.handle, email: m.email, ssn: m.ssn, notes: m.notes, plan: m.plan }
end

def by_handle(h) = Member.find_by!(handle: h)
def stored(h) = Stored.find_by!(handle: h)
def handles(rows) = rows.map(&:handle).sort
def by_ssn(s) = Member.where(ssn: s).to_a
def by_email(e) = Member.where(email: e).to_a
def encrypted?(v) = !v.nil? && ActiveRecord::Encryption.encryptor.encrypted?(v)

def add(handle, email, ssn, notes, plan)
  Member.create!(handle: handle, email: email, ssn: ssn, notes: notes, plan: plan)
end

def attempt
  yield
  nil
rescue StandardError => e
  label(e)
end

STEPS = {}

STEPS["V01"] = lambda do
  zoe = add("zoe", "Zoe.Quinn@Example.com", "900-00-0001", "first note", "pro")
  yan = add("yan", "yan@example.com", "900-00-0002", nil, "free")
  xia = add("xia", "XIA@Example.com", "900-00-0003", "first note", "free")
  { created: [view(zoe), view(yan), view(xia)],
    reloaded: [view(by_handle("zoe")), view(by_handle("xia"))] }
end

STEPS["V02"] = lambda do
  { one: handles(by_ssn("900-00-0002")), miss: handles(by_ssn("000-00-0000")),
    list: handles(Member.where(ssn: ["900-00-0001", "900-00-0003", "nope"]).to_a),
    legacy: handles(by_ssn("100-00-0002")),
    count: Member.where(ssn: "900-00-0001").count }
end

STEPS["V03"] = lambda do
  found = ["zoe.quinn@example.com", "ZOE.QUINN@EXAMPLE.COM", "Zoe.Quinn@Example.com", "xia@example.com",
           "nobody@example.com"].map { |q| [q, by_email(q).map(&:email)] }
  { found: found, legacy_exact: handles(by_email("Ann.Legacy@Example.com")),
    legacy_lower: handles(by_email("ann.legacy@example.com")),
    legacy_other: handles(by_email("ben@legacy.example")) }
end

STEPS["V04"] = lambda do
  before = Member.count
  dup_ssn = attempt { add("dup-ssn", "dup1@example.com", "900-00-0001", nil, "free") }
  dup_email = attempt { add("dup-email", "ZOE.quinn@EXAMPLE.COM", "900-00-0099", nil, "free") }
  dup_handle = attempt { add("zoe", "other@example.com", "900-00-0098", nil, "free") }
  ok = add("fresh", "fresh@example.com", "900-00-0004", "fresh", "free")
  { dup_ssn: dup_ssn, dup_email: dup_email, dup_handle: dup_handle, created: ok.handle,
    delta: Member.count - before }
end

STEPS["V05"] = lambda do
  zoe, xia, ann = stored("zoe"), stored("xia"), stored("legacy-ann")
  { ssn_is_encrypted: encrypted?(zoe.ssn), email_is_encrypted: encrypted?(zoe.email),
    original_is_encrypted: encrypted?(zoe.original_email), notes_is_encrypted: encrypted?(zoe.notes),
    same_notes_differ: zoe.notes != xia.notes,
    notes_decrypt: by_handle("zoe").notes,
    legacy_ssn_clear: ann.ssn, legacy_ssn_is_encrypted: encrypted?(ann.ssn),
    legacy_original: ann.original_email }
end

STEPS["V06"] = lambda do
  zoe = by_handle("zoe")
  before = stored("zoe").notes
  zoe.update!(notes: "second note")
  after = stored("zoe").notes
  zoe.update!(notes: nil)
  yan = by_handle("yan")
  yan.update!(notes: "added")
  xia = by_handle("xia")
  xia.update!(notes: "")
  { rewritten: before != after, second: "second note", cleared: view(zoe), yan: view(yan), xia: view(xia),
    null_notes: Member.where(notes: nil).count }
end

STEPS["V07"] = lambda do
  rows = %w[legacy-ann legacy-ben legacy-cy legacy-di].map { |h| view(by_handle(h)) }
  { rows: rows, by_ssn: handles(by_ssn("100-00-0003")), by_email: handles(by_email("CY@Legacy.Example")) }
end

STEPS["V08"] = lambda do
  out = %w[legacy-ann legacy-ben].map do |h|
    m = by_handle(h)
    m.encrypt
    s = stored(h)
    { handle: h, view: view(m), ssn_encrypted: encrypted?(s.ssn),
      email_encrypted: encrypted?(s.email), original_encrypted: encrypted?(s.original_email),
      notes_encrypted: encrypted?(s.notes) }
  end
  { rows: out, find_ssn: handles(by_ssn("100-00-0001")),
    find_email: handles(by_email("ANN.LEGACY@EXAMPLE.COM")), still_clear: ["legacy-cy"] }
end

STEPS["V09"] = lambda do
  OldKeyMember.create!(handle: "rot-1", ssn: "700-00-0001", notes: "rotated", plan: "free")
  OldKeyMember.create!(handle: "rot-2", ssn: "700-00-0002", notes: nil, plan: "free")
  read = [view(by_handle("rot-1")), view(by_handle("rot-2"))]
  found = by_ssn("700-00-0001")
  old_raw = stored("rot-1")
  m = by_handle("rot-1")
  m.encrypt
  new_raw = stored("rot-1")
  { read: read, found: handles(found), rekeyed: view(m),
    ssn_changed: old_raw.ssn != new_raw.ssn, notes_changed: old_raw.notes != new_raw.notes,
    found_after: handles(by_ssn("700-00-0001")) }
end

STEPS["V10"] = lambda do
  raw_ssn = ActiveRecord::Encryption.without_encryption { by_handle("zoe").ssn }
  plain = ActiveRecord::Encryption.without_encryption do
    Member.create!(handle: "plain-1", ssn: "800-00-0001", notes: "clear text", plan: "free")
  end
  s = stored("plain-1")
  { raw_is_stored: raw_ssn == stored("zoe").ssn, stored_clear: [s.ssn, s.notes], created_id: plain.id,
    read: view(by_handle("plain-1")), found: handles(by_ssn("800-00-0001")) }
end

STEPS["V11"] = lambda do
  { members: Member.order(:id).map { |m| view(m) }, pro: Member.where(plan: "pro").count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
