# I18nerr, ActiveRecord side (D2800). `ruby run.rb <db> [I01 ..]` prints one {"step","value"} line per step. Every step
# builds its translations itself (a fresh I18n backend) and prints what a person would read: `{"ok", "full", "each"}`.
require "active_record"
require "json"
I18n.enforce_available_locales = false
ActiveModel::Error.i18n_customize_full_message = false

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)

class Post < ActiveRecord::Base
  self.inheritance_column = "kind"
  has_many :comments
  validates :title, presence: true, length: { minimum: 3, maximum: 10 }
  validates :qty, numericality: { greater_than: 0 }
  validates :status, inclusion: { in: %w[draft live] }
end
class FeaturedPost < Post
end
class Comment < ActiveRecord::Base
  belongs_to :post
  validates :body, presence: true
end

# A fresh backend holding the library defaults and the step's translations.
def translations(en = {}, extra = {})
  I18n.backend = I18n::Backend::Simple.new
  I18n.backend.send(:init_translations)
  I18n.backend.store_translations(:en, en) unless en.empty?
  extra.each { |loc, t| I18n.backend.store_translations(loc, t) }
  I18n.locale = :en
end

def show(rec)
  ok = rec.valid?
  { ok: ok, full: rec.errors.full_messages, each: rec.errors.map { |e| [e.attribute.to_s, e.message] } }
end

def bad = Post.new(title: "", qty: 0, status: "x")
def short = Post.new(title: "ab", qty: 1, status: "draft")
def long = Post.new(title: "abcdefghijkl", qty: 1, status: "draft")

STEPS = {}

# I01 the library defaults.
STEPS["I01"] = lambda do
  translations
  { blank: show(bad), short: show(short), long: show(long), ok: show(Post.new(title: "fine", qty: 1, status: "live")),
    comment: show(Comment.new(body: "")) }
end

# I02 a message for a kind, for every model: errors.messages.<kind> and activerecord.errors.messages.<kind>.
STEPS["I02"] = lambda do
  translations(errors: { messages: { blank: "must be filled in" } })
  a = show(bad)
  translations(errors: { messages: { blank: "must be filled in" } }, activerecord: { errors: { messages: { blank: "is needed" } } })
  b = show(bad)
  { errors_messages: a, activerecord_messages: b }
end

# I03 a message for a kind on one model: activerecord.errors.models.<model>.<kind>.
STEPS["I03"] = lambda do
  translations(activerecord: { errors: { models: { post: { blank: "cannot be empty", inclusion: "is not allowed" } } } })
  { post: show(bad), comment: show(Comment.new(body: "")) }
end

# I04 a message for one attribute: activerecord.errors.models.<model>.attributes.<attr>.<kind>.
STEPS["I04"] = lambda do
  translations(activerecord: { errors: { models: { post: { attributes: { title: { blank: "needs a title", too_short: "is too brief (%{count})" },
                                                                          qty: { greater_than: "must be positive" } } } } } })
  { blank: show(bad), short: show(short) }
end

# I05 which scope wins: attribute, model, activerecord.errors.messages, errors.messages, the built-in.
STEPS["I05"] = lambda do
  all = { errors: { messages: { blank: "E" } },
          activerecord: { errors: { messages: { blank: "A" }, models: { post: { blank: "M", attributes: { title: { blank: "T" } } } } } } }
  out = {}
  translations(all)
  out[:all] = Post.new(title: "", qty: 1, status: "live").tap(&:valid?).errors[:title]
  all[:activerecord][:errors][:models][:post][:attributes][:title].delete(:blank)
  translations(all)
  out[:no_attribute] = Post.new(title: "", qty: 1, status: "live").tap(&:valid?).errors[:title]
  all[:activerecord][:errors][:models][:post].delete(:blank)
  translations(all)
  out[:no_model] = Post.new(title: "", qty: 1, status: "live").tap(&:valid?).errors[:title]
  all[:errors][:attributes] = { title: { blank: "G" } }
  all[:activerecord][:errors][:messages].delete(:blank)
  translations(all)
  out[:no_activerecord] = Post.new(title: "", qty: 1, status: "live").tap(&:valid?).errors[:title]
  all[:errors].delete(:attributes)
  translations(all)
  out[:no_attributes] = Post.new(title: "", qty: 1, status: "live").tap(&:valid?).errors[:title]
  all[:errors][:messages].delete(:blank)
  translations(all)
  out[:none] = Post.new(title: "", qty: 1, status: "live").tap(&:valid?).errors[:title]
  out
