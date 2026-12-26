# uuid, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Account < ActiveRecord::Base
  has_many :posts
end

class DatedAccount < ActiveRecord::Base
  self.table_name = "accounts"
  self.implicit_order_column = "created_at"
end

class Post < ActiveRecord::Base
  belongs_to :account
end

def acct(n) = format("00000000-0000-4000-8000-%012d", n)
def post(n) = format("00000000-0000-4000-8000-%012d", 100 + n)

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

def attempt
  yield
  "ok"
rescue ActiveRecord::ActiveRecordError => e
  label(e)
end

STEPS = {}

STEPS["U01"] = lambda do
  next { skipped: "postgres-only" } unless IS_PG

  a = Account.create!(name: "gen-a", created_at: NOW, updated_at: NOW)
  b = Account.create!(name: "gen-b", created_at: NOW, updated_at: NOW)
  shape = ->(u) { u == u.downcase && u.length == 36 && u[14] == "4" }
  n = Account.count
  Account.where(name: %w[gen-a gen-b]).delete_all # the ids are random: keep the dump comparable
  { shape: [shape.(a.id), shape.(b.id)], distinct: a.id != b.id, accounts: n }
end

STEPS["U02"] = lambda do
  { first: Post.first&.id, last: Post.last&.id,
    dated_first: DatedAccount.first&.name, dated_last: DatedAccount.last&.name }
end

STEPS["U03"] = lambda do
  owner = Post.find(post(3)).account
  ann = Account.find(acct(1))
  loaded = Account.where(id: [acct(1), acct(2)]).order(:name).preload(:posts)
  { owner: owner.name, ann: ann.posts.map(&:title).sort,
    loaded: loaded.map { |a| [a.name, a.posts.size] } }
end

STEPS["U04"] = lambda do
  missing = attempt { Account.find("00000000-0000-4000-8000-0000000fffff") }
  by = Account.find_by(id: "00000000-0000-4000-8000-0000000fffff")&.name
  malformed = attempt { Account.find("not-a-uuid") }
  { missing: missing, find_by: by, malformed: malformed }
end

STEPS["U05"] = lambda do
  rows = [
    { id: post(1), account_id: acct(1), title: "dup", created_at: NOW, updated_at: NOW },
    { id: post(7), account_id: acct(1), title: "eta", created_at: NOW, updated_at: NOW },
    { id: post(8), account_id: acct(1), title: "theta", created_at: NOW, updated_at: NOW }
  ]
  strict = begin
    Post.insert_all!([rows.first]).length.to_s
  rescue ActiveRecord::ActiveRecordError => e
    label(e)
  end
  inserted = Post.insert_all(rows).length
  ids = Post.order(:id).pluck(:id)
  { inserted: inserted, strict: strict, ids: ids, count: ids.size }
end

STEPS["U06"] = lambda do
  titles = Post.where(id: [post(8), post(2), post(5)]).order(:id).map(&:title)
  per = Post.group(:account_id).count.map { |a, n| [a, n] }.sort
  { titles: titles, per_account: per }
end

STEPS["U07"] = lambda do
  dee = Account.find(acct(4))
  dee.update!(name: "dee2")
  dup = attempt { Account.create!(id: acct(4), name: "clash", created_at: NOW, updated_at: NOW) }
  orphan = attempt do
    Post.create!(id: post(9), account_id: "00000000-0000-4000-8000-00000000ffff", title: "orphan",
                 created_at: NOW, updated_at: NOW)
  end
  Account.find(acct(4)).delete
  gone = Account.find_by(id: acct(4)).nil?
  { renamed: dee.name, dup: dup, orphan: orphan, gone: gone, accounts: Account.count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
