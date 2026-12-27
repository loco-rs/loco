# Encrypt, ActiveRecord side (XF, D1863). `ruby run.rb <sqlite-path|pg-url> [EN01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "base64"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

ActiveRecord::Encryption.configure(
  primary_key: "encrypt-primary", deterministic_key: "encrypt-det",
  key_derivation_salt: "encrypt-salt", support_unencrypted_data: true, extend_queries: true,
  hash_digest_class: OpenSSL::Digest::SHA256 # load_defaults 7.1+, what Loco derives with
)
# `extend_queries` is wired by Rails' railtie (queries and the uniqueness validator); outside Rails the app installs both.
ActiveRecord::Encryption::ExtendedDeterministicQueries.install_support
ActiveRecord::Encryption::ExtendedDeterministicUniquenessValidator.install_support

class Person < ActiveRecord::Base
  encrypts :ssn, deterministic: true, previous: { deterministic: true, key: "encrypt-old" }
  encrypts :email, deterministic: true, ignore_case: true, previous: { deterministic: true, key: "encrypt-old", downcase: true }
  encrypts :nick, deterministic: true
  encrypts :bio
  encrypts :note, previous: { key: "encrypt-old" }
  validates :ssn, uniqueness: true
  validates :email, uniqueness: true
  validates :nick, uniqueness: true, allow_nil: true
end

class OldPerson < ActiveRecord::Base
  self.table_name = "people"
  encrypts :ssn, deterministic: true, key: "encrypt-old"
  encrypts :bio
  encrypts :note, key: "encrypt-old"
end

class Stored < ActiveRecord::Base
  self.table_name = "people"
end

def view(p)
  { id: p.id, name: p.name, ssn: p.ssn, email: p.email, nick: p.nick, bio: p.bio, note: p.note }
end

def by_name(n) = Person.find_by!(name: n)
def stored(n) = Stored.find_by!(name: n)
def names(rows) = rows.map(&:name).sort
# the stored message shape; `encryptor.encrypted?` is false under without_encryption (the null encryptor)
def encrypted?(v)
  v.is_a?(String) && v.start_with?("{\"p\":") && JSON.parse(v).key?("h")
rescue JSON::ParserError
  false
end

def add(name, ssn, email, nick, bio, note)
  p = Person.new(name: name, ssn: ssn, email: email, nick: nick, bio: bio, note: note)
  p.save
  p
end

def long_bio = "The quick brown fox jumps over the lazy dog. " * 8

def shape(s)
  o = JSON.parse(s)
  raise "not a hash" unless o.is_a?(Hash)

  { top: o.keys.sort, header: (o["h"] || {}).keys.sort }
rescue StandardError
  "not a message"
end

def b64_len(p) = p.length / 4 * 3 - p.reverse[/\A=*/].length

def payload_len(s)
  p = JSON.parse(s)["p"]
  p && b64_len(p)
rescue StandardError
  nil
end

def errs(p)
  return { ok: true } if p.persisted? || p.errors.empty?

  { ok: false, details: p.errors.map { |e| [e.attribute.to_s, e.type.is_a?(Symbol) ? e.type.to_s : "custom"] }, full: p.errors.full_messages }
end

STEPS = {}

STEPS["EN01"] = lambda do
  a = add("alice", "900-00-0001", "Alice@Example.com", "al", "short bio", "n1")
  b = add("bob", "900-00-0002", "bob@example.com", nil, long_bio, nil)
  c = add("cara", "900-00-0003", "CARA@Example.com", "cc", "日本語 ✓ bio", "n3")
  { created: [view(a), view(b), view(c)], reloaded: [view(by_name("alice")), view(by_name("bob"))] }
end

STEPS["EN02"] = lambda do
  s = stored("alice")
  b = stored("bob")
  { ssn: shape(s.ssn), bio: shape(s.bio), note: shape(s.note), long_bio: shape(b.bio), legacy_clear: shape(stored("legacy-ann").ssn) }
end

STEPS["EN03"] = lambda do
  a = stored("alice")
  b = stored("bob")
  c = stored("cara")
  { ssn: payload_len(a.ssn), short_bio: payload_len(a.bio), unicode_bio: payload_len(c.bio),
    long_bio_shorter_than_plain: (payload_len(b.bio) || 1 << 30) < long_bio.bytesize }
end

STEPS["EN04"] = lambda do
  { ssn: names(Person.where(ssn: "900-00-0002")), ssn_miss: names(Person.where(ssn: "000")),
    legacy_ssn: names(Person.where(ssn: "100-00-0001")), email_any_case: names(Person.where(email: "alice@EXAMPLE.com")),
    email_legacy: names(Person.where(email: "ben@legacy.example")), nick: names(Person.where(nick: "cc")),
    legacy_nick: names(Person.where(nick: "annie")), count: Person.where(ssn: "900-00-0001").count,
    exists: Person.where(ssn: "900-00-0003").exists? }
end

