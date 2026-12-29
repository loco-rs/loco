# tokensx2, ActiveRecord side (D2100). `ruby run.rb <db> [X01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "active_support/message_verifiers"
require "active_support/testing/time_helpers"
require_relative "../../stats"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end
ActiveRecord.message_verifiers = ActiveSupport::MessageVerifiers.new { |salt, **| "corpus-secret-#{salt}" }
ActiveRecord.message_verifiers.rotate(serializer: JSON, url_safe: true)
ActiveRecord::Base.generated_token_verifier = ActiveRecord.message_verifiers["active_record/token_for"]

class User < ActiveRecord::Base
  has_secure_token
  has_secure_token :init_token, on: :initialize
  generates_token_for :email_confirmation, expires_in: 1.day do
    email
  end
  generates_token_for :forever do
    email
  end
end

class Team < ActiveRecord::Base
  generates_token_for :email_confirmation, expires_in: 1.day do
    name
  end
end

BASE58 = /\A[1-9A-HJ-NP-Za-km-z]+\z/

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

def make(email) = User.create!(email: email)

STEPS = {}

# X01 a new record has no signed id; its token never finds anything.
STEPS["X01"] = lambda do
  raised = begin
    User.new(email: "x01@x").signed_id
    nil
  rescue ArgumentError => e
    e.message
  end
  raise "claim: a new record has no signed id" unless raised
  fresh = User.new(email: "x01@x")
  tok = fresh.generate_token_for(:email_confirmation)
  raise "claim: a new record can generate a token" unless tok.is_a?(String)
  { signed_id: raised, token_finds: User.find_by_token_for(:email_confirmation, tok)&.email,
    types: na("a create shape has no signed_id or token: only a record does") }
end

# X02 absolute expiry.
STEPS["X02"] = lambda do
  u = make("x02@x")
  sid = u.signed_id(expires_at: NOW + 3600)
  past = u.signed_id(expires_at: NOW - 1)
  { now: User.find_signed(sid)&.email, before: at(3599) { User.find_signed(sid)&.email }, edge: at(3600) { User.find_signed(sid)&.email },
    after: at(3601) { User.find_signed(sid)&.email }, past: User.find_signed(past)&.email }
end

# X03 purpose and expiry together.
STEPS["X03"] = lambda do
  u = make("x03@x")
  sid = u.signed_id(purpose: :invite, expires_in: 1.hour)
  plain = u.signed_id
  { right: User.find_signed(sid, purpose: :invite)&.email, late: at(7200) { User.find_signed(sid, purpose: :invite)&.email },
    wrong: User.find_signed(sid, purpose: :other)&.email, no_purpose: User.find_signed(sid)&.email,
    plain_with_purpose: User.find_signed(plain, purpose: :invite)&.email, bang_late: at(7200) { outcome { User.find_signed!(sid, purpose: :invite) } },
    bang_wrong: outcome { User.find_signed!(sid, purpose: :other) } }
end

# X04 a signed id belongs to its model.
STEPS["X04"] = lambda do
  user = User.find(1)
  team = Team.find(1)
  usid = user.signed_id
  tsid = team.signed_id
  { same_ids: user.id == team.id, user_finds: User.find_signed(usid)&.email, team_finds: Team.find_signed(tsid)&.name,
    user_in_team: Team.find_signed(usid)&.name, team_in_user: User.find_signed(tsid)&.email,
    differ: usid != tsid, bang: outcome { Team.find_signed!(usid) } }
end

# X05 a token belongs to its model.
STEPS["X05"] = lambda do
  user = User.find(1)
  team = Team.find(1)
  utok = user.generate_token_for(:email_confirmation)
  ttok = team.generate_token_for(:email_confirmation)
  { user_finds: User.find_by_token_for(:email_confirmation, utok)&.email, team_finds: Team.find_by_token_for(:email_confirmation, ttok)&.name,
    user_in_team: Team.find_by_token_for(:email_confirmation, utok)&.name, team_in_user: User.find_by_token_for(:email_confirmation, ttok)&.email,
    bang: outcome { Team.find_by_token_for!(:email_confirmation, utok) } }
end

# X06 a token without expiry.
STEPS["X06"] = lambda do
  u = make("x06@x")
  tok = u.generate_token_for(:forever)
  later = at(10 * 365 * 86_400) { User.find_by_token_for(:forever, tok)&.email }
  now_found = User.find_by_token_for(:forever, tok)&.email
  u.update!(email: "x06-new@x")
  { now: now_found, ten_years: later, expiring_token_differs: tok != u.generate_token_for(:email_confirmation) }
end

# X07 secure tokens on create and on initialize.
STEPS["X07"] = lambda do
  blank = User.create!(email: "x07a@x", token: "")
  nilled = User.create!(email: "x07b@x", token: nil)
  raise "claim: nil token is generated" unless nilled.token.size == 24
  kept = User.create!(email: "x07c@x", token: "k" * 24)
  fresh = User.new(email: "x07d@x")
  # Assigned after `new`, as the Rust step's `set` is: `new` has made the token by then, and the blank one stays.
  init_blank = User.new(email: "x07e@x")
  init_blank.init_token = ""
  init_blank.save!
  in_new = User.new(email: "x07g@x", init_token: "")
  raise "claim: a blank token given to new is replaced" unless in_new.init_token.size == 24
  init_kept = User.new(email: "x07f@x", init_token: "mine")
  { blank: [blank.token.size, !!(blank.token =~ BASE58)], nil: na("token is a String column in Rust: there is no nil to pass"), kept: kept.token == "k" * 24,
    new_has_init: [fresh.init_token.size, !!(fresh.init_token =~ BASE58)], new_has_token: fresh.token.nil?,
    init_blank: init_blank.init_token.size, init_blank_in_new: na("new takes no values in Rust: set comes after it"), init_kept: init_kept.init_token,
    saved_init_same: (fresh.save! && User.find(fresh.id).init_token == fresh.init_token) }
end

# X08 regenerate writes the row and touches updated_at.
STEPS["X08"] = lambda do
  u = make("x08@x")
  before = [u.token, u.updated_at]
  at(100) { u.regenerate_token }
  stored = User.find(u.id)
  { changed: stored.token != before[0], size: stored.token.size, memory_equals_stored: u.token == stored.token,
    updated_moved: (stored.updated_at - before[1]).round, created_kept: stored.created_at.to_i == NOW.to_i,
    dirty: na("a record is a value: regenerate writes the one column of the stored row") }
end

# X09 the bang finders' errors.
STEPS["X09"] = lambda do
  u = make("x09@x")
  sid = u.signed_id(expires_in: 1.hour)
  tok = u.generate_token_for(:email_confirmation)
  v = {
    signed_ok: outcome { User.find_signed!(sid) },
    signed_expired: at(7200) { outcome { User.find_signed!(sid) } },
    signed_tampered: outcome { User.find_signed!(sid + "x") },
    token_ok: outcome { User.find_by_token_for!(:email_confirmation, tok) },
    token_expired: at(2 * 86_400) { outcome { User.find_by_token_for!(:email_confirmation, tok) } },
    token_other_purpose: outcome { User.find_by_token_for!(:forever, tok) },
    token_data_changed: begin
      u.update!(email: "x09-new@x")
      outcome { User.find_by_token_for!(:email_confirmation, tok) }
    end
  }
  u.destroy
  v[:signed_deleted] = outcome { User.find_signed!(sid) }
  v[:token_deleted] = outcome { User.find_by_token_for!(:email_confirmation, u.generate_token_for(:email_confirmation)) }
  v
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
