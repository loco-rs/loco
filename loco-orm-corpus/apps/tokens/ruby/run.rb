# Tokens, ActiveRecord side (D1868). `ruby run.rb <db> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"
require "active_support/message_verifiers"
require "active_support/testing/time_helpers"
require "bcrypt"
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


include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end
ActiveModel::SecurePassword.min_cost = true
ActiveRecord.message_verifiers = ActiveSupport::MessageVerifiers.new { |salt, **| "corpus-secret-#{salt}" }
ActiveRecord.message_verifiers.rotate(serializer: JSON, url_safe: true)
ActiveRecord::Base.generated_token_verifier = ActiveRecord.message_verifiers["active_record/token_for"]

class User < ActiveRecord::Base
  has_secure_password
  has_secure_password :recovery_password, validations: false
  has_secure_token
  has_secure_token :auth_token, length: 36
  generates_token_for :email_confirmation, expires_in: 1.day do
    email
  end
  generates_token_for :password_reset, expires_in: 15.minutes do
    password_salt&.last(10)
  end
end

BASE58 = /\A[1-9A-HJ-NP-Za-km-z]+\z/

def at(seconds)
  travel_to(NOW + seconds) { yield }
end

def make(email, **attrs)
  User.create!({ email: email, password: "abc123" }.merge(attrs))
end

STEPS = {}

# T01 has_secure_password: digest, cost, authenticate.
STEPS["T01"] = lambda do
  u = make("t01@x")
  { cost: u.password_digest[4, 2], bcrypt: u.password_digest.start_with?("$2"), ok: !!u.authenticate("abc123"),
    bad: !!u.authenticate("nope"), empty: !!u.authenticate(""), nil: !!u.authenticate(nil) }
end

# T02 password confirmation.
STEPS["T02"] = lambda do
  bad = User.new(email: "t02@x", password: "abc", password_confirmation: "xyz")
  good = User.new(email: "t02b@x", password: "abc", password_confirmation: "abc")
  none = User.new(email: "t02c@x", password: "abc")
  { bad: [bad.valid?, bad.errors.to_hash], good: good.valid?, none: none.valid? }
end

# T03 presence of a password.
STEPS["T03"] = lambda do
  u = User.new(email: "t03@x")
  { blank: [u.valid?, u.errors.to_hash], empty: User.new(email: "t03b@x", password: "").valid?,
    updated_without: make("t03c@x").tap { |x| x.email = "t03d@x" }.valid? }
end

# T04 the 72-byte limit.
STEPS["T04"] = lambda do
  at72 = User.new(email: "t04@x", password: "a" * 72)
  at73 = User.new(email: "t04b@x", password: "a" * 73)
  multi72 = User.new(email: "t04c@x", password: "é" * 36)
  multi74 = User.new(email: "t04d@x", password: "é" * 37)
  { at72: at72.valid?, at73: [at73.valid?, at73.errors.to_hash], multi72: multi72.valid?, multi74: multi74.valid? }
end

# T05 authenticate_by.
STEPS["T05"] = lambda do
  u = make("t05@x")
  { found: User.authenticate_by(email: "t05@x", password: "abc123")&.email, wrong: User.authenticate_by(email: "t05@x", password: "no")&.email,
    missing: User.authenticate_by(email: "nobody@x", password: "abc123")&.email, nil_password: User.authenticate_by(email: "t05@x", password: nil)&.email,
    empty_password: User.authenticate_by(email: "t05@x", password: "")&.email, id: u.id.positive? }
end

# T06 a second password attribute without validations.
STEPS["T06"] = lambda do
  u = User.new(email: "t06@x", password: "abc123")
  u.recovery_password = "recover"
  u.save!
  { digest: !u.recovery_password_digest.nil?, ok: !!u.authenticate_recovery_password("recover"), bad: !!u.authenticate_recovery_password("abc123"),
    other: !!u.authenticate("recover") }
end

# T07 password_challenge.
STEPS["T07"] = lambda do
  u = make("t07@x")
  wrong = User.find(u.id)
  wrong.assign_attributes(password: "newpass", password_challenge: "wrong")
  right = User.find(u.id)
  right.assign_attributes(password: "newpass", password_challenge: "abc123")
  { wrong: [wrong.valid?, wrong.errors.to_hash], right: right.valid?, saved: right.save, now: !!User.find(u.id).authenticate("newpass") }
end

