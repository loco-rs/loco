require "json"
require_relative "models"

T0 = Time.utc(2026, 1, 1)

def migrate
  ActiveRecord::Migration.verbose = false
  CreateSchema.migrate(:up)
  "ok"
end

def seed
  # created_at/updated_at are set by AR itself (record timestamps) -- we travel nothing; see REPORT
  alice = User.create!(email: "alice@x.test", name: "Alice")
  bob = User.create!(email: "bob@x.test", name: "Bob")
  alice.posts.create!(title: "A1", body: "b", votes: 5, published_at: Time.utc(2026, 1, 1))
  alice.posts.create!(title: "A2", body: nil, votes: 20, published_at: Time.utc(2026, 2, 1))
  alice.posts.create!(title: "A3", body: "b", votes: 30, published_at: nil)
  bob.posts.create!(title: "B1", body: nil, votes: 15, published_at: Time.utc(2026, 3, 1))
  { users: User.count, posts: Post.count }
end

def find
  { by_pk: User.find(1).email, by_email: User.find_by!(email: "bob@x.test").email }
end

def filter
  Post.where("votes > ?", 10).where.not(published_at: nil).order(published_at: :desc).limit(10).pluck(:title)
end

def update
  post = Post.find_by!(title: "A1")
  post.title = "A1-edited"
  post.save!
  post.title
end

def eager
  users = User.includes(:posts).order(:id).map do |u|
    { email: u.email, posts: u.posts.map(&:title).sort }
  end
  posts = Post.includes(:user).order(:id).map { |p| { title: p.title, email: p.user.email } }
  { users_with_posts: users, posts_with_user: posts }
end

def count
  User.left_joins(:posts).group(:email).order("users.id").count("posts.id")
end

def paginate
  page, per = 2, 2
  rel = Post.order(:id)
  { titles: rel.offset((page - 1) * per).limit(per).pluck(:title), total: rel.count }
end

def txn
  err = nil
  begin
    ActiveRecord::Base.transaction do
      carol = User.create!(email: "carol@x.test", name: "Carol")
      carol.posts.create!(title: "C1")
      raise "deliberate failure"
    end
  rescue => e
    err = e.message
  end
  users = User.where(email: "carol@x.test").count
  posts = Post.where(title: "C1").count
  raise "rollback failed" unless users.zero? && posts.zero?
  { error: err, carol_rows: users, c1_rows: posts }
end

def delete
  Post.find_by!(title: "B1").destroy!
  Post.count
end

if $PROGRAM_NAME == __FILE__
  Dir.mkdir("data") unless Dir.exist?("data")
  connect("data/scenario.db")
  captured = []
  ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
    captured << payload[:sql].gsub(/\s+/, " ").strip
  end
  out = {}
  sql = {}
  %i[migrate seed find filter update eager count paginate txn delete].each do |op|
    captured.clear
    out[op] = send(op)
    sql[op] = captured.dup
  end
  out[:sql] = sql
  puts JSON.pretty_generate(out)
end