end

# I06 attribute names: activerecord.attributes.<model>.<attr>, in messages and human_attribute_name.
STEPS["I06"] = lambda do
  translations(activerecord: { attributes: { post: { title: "Headline", qty: "Quantity" } } })
  { full: show(bad)[:full], human: [Post.human_attribute_name(:title), Post.human_attribute_name(:qty), Post.human_attribute_name(:status),
                                     Post.human_attribute_name("author_name"), Post.human_attribute_name(:title, default: "Fallback"),
                                     Post.human_attribute_name(:unknown, default: "Fallback")] }
end

# I07 model names: activerecord.models.<model> and its plural forms.
STEPS["I07"] = lambda do
  translations(activerecord: { models: { post: { one: "Article", other: "Articles" }, comment: "Remark" } })
  { post: [Post.model_name.human, Post.model_name.human(count: 1), Post.model_name.human(count: 2), Post.model_name.human(count: 0)],
    comment: [Comment.model_name.human, Comment.model_name.human(count: 3)], plain: FeaturedPost.model_name.human }
end

# I08 full_message formats: errors.format always; the model's and the attribute's once `i18n_customize_full_message` is on.
STEPS["I08"] = lambda do
  translations(errors: { format: "%{message} (%{attribute})" })
  a = show(bad)[:full]
  translations(errors: { format: "%{message} (%{attribute})" }, activerecord: { errors: { models: { post: { format: "%{attribute}: %{message}" } } } })
  off = show(bad)[:full]
  ActiveModel::Error.i18n_customize_full_message = true
  translations(errors: { format: "%{message} (%{attribute})" }, activerecord: { errors: { models: { post: { format: "%{attribute}: %{message}" } } } })
  b = show(bad)[:full]
  translations(errors: { format: "%{message} (%{attribute})" },
               activerecord: { errors: { models: { post: { format: "%{attribute}: %{message}", attributes: { title: { format: "!! %{message}" } } } } } })
  c = show(bad)[:full]
  out = { global: a, customize_off: off, model: b, attribute: c, comment: show(Comment.new(body: ""))[:full] }
  ActiveModel::Error.i18n_customize_full_message = false
  out
end

# I09 interpolation: %{attribute}, %{model}, %{count}, %{value}.
STEPS["I09"] = lambda do
  translations(activerecord: { errors: { messages: { too_short: "%{attribute} of %{model} needs %{count}+ (got %{value})",
                                                     inclusion: "%{value} is not a %{attribute}" } } })
  { short: show(short), bad: show(bad) }
end

# I10 the message of the rule itself: a string with and without interpolation.
STEPS["I10"] = lambda do
  klass = Class.new(ActiveRecord::Base) do
    self.table_name = "posts"
    def self.name = "Post"
    validates :title, presence: { message: "must be set" }, length: { minimum: 3, message: "%{attribute} is under %{count}" }
    validates :qty, numericality: { greater_than: 0, message: "has to be above %{count}" }
  end
  translations
  { string: show(klass.new(title: "", qty: 0)) }
end

# I11 lookup_ancestors: a subclass reads its parent's entries.
STEPS["I11"] = lambda do
  translations(activerecord: { attributes: { post: { title: "Headline" } }, models: { post: "Article" },
                               errors: { models: { post: { attributes: { title: { blank: "(post) empty" } } } } } })
  rec = FeaturedPost.new(title: "", qty: 1, status: "live")
  { full: show(rec), human: [FeaturedPost.human_attribute_name(:title), FeaturedPost.model_name.human] }
end

# I12 base errors: a string and the library's messages.
STEPS["I12"] = lambda do
  translations
  rec = Post.new(title: "fine", qty: 1, status: "live")
  rec.valid?
  rec.errors.add(:base, "something is off")
  rec.errors.add(:base, :invalid)
  rec.errors.add(:title, "custom text")
  { each: rec.errors.map { |e| [e.attribute.to_s, e.message] }, full: rec.errors.full_messages, base: rec.errors[:base] }