# T08 has_secure_token on create.
STEPS["T08"] = lambda do
  u = make("t08@x")
  { token: [u.token.size, !!(u.token =~ BASE58)], auth: [u.auth_token.size, !!(u.auth_token =~ BASE58)], distinct: u.token != u.auth_token,
    kept: make("t08b@x", token: "t" * 24).token == "t" * 24 }
end

# T09 regenerate.
STEPS["T09"] = lambda do
  u = make("t09@x")
  before = [u.token, u.auth_token]
  u.regenerate_token
  u.regenerate_auth_token
  stored = User.find(u.id)
  { changed: [u.token != before[0], u.auth_token != before[1]], sizes: [u.token.size, u.auth_token.size],
    persisted: [stored.token == u.token, stored.auth_token == u.auth_token] }
end

# T10 signed ids.
STEPS["T10"] = lambda do
  u = make("t10@x")
  sid = u.signed_id
  { found: User.find_signed(sid)&.email, same: User.find_signed(sid)&.id == u.id, bang: User.find_signed!(sid).email,
    tampered: User.find_signed(sid + "x")&.email, garbage: User.find_signed("nope")&.email,
    bang_bad: (User.find_signed!("nope") && nil rescue "invalid_signature"), stable: u.signed_id == sid }
end

# T11 signed id purposes.
STEPS["T11"] = lambda do
  u = make("t11@x")
  sid = u.signed_id(purpose: :invite)
  { plain: User.find_signed(sid)&.email, invite: User.find_signed(sid, purpose: :invite)&.email,
    other: User.find_signed(sid, purpose: :other)&.email, differs: u.signed_id != sid }
end

# T12 signed id expiry.
STEPS["T12"] = lambda do
  u = make("t12@x")
  sid = u.signed_id(expires_in: 1.hour)
  { now: User.find_signed(sid)&.email, half: at(1800) { User.find_signed(sid)&.email }, late: at(7200) { User.find_signed(sid)&.email },
    at_edge: at(3600) { User.find_signed(sid)&.email } }
end

# T13 a signed id of a deleted row.
STEPS["T13"] = lambda do
  u = make("t13@x")
  sid = u.signed_id
  u.destroy
  { find: User.find_signed(sid)&.email, bang: (User.find_signed!(sid) && nil rescue "not_found") }
end

# T14 generated tokens.
STEPS["T14"] = lambda do
  u = make("t14@x")
  tok = u.generate_token_for(:email_confirmation)
  { found: User.find_by_token_for(:email_confirmation, tok)&.email, other_purpose: User.find_by_token_for(:password_reset, tok)&.email,
    garbage: User.find_by_token_for(:email_confirmation, "nope")&.email, bang: User.find_by_token_for!(:email_confirmation, tok).email }
end

# T15 token expiry.
STEPS["T15"] = lambda do
  u = make("t15@x")
  tok = u.generate_token_for(:password_reset)
  { now: User.find_by_token_for(:password_reset, tok)&.email, ten: at(600) { User.find_by_token_for(:password_reset, tok)&.email },
    twenty: at(1200) { User.find_by_token_for(:password_reset, tok)&.email } }
end

# T16 a token ends when the data its block reads changes.
STEPS["T16"] = lambda do
  u = make("t16@x")
  tok = u.generate_token_for(:email_confirmation)
  u.update!(email: "t16-new@x")
  changed = User.find_by_token_for(:email_confirmation, tok)&.email
  u.update!(email: "t16@x")
  { changed: changed, restored: User.find_by_token_for(:email_confirmation, tok)&.email }
end

# T17 a password change ends a password reset token.
STEPS["T17"] = lambda do
  u = make("t17@x")
  tok = u.generate_token_for(:password_reset)
  before = User.find_by_token_for(:password_reset, tok)&.email
  u.update!(password: "another")
  { before: before, after: User.find_by_token_for(:password_reset, tok)&.email, fresh: User.find_by_token_for(:password_reset, u.generate_token_for(:password_reset))&.email }
end

# T18 the bang finders.
STEPS["T18"] = lambda do
  u = make("t18@x")
  tok = u.generate_token_for(:email_confirmation)
  bad = begin
    User.find_by_token_for!(:email_confirmation, "nope")
    nil
  rescue ActiveSupport::MessageVerifier::InvalidSignature
    "invalid_signature"
  end
  gone = begin
    u.destroy
    User.find_by_token_for!(:email_confirmation, tok)
    nil
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  { bad: bad, gone: gone }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