STEPS["EN05"] = lambda do
  dup_ssn = add("d1", "900-00-0001", "d1@example.com", nil, "b", nil)
  dup_email = add("d2", "900-00-0050", "ALICE@example.COM", nil, "b", nil)
  dup_nick = add("d3", "900-00-0051", "d3@example.com", "al", "b", nil)
  nil_nick = add("d4", "900-00-0052", "d4@example.com", nil, "b", nil)
  nil_nick2 = add("d5", "900-00-0053", "d5@example.com", nil, "b", nil)
  alice = by_name("alice")
  alice.ssn = "900-00-0001"
  alice.save
  { dup_ssn: errs(dup_ssn), dup_email_other_case: errs(dup_email), dup_nick: errs(dup_nick), nil_nick: errs(nil_nick),
    nil_nick_again: errs(nil_nick2), self: errs(alice) }
end

STEPS["EN06"] = lambda do
  OldPerson.create!(name: "oldie", ssn: "700-00-0001", bio: "old bio", note: "old note")
  vs_old = add("e1", "700-00-0001", "e1@example.com", nil, "b", nil)
  vs_clear = add("e2", "100-00-0001", "e2@example.com", nil, "b", nil)
  vs_clear_email = add("e3", "900-00-0060", "ann.legacy@example.com", nil, "b", nil)
  { vs_previous_key: errs(vs_old), vs_clear_text: errs(vs_clear), vs_clear_email: errs(vs_clear_email) }
end

STEPS["EN07"] = lambda do
  o = by_name("oldie")
  before = stored("oldie")
  found = Person.where(ssn: "700-00-0001")
  names_found = names(found)
  o.encrypt
  after = stored("oldie")
  { read: view(by_name("oldie")), found: names_found, ssn_rewritten: before.ssn != after.ssn, note_rewritten: before.note != after.note,
    found_after: names(Person.where(ssn: "700-00-0001")) }
end

STEPS["EN08"] = lambda do
  p = by_name("cara")
  p.update!(ssn: "900-00-0003", note: "n3")
  same = p.saved_changes?
  p = by_name("cara")
  p.update!(note: "n3 changed")
  { same_value_saved_changes: same, new_value_saved_changes: p.saved_changes?, note_changed: p.saved_change_to_note?,
    ssn_changed: p.saved_change_to_ssn?, note: by_name("cara").note }
end

STEPS["EN09"] = lambda do
  p = add("blanks", "900-00-0070", "blanks@example.com", "", "", " ")
  s = stored("blanks")
  enc = ->(v) { v.nil? ? nil : encrypted?(v) }
  { created: errs(p), view: (p.persisted? ? view(p) : nil), nick_encrypted: enc.call(s.nick), bio_encrypted: encrypted?(s.bio),
    note_encrypted: enc.call(s.note), nil_note_is_null: stored("bob").note.nil? }
end

STEPS["EN10"] = lambda do
  # the attribute is decrypted lazily, so it is read inside the block
  is_ct = ActiveRecord::Encryption.without_encryption { encrypted?(by_name("alice").ssn) }
  prot = ActiveRecord::Encryption.protecting_encrypted_data do
    p = by_name("alice")
    # protected mode makes the encrypted attribute invalid ("can't be modified because it is encrypted")
    write = !p.update(note: "x")
    [encrypted?(p.ssn), write]
  end
  { raw_read_is_ciphertext: is_ct, protected_read_is_ciphertext: prot[0], protected_write_refused: prot[1],
    plain_read_after: by_name("alice").ssn }
end

STEPS["EN11"] = lambda do
  s = stored("alice")
  a = by_name("alice")
  ct = Person.type_for_attribute(:ssn).serialize("900-00-0001")
  bio = Person.type_for_attribute(:bio)
  { stored_is_encrypted: encrypted?(s.ssn), clear_is_encrypted: encrypted?("plain"), ciphertext_for_is_encrypted: encrypted?(ct),
    ciphertext_for_matches_stored: ct == s.ssn, ciphertext_for_bio_differs_each_time: bio.serialize("x") != bio.serialize("x"),
    decrypts_back: Person.type_for_attribute(:ssn).deserialize(ct) }
end

STEPS["EN12"] = lambda do
  a = stored("alice")
  b = stored("bob")
  add("twin", "900-00-0080", "twin@example.com", nil, "short bio", "n1")
  t = stored("twin")
  { det_same_for_same_plaintext: Person.type_for_attribute(:ssn).serialize("900-00-0001") == a.ssn, det_differs_for_other: a.ssn != b.ssn,
    random_bio_differs: t.bio != a.bio, random_note_differs: t.note != a.note, same_plain: by_name("twin").bio == by_name("alice").bio }
end

STEPS["EN13"] = lambda do
  Person.order(:id).map { |p| view(p) }
end

STEPS["EN14"] = lambda do
  { people: Person.count, encrypted_ssn: Stored.all.count { |s| encrypted?(s.ssn) }, clear_ssn: Stored.all.count { |s| !encrypted?(s.ssn) } }
end

STEPS["EN15"] = lambda do
  s = stored("alice")
  { ssn: s.ssn, email: s.email, nick: s.nick }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
