# Normalizes (D1890), ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

ActiveRecord::Encryption.configure(primary_key: "primary-secret", deterministic_key: "det-secret",
                                   key_derivation_salt: "salt", support_unencrypted_data: true,
                                   hash_digest_class: OpenSSL::Digest::SHA256) # load_defaults 7.1+, what Loco derives with

class User < ActiveRecord::Base
  normalizes :email, with: ->(e) { e.strip.downcase }
  normalizes :name, with: ->(n) { n.squish }
  normalizes :phone, with: ->(p) { p.delete("^0-9").presence }
  normalizes :first_name, :last_name, with: ->(v) { v.strip.downcase.capitalize }
  normalizes :country, with: ->(c) { c.strip.upcase.presence }
  normalizes :nickname, with: ->(n) { n.to_s.strip.presence || "anon" }, apply_to_nil: true
  encrypts :tax_id, deterministic: true
  normalizes :tax_id, with: ->(t) { t.delete("-") }
  validates :email, uniqueness: true
end

def label(e)
  case e
  when ActiveRecord::RecordNotFound then "not_found"
  when ActiveRecord::RecordInvalid then "validation"
  when ActiveRecord::RecordNotUnique then "unique_violation"
  else "#{e.class}:#{e.message}"
  end
end

def err
  yield
  nil
rescue => e
  label(e)
end

def ts(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def row(u)
  { id: u.id, email: u.email, name: u.name, nickname: u.nickname, phone: u.phone, first: u.first_name, last: u.last_name, country: u.country }
end

STEPS = {}

STEPS["N01"] = lambda do
  u = User.create!(email: "  Grace@Example.ORG ", name: "  Grace   Brewster\tHopper ", phone: "+1 (555) 010-0101",
                   first_name: "  gRACE ", last_name: "hopper", country: " us ")
  blank = User.create!(email: "blank@example.org", name: "B", phone: "no digits", first_name: "b", last_name: "b", country: "   ")
  { messy: row(u), to_null: row(blank) }
end

STEPS["N02"] = lambda do
  ada = User.find(1)
  ada.update!(email: "  ADA@example.org ")
  same_updated_at = ts(User.find(1).updated_at)
  same = ada
  same.update!(name: " Ada   King ")
  { same_updated_at: same_updated_at, same_email: same.email, moved: row(same), moved_updated_at: ts(same.updated_at) }
end

STEPS["N03"] = lambda do
  { find_by: User.find_by(email: "  LINUS@Example.org")&.id,
    filter: User.where(email: " Ada@Example.org ").ids,
    in_list: User.where(email: ["  ADA@example.org", "LINUS@example.org "]).order(:id).ids,
    ne: User.where.not(email: " ADA@example.org").order(:id).ids,
    phone: User.where(phone: "555-1234").ids }
end

STEPS["N04"] = lambda do
  { email: User.normalize_value_for(:email, " X@Y.Z "), name: User.normalize_value_for(:name, "a   b"),
    phone: User.normalize_value_for(:phone, "(1) 2"), country: User.normalize_value_for(:country, " ") }
end

STEPS["N05"] = lambda do
  dup = err { User.create!(email: " ADA@example.org", name: "x", first_name: "x", last_name: "x") }
  legacy = err { User.create!(email: "legacy@example.org", name: "x", first_name: "x", last_name: "x") }
  { dup: dup, legacy_twin: legacy.nil? }
end

STEPS["N06"] = lambda do
  n = User.where(id: 3).update_all(country: "  de ")
  User.insert_all([{ email: " BULK@Example.org ", name: " b  k ", first_name: "bulk", last_name: "k", created_at: Time.current, updated_at: Time.current }])
  bulk = User.find_by(email: "bulk@example.org")
  { update_all: n, insert_many: 1, bulk: bulk && row(bulk), country: User.find(3).country }
end

STEPS["N07"] = lambda do
  legacy = User.find(2)
  { raw_email: legacy.email, raw_name: legacy.name, raw_first: legacy.first_name, raw_country: legacy.country,
    miss: User.find_by(email: " Legacy@Example.org ")&.id }
end

STEPS["N08"] = lambda do
  base = { name: "n", first_name: "n", last_name: "n" }
  unset = User.create!(base.merge(email: "n1@example.org"))
  nil_ = User.create!(base.merge(email: "n2@example.org", nickname: nil))
  padded = User.create!(base.merge(email: "n3@example.org", nickname: "  x "))
  padded.update!(nickname: nil)
  cleared = padded
  null_rows = User.where(nickname: nil).order(:id).ids
  { unset: unset.nickname, nil: nil_.nickname, padded: "x", cleared: cleared.nickname,
    value_for_nil: User.normalize_value_for(:nickname, nil), null_rows: null_rows }
end

STEPS["N09"] = lambda do
  a = User.create!(email: "tax1@example.org", name: "t", first_name: "t", last_name: "t", tax_id: "12-34-56")
  b = User.create!(email: "tax2@example.org", name: "t", first_name: "t", last_name: "t", tax_id: "123456")
  dashed = User.where(tax_id: "12-34-56").order(:id).ids
  plain = User.where(tax_id: "123456").order(:id).ids
  stored = User.connection.select_values("SELECT tax_id FROM users WHERE email LIKE 'tax%@example.org' ORDER BY id")
  { read: [a.tax_id, b.tax_id], dashed: dashed, plain: plain, same_ciphertext: stored[0] == stored[1],
    encrypted: stored.all? { |s| ActiveRecord::Encryption.encryptor.encrypted?(s) } }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
