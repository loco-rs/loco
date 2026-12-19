# Side by side: the Rails way

## (i) Post model (`app/models/post.rb`)

```ruby
class Post < ApplicationRecord
  belongs_to :author, class_name: "User"
  has_many :comments, dependent: :destroy
  has_and_belongs_to_many :tags

  validates :title, presence: true, length: { maximum: 200 }
  validates :content, presence: true
  validates :slug, presence: true, uniqueness: true

  before_validation :generate_slug, on: :create, if: -> { slug.blank? }

  scope :published, -> { where(published_at: ..Time.current) }
  scope :recent, -> { order(published_at: :desc, id: :desc) }
  scope :tagged, ->(name) { where(id: joins(:tags).where(tags: { name: }).select(:id)) }

  def self.feed(page, per_page, tag = nil)
    posts = published.recent
    posts = posts.tagged(tag) if tag
    [posts.includes(:author, :tags).offset((page - 1) * per_page).limit(per_page), posts.count]
  end

  def self.create_with_tags(attrs, tag_names)
    post = new(attrs)
    post.tags = Array(tag_names).uniq.map { |name| Tag.find_or_initialize_by(name:) }
    post.save
    post
  end

  def publish
    update(published_at: Time.current)
  end

  def api_json(comments: false)
    json = { id:, title:, slug:, content:, published_at: published_at&.iso8601, comments_count:,
             author: author.slice(:id, :name), tags: tags.map(&:name).sort }
    json[:comments] = self.comments.includes(:author).order(:id).map(&:api_json) if comments
    json
  end

  private

  def generate_slug
    self.slug = title.to_s.parameterize
  end
end
```

## (ii) Post.feed (in `app/models/post.rb`)

```ruby
  def self.feed(page, per_page, tag = nil)
    posts = published.recent
    posts = posts.tagged(tag) if tag
    [posts.includes(:author, :tags).offset((page - 1) * per_page).limit(per_page), posts.count]
  end
```

## (iii) Controller index action (`app/controllers/api/posts_controller.rb`)

```ruby
  def index
    page = [params.fetch(:page, 1).to_i, 1].max
    per_page = params.fetch(:per_page, 20).to_i.clamp(1, 100)
    posts, total = Post.feed(page, per_page, params[:tag])
    render json: { data: posts.map(&:api_json),
                   meta: { page:, per_page:, total:, total_pages: total.fdiv(per_page).ceil } }
  end
```
