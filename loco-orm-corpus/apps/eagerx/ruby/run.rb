# eagerx, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Author < ActiveRecord::Base
  has_many :posts
  has_many :published_posts, -> { where(status: "published") }, class_name: "Post"
end
class Post < ActiveRecord::Base
  belongs_to :author
end

$queries = 0
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, p|
  $queries += 1 if p[:name] != "SCHEMA" && p[:sql].to_s.lstrip.upcase.start_with?("SELECT")
end

def counted
  $queries = 0
  v = yield
  { v: v, q: $queries }
end

def shape(authors, rel = :posts)
  authors.map { |a| [a.name, a.public_send(rel).map(&:title).sort] }
end

STEPS = {}
STEPS["X01"] = -> { counted { shape(Author.eager_load(:posts).order(:id).limit(2).to_a) } }
STEPS["X02"] = -> { counted { shape(Author.eager_load(:posts).order(:id).limit(2).offset(1).to_a) } }
STEPS["X03"] = -> { counted { shape(Author.eager_load(:posts).where(posts: { status: "draft" }).order(:id).limit(2).to_a) } }
STEPS["X04"] = -> { counted { shape(Author.eager_load(:posts).order("authors.name DESC").limit(2).to_a) } }
STEPS["X05"] = -> { counted { shape(Author.eager_load(:published_posts).order(:id).limit(3).to_a, :published_posts) } }
STEPS["X06"] = -> { counted { a = Author.eager_load(:posts).order(:id).first; [a.name, a.posts.map(&:title).sort] } }

STEPS["X07"] = -> { counted { shape(Author.eager_load(:posts).order("posts.title").limit(2).to_a) } }

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
