# Normalizesx, ActiveRecord side (D2001). `ruby run.rb <db> [N01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require_relative "../../stats"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

ActiveRecord::Encryption.configure(
  primary_key: "primary-secret",
  deterministic_key: "deterministic-secret",
  key_derivation_salt: "normalizesx-salt"
)

class User < ActiveRecord::Base
  normalizes :email, with: ->(e) { e.strip.downcase }
  normalizes :phone, with: ->(p) { p.delete("^0-9").presence }
  normalizes :nickname, with: ->(n) { n.nil? ? "anon" : n.strip }, apply_to_nil: true
  normalizes :code, with: ->(c) { c.upcase }
  encrypts :ssn, deterministic: true
  normalizes :ssn, with: ->(s) { s.delete("-") }
end

def row(u) = [u.id, u.email, u.phone, u.nickname, u.code]
def raw_col(id, col) = ActiveRecord::Base.connection.select_value("SELECT #{col} FROM users WHERE id = #{id}")
def ids(rel) = rel.order(:id).pluck(:id)

STEPS = {}

STEPS["N01"] = lambda do
  u = User.create!(email: " ANN2@Example.COM ", phone: "(555) 100-5", nickname: "  Nick ", code: "z9")
  row(User.find(u.id))
end
STEPS["N02"] = lambda do
  u = User.new(email: "  X@Y.Z ", phone: "1-2-3", nickname: " nn ", code: "ab")
  { email: u.email, phone: u.phone, nickname: u.nickname, code: u.code }
end
STEPS["N03"] = lambda do
  {
    email: User.normalize_value_for(:email, "  A@B.C "),
    phone: User.normalize_value_for(:phone, "abc"),
    phone_digits: User.normalize_value_for(:phone, "(1) 22"),
    nickname_nil: User.normalize_value_for(:nickname, nil),
    nickname: User.normalize_value_for(:nickname, " z "),
    code: User.normalize_value_for(:code, "q")
  }
end
STEPS["N04"] = lambda do
  u = User.create!(email: "n4@x", phone: "---", nickname: "n", code: "c")
  { phone: u.phone, stored: raw_col(u.id, "phone") }
end
STEPS["N05"] = lambda do
  u = User.create!(email: "n5@x", phone: nil, nickname: "n", code: "c")
  { phone: u.phone, stored: raw_col(u.id, "phone") }
end
STEPS["N06"] = lambda do
  explicit = User.create!(email: "n6@x", nickname: nil, code: "c")
  omitted = User.create!(email: "n6b@x", code: "c")
  {
    explicit: explicit.nickname, explicit_stored: raw_col(explicit.id, "nickname"),
    omitted: omitted.nickname, omitted_stored: raw_col(omitted.id, "nickname"),
    normalize_value_for_nil: User.normalize_value_for(:nickname, nil)
  }
end
STEPS["N07"] = lambda do
  {
    where: ids(User.where(email: " BOB@example.COM ")),
    find_by: User.find_by(email: " Ann@Example.com")&.id,
    exists: User.exists?(email: " CLEO@example.com "),
    exists_miss: User.exists?(email: "nobody@example.com"),
    code: ids(User.where(code: "b2"))
  }
end
STEPS["N08"] = lambda do
  { list: ids(User.where(code: %w[a1 b2])), not_list: ids(User.where.not(code: %w[a1 b2])), not_one: ids(User.where.not(code: "d4")) }
end
STEPS["N09"] = -> { { blank_phone: ids(User.where(phone: "--")), nil_phone: ids(User.where(phone: nil)) } }
STEPS["N10"] = -> { { nil_nickname: ids(User.where(nickname: nil)), anon: ids(User.where(nickname: "anon")), padded: ids(User.where(nickname: "  cl ")) } }
STEPS["N11"] = lambda do
  u = User.find(2)
  u.update!(email: "  NEW@X.Org ", code: "zz")
  row(User.find(2))
end
STEPS["N12"] = lambda do
  u = User.find(1)
  u.email = " ANN@example.com "
  same = u.changed?
  u.email = " other@example.com "
  { same: same, different: u.changed?, changes: u.changes.map { |k, (a, b)| [k, a, b] } }
end
STEPS["N13"] = lambda do
  u = User.create!(email: "ssn@x", code: "s", ssn: "111-22-3333")
  {
    value: User.find(u.id).ssn,
    found: ids(User.where(ssn: "111-22-3333")),
    found_plain: ids(User.where(ssn: "111223333")),
    missing: ids(User.where(ssn: "999-99-9999")),
    raw_present: !raw_col(u.id, "ssn").nil?
  }
end
STEPS["N14"] = lambda do
  User.where(id: 3).update_all(code: "lower", email: "  UP@X ")
  row(User.find(3))
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
