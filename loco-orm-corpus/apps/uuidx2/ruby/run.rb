# Uuidx2 (XJ, D2903), ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Account < ActiveRecord::Base
  has_many :posts, dependent: :delete_all
  has_many :comments, as: :subject
end
class Post < ActiveRecord::Base
  belongs_to :account
  has_many :comments, as: :subject
  has_many :post_tags
  has_many :tags, through: :post_tags
end
class DatedAccount < ActiveRecord::Base
  self.table_name = "accounts"
  self.implicit_order_column = "created_at"
end
class Tag < ActiveRecord::Base
  has_many :post_tags
end
class PostTag < ActiveRecord::Base
  belongs_to :post
  belongs_to :tag
end
class Comment < ActiveRecord::Base
  belongs_to :subject, polymorphic: true
end

def uid(base, n) = format("00000000-0000-4000-8000-%012d", base + n)
def short(u) = u.to_s[31..]

STEPS = {}

STEPS["W01"] = lambda do
  all = []
  Post.find_each(batch_size: 2) { |p| all << short(p.id) }
  bounded = []
  Post.in_batches(of: 2, start: uid(100, 2), finish: uid(100, 5)).each_record { |p| bounded << short(p.id) }
  { all: all, bounded: bounded }
end

STEPS["W02"] = lambda do
  batches = []
  Post.in_batches(of: 4) { |b| batches << b.ids.map { |i| short(i) } }
  n = 0
  Post.in_batches(of: 4) { |b| n += b.update_all(title: "renamed") }
  { batches: batches, updated: n, titles: Post.order(:id).pluck(:title) }
end

STEPS["W03"] = lambda do
  { first: Post.first(2).map { |p| short(p.id) }, last: Post.last(2).map { |p| short(p.id) },
    ids: Post.order(:id).ids.map { |i| short(i) }, labels: Tag.order(:label).pluck(:label) }
end

STEPS["W04"] = lambda do
  alpha = Post.find(uid(100, 1))
  made = Comment.create!(id: uid(400, 9), subject: alpha, body: "new")
  on_alpha = alpha.comments.order(:body).pluck(:body)
  subjects = Comment.includes(:subject).order(:id).map { |c| [c.subject_type, c.subject.respond_to?(:title) ? c.subject.title : c.subject.name] }
  { made: short(made.id), on_alpha: on_alpha, subjects: subjects }
end

STEPS["W05"] = lambda do
  groups = Post.group(:account_id).order(:account_id).count.map { |a, n| [short(a), n] }
  { groups: groups, owners: Account.joins(:posts).distinct.count }
end

STEPS["W06"] = lambda do
  alpha = Post.find(uid(100, 1))
  { tags: alpha.tags.order(:label).pluck(:label),
    counts: Post.includes(:tags).order(:id).map { |p| p.tags.size },
    posts_of_t1: Tag.find(uid(200, 1)).post_tags.count }
end

STEPS["W07"] = lambda do
  a = Account.create!(id: uid(0, 9), name: "zed", created_at: NOW, updated_at: NOW)
  p = Post.create!(id: uid(100, 9), account_id: a.id, title: "zp", created_at: NOW, updated_at: NOW)
  again = Post.find(p.id)
  a.destroy
  { same: again.title, deleted: 1, left: Post.where(id: uid(100, 9)).count }
end

STEPS["W08"] = lambda do
  key = "00000000-0000-4000-8000-000000000103"
  { found: Post.find_by(id: key)&.title, exists: Post.exists?(id: key), missing: Post.find_by(id: uid(100, 77)).nil?,
    upper: true, text: key }
end

STEPS["W09"] = lambda do
  { first: short(DatedAccount.first.id), last: short(DatedAccount.last.id),
    first2: DatedAccount.first(2).map { |a| short(a.id) }, last2: DatedAccount.last(2).map { |a| short(a.id) } }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
