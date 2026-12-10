# Secrets, ActiveRecord side (XF, D1837). `ruby run.rb <sqlite-path|pg-url> [SC01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

ActiveRecord::Encryption.configure(
  primary_key: "secrets-primary", deterministic_key: "secrets-det",
  key_derivation_salt: "secrets-salt", support_unencrypted_data: true, extend_queries: true,
  hash_digest_class: OpenSSL::Digest::SHA256 # load_defaults 7.1+, what Loco derives with
)
# `extend_queries` is wired by Rails' railtie; outside Rails the app installs it.
ActiveRecord::Encryption::ExtendedDeterministicQueries.install_support

class Account < ActiveRecord::Base
  self.filter_attributes = %w[token pin]
  encrypts :token, deterministic: true
  encrypts :tier, deterministic: true
  encrypts :email, deterministic: true, ignore_case: true
  encrypts :pin
  encrypts :recovery, previous: { key: "secrets-old" }
  serialize :prefs, type: Hash, coder: JSON
  store :profile, accessors: %i[theme lang], coder: JSON
end

class OldAccount < ActiveRecord::Base
  self.table_name = "accounts"
  encrypts :token, deterministic: true
  encrypts :tier, deterministic: true
  encrypts :recovery, key: "secrets-old"
end

class Stored < ActiveRecord::Base
  self.table_name = "accounts"
end

def names(rows) = rows.map(&:name).sort

def view(a)
  { id: a.id, name: a.name, token: a.token, tier: a.tier, email: a.email, pin: a.pin, recovery: a.recovery }
end

def by_name(n) = Account.find_by!(name: n)

STEPS = {}

STEPS["SC01"] = lambda do
  made = [["alice", "tok-a1", "pro", "Alice@Example.com", "1234"],
          ["bob", "tok-b2", "basic", "bob@example.com", "1234"],
          ["cara", "tok-c3", "pro", "CARA@Example.com", nil],
          ["dina", "tok-d4", "basic", "dina@example.com", "9999"],
          ["eli", "tok-e5", "basic", "eli@example.com", "0000"]].map do |n, t, tier, e, p|
    view(Account.create!(name: n, token: t, tier: tier, email: e, pin: p))
  end
  { created: made, reloaded: [view(by_name("alice")), view(by_name("cara"))] }
end

STEPS["SC02"] = lambda do
  { one: names(Account.where(token: "tok-b2")), miss: names(Account.where(token: "nope")),
    list: names(Account.where(token: %w[tok-a1 tok-e5 zzz])), legacy: names(Account.where(token: "tok-legacy-2")),
    count: Account.where(token: "tok-a1").count }
end

STEPS["SC03"] = lambda do
  found = ["alice@example.com", "ALICE@EXAMPLE.COM", "cara@example.com", "nobody@example.com"].map do |q|
    [q, Account.where(email: q).map(&:email)]
  end
  { found: found, legacy: names(Account.where(email: "ann.legacy@example.com")) }
end

STEPS["SC04"] = lambda do
  # `group(:tier).count` builds a Hash keyed by the decrypted value: the clear-text legacy row and the
  # encrypted rows share a key ("basic") and the later group overwrites the earlier (Ruby Hash collision,
  # calculations.rb execute_grouped_calculation). pluck returns every group as a row, like Loco's select.
  Account.group(:tier).pluck(:tier, Arel.sql("count(*)")).sort
end

STEPS["SC05"] = lambda do
  { pluck: Account.order(:id).pluck(:id, :token, :tier), tiers: Account.distinct.pluck(:tier).sort,
    distinct: Account.distinct.count(:tier) }
end

STEPS["SC06"] = lambda do
  { not_basic: names(Account.where.not(tier: "basic")), has_pro: Account.where(tier: "pro").exists?,
    has_gold: Account.where(tier: "gold").exists? }
end

STEPS["SC07"] = lambda do
  by_name("bob").update!(token: "tok-b2-new")
  old = names(Account.where(token: "tok-b2"))
  new = names(Account.where(token: "tok-b2-new"))
  n = Account.where(tier: "basic").update_all(tier: "free")
  { old: old, new: new, updated: n, free: names(Account.where(tier: "free")) }
end

STEPS["SC08"] = lambda do
  before = Account.count
  err = begin
    Account.create!(name: "dup", token: "tok-a1", tier: "pro", email: "dup@example.com")
    nil
  rescue ActiveRecord::RecordNotUnique
    "unique_violation"
  end
  { error: err, before: before, after: Account.count }
end

STEPS["SC09"] = lambda do
  OldAccount.create!(name: "oldie", token: "tok-old-1", tier: "legacy", recovery: "blue heron")
  { recovery: by_name("oldie").recovery, token_found: names(Account.where(token: "tok-old-1")) }
end

STEPS["SC10"] = lambda do
  a = by_name("alice")
  before = a.prefs
  a.update!(prefs: { "units" => "metric", "tz" => "UTC" })
  set = a.prefs
  a.update!(prefs: { "units" => "imperial" })
  raw = Stored.find_by!(name: "alice").prefs
  { null_reads: before, set: set, replaced: a.prefs, raw: raw && JSON.parse(raw) }
end

STEPS["SC11"] = lambda do
  a = by_name("cara")
  a.update!(theme: "dark", lang: "fr")
  a = by_name("cara")
  a.update!(theme: "light")
  a = by_name("cara")
  { theme: a.theme, lang: a.lang, other: a.profile["zzz"], raw: (r = Stored.find_by!(name: "cara").profile) && JSON.parse(r) }
end

STEPS["SC12"] = lambda do
  a = by_name("alice")
  strip = ->(s) { s.delete_prefix('"').delete_suffix('"') == s ? s : s }
  { token: strip.call(a.attribute_for_inspect(:token)), pin: strip.call(a.attribute_for_inspect(:pin)),
    name: a.attribute_for_inspect(:name), filters: Account.filter_attributes }
end

STEPS["SC13"] = lambda do
  a = by_name("alice")
  b = by_name("bob")
  { same_plain: a.pin == b.pin,
    different_cipher: Stored.find_by!(name: "alice").pin != Stored.find_by!(name: "bob").pin, rows: Stored.count }
end

STEPS["SC14"] = lambda do
  Account.order(:id).map { |a| view(a) }
end

STEPS["SC15"] = lambda do
  s = Stored.find_by!(name: "alice")
  { token: s.token, tier: s.tier, email: s.email }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
