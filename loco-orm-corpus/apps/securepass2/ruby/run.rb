# securepass2, ActiveRecord side (D2107). `ruby run.rb <db> [P01 ..]` prints one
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
  has_secure_password :recovery_password, reset_token: { expires_in: 1.hour }
  has_secure_password :pin, reset_token: false
end

def at(seconds)
  travel_to(NOW + seconds) { yield }
end

def na(why) = { "n_a" => why }

def outcome
  yield
  "ok"
rescue ActiveSupport::MessageVerifier::InvalidSignature
  "invalid_signature"
rescue ActiveRecord::RecordNotFound
  "not_found"
end

def make(email) = User.create!(email: email, password: "abc123", recovery_password: "recover", pin: "1234")

STEPS = {}

# P01 the default reset token.
STEPS["P01"] = lambda do
  u = make("p01@x")
  token = u.password_reset_token
  { found: User.find_by_password_reset_token(token)&.email, garbage: User.find_by_password_reset_token("nope")&.email,
    tampered: User.find_by_password_reset_token(token + "x")&.email,
    at_899: at(899) { User.find_by_password_reset_token(token)&.email },
    at_900: at(900) { User.find_by_password_reset_token(token)&.email },
    at_901: at(901) { User.find_by_password_reset_token(token)&.email }, stable: token == u.password_reset_token }
end

# P02 what ends a token.
STEPS["P02"] = lambda do
  u = make("p02@x")
  token = u.password_reset_token
  u.update!(email: "p02-new@x")
  after_email = User.find_by_password_reset_token(token)&.email
  u.update!(password: "abc123")
  after_same = User.find_by_password_reset_token(token)&.email
  fresh = u.password_reset_token
  { after_email: after_email, after_same_password: after_same, fresh: User.find_by_password_reset_token(fresh)&.email }
end

# P03 a custom attribute.
STEPS["P03"] = lambda do
  u = make("p03@x")
  password = u.password_reset_token
  recovery = u.recovery_password_reset_token
  { recovery_found: User.find_by_recovery_password_reset_token(recovery)&.email,
    recovery_at_3599: at(3599) { User.find_by_recovery_password_reset_token(recovery)&.email },
    recovery_at_3601: at(3601) { User.find_by_recovery_password_reset_token(recovery)&.email },
    password_token_as_recovery: User.find_by_recovery_password_reset_token(password)&.email,
    recovery_token_as_password: User.find_by_password_reset_token(recovery)&.email,
    names: %w[password_reset recovery_password_reset], differ: password != recovery }
end

# P04 reset_token: false.
STEPS["P04"] = lambda do
  u = make("p04@x")
  raise "claim: reset_token false defines no methods" if u.respond_to?(:pin_reset_token) || User.respond_to?(:find_by_pin_reset_token)
  na("a column with `reset_token = false` has no `ResetsPassword`: calling it does not compile (Rails: NoMethodError)")
end

# P05 the bang finders' errors.
STEPS["P05"] = lambda do
  u = make("p05@x")
  token = u.password_reset_token
  bang = ->(t) { outcome { User.find_by_password_reset_token!(t) } }
  ok = bang.(token)
  bad = bang.("nope")
  expired = at(901) { bang.(token) }
  u.update!(password: "other")
  changed = bang.(token)
  fresh = u.password_reset_token
  u.destroy
  { ok: ok, bad: bad, expired: expired, changed: changed, deleted: bang.(fresh) }
end

# P06 another user's token finds that user.
STEPS["P06"] = lambda do
  a = make("p06a@x")
  b = make("p06b@x")
  ta = a.password_reset_token
  tb = b.password_reset_token
  { a: User.find_by_password_reset_token(ta)&.email, b: User.find_by_password_reset_token(tb)&.email, differ: ta != tb,
    as_purpose: User.find_by_token_for(:password_reset, ta)&.email }
end

# P07 the defaults.
STEPS["P07"] = lambda do
  u = make("p07@x")
  { password_expires_in: u.password_reset_token_expires_in.to_i, recovery_expires_in: u.recovery_password_reset_token_expires_in.to_i }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