end

# I13 another locale.
STEPS["I13"] = lambda do
  de = { errors: { messages: { blank: "darf nicht leer sein", inclusion: "ist kein gültiger Wert", too_short: "ist zu kurz (mindestens %{count})", greater_than: "muss größer als %{count} sein" }, format: "%{attribute} %{message}" },
         activerecord: { attributes: { post: { title: "Titel", status: "Zustand" } } } }
  translations({}, de: de)
  out = I18n.with_locale(:de) { show(bad) }
  { de: out, en: show(bad), human_de: I18n.with_locale(:de) { Post.human_attribute_name(:title) } }
end

# I14 fallback from en-US to en, and from de-AT to de.
STEPS["I14"] = lambda do
  I18n.backend = Class.new(I18n::Backend::Simple) { include I18n::Backend::Fallbacks }.new
  I18n.backend.send(:init_translations)
  I18n.backend.store_translations(:en, errors: { messages: { blank: "en blank" } })
  I18n.backend.store_translations(:"en-US", errors: { messages: { inclusion: "us inclusion" } })
  I18n.backend.store_translations(:de, errors: { messages: { blank: "de leer", inclusion: "de falsch" } })
  I18n.available_locales = %i[en en-US de de-AT]
  I18n.fallbacks = I18n::Locale::Fallbacks.new(en: [:en], "en-US": [:"en-US", :en], "de-AT": [:"de-AT", :de, :en])
  out = {}
  I18n.with_locale(:"en-US") { out[:en_us] = show(bad)[:each] }
  I18n.with_locale(:"de-AT") { out[:de_at] = show(bad)[:each] }
  out
end

# I15 asking the errors: messages_for, full_messages_for, added?, where, details.
STEPS["I15"] = lambda do
  translations
  rec = bad
  rec.valid?
  e = rec.errors
  { messages_for: e.messages_for(:title), full_for: e.full_messages_for(:title), added: [e.added?(:title, :blank), e.added?(:title, :too_short, count: 3),
    e.added?(:title, :too_short, count: 4), e.added?(:qty, :blank)], where: e.where(:title).map(&:type), details: e.details.transform_values { |v| v.map { |d| d[:error] } },
    include: [e.include?(:title), e.include?(:comments)], count: [e.size, e.count], keys: e.attribute_names.map(&:to_s) }
end

# I16 generate_message and the objects behind it.
STEPS["I16"] = lambda do
  translations(activerecord: { errors: { models: { post: { attributes: { title: { blank: "needs a title" } } } } } })
  rec = Post.new
  { blank: rec.errors.generate_message(:title, :blank), too_short: rec.errors.generate_message(:title, :too_short, count: 3),
    other: rec.errors.generate_message(:qty, :greater_than, count: 0) }
end

# I17 associations: validates_associated and a child's errors under the parent.
STEPS["I17"] = lambda do
  klass = Class.new(ActiveRecord::Base) do
    self.table_name = "posts"
    def self.name = "Post"
    has_many :comments, foreign_key: :post_id, autosave: true
    validates_associated :comments
  end
  translations(activerecord: { attributes: { post: { comments: "Remarks" }, "post/comments": { body: "Text" } } })
  rec = klass.new(title: "fine", qty: 1, status: "live")
  rec.comments.build(body: "")
  rec.valid?
  { full: rec.errors.full_messages, each: rec.errors.map { |e| [e.attribute.to_s, e.message] } }
end

# I18 RecordInvalid and its message.
STEPS["I18"] = lambda do
  translations
  a = begin; Post.create!(title: "", qty: 0, status: "x"); rescue ActiveRecord::RecordInvalid => e; e.message; end
  translations(errors: { messages: { record_invalid: "Rejected: %{errors}" } })
  b = begin; Post.create!(title: "", qty: 0, status: "x"); rescue ActiveRecord::RecordInvalid => e; e.message; end
  translations(activerecord: { errors: { messages: { record_invalid: "Not saved: %{errors}" } } })
  c = begin; Post.create!(title: "", qty: 0, status: "x"); rescue ActiveRecord::RecordInvalid => e; e.message; end
  { default: a, errors_scope: b, activerecord_scope: c }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
