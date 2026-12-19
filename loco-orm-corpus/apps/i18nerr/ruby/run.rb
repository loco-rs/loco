# i18nerr, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Post < ActiveRecord::Base
  validates :title, presence: true, length: { minimum: 5 }
  validates :views, numericality: { greater_than: 0 }
end

def store(h)
  I18n.backend.reload!
  I18n.t(:"errors.messages.blank") # load the library locale files first: the app's entries win over them
  I18n.backend.store_translations(:en, h)
end

def broken(**attrs)
  p = Post.new(**attrs)
  p.valid?
  p
end

STEPS = {}

STEPS["E01"] = lambda do
  store({})
  default = [Post.human_attribute_name(:title), Post.human_attribute_name(:views), Post.model_name.human]
  store(activerecord: { attributes: { post: { title: "Headline" } }, models: { post: "Article" } })
  { default: default, custom: [Post.human_attribute_name(:title), Post.human_attribute_name(:views), Post.model_name.human] }
end

STEPS["E02"] = lambda do
  store(activerecord: { errors: { models: { post: {
    attributes: { title: { blank: "needs a headline" } }, too_short: "short at %{count}" } },
    messages: { greater_than: "needs more than %{count}" } } },
        errors: { messages: { not_a_number: "is not numeric" } })
  p = broken(title: "", views: -1)
  q = broken(title: "ab", views: 0)
  { blank_and_short: p.errors.messages_for(:title), views: p.errors.messages_for(:views),
    short_nil: q.errors.messages_for(:title) + q.errors.messages_for(:views) }
end

STEPS["E03"] = lambda do
  store(activerecord: { attributes: { post: { title: "Headline", views: "Hits" } } })
  p = broken(title: "", views: -1)
  { full: p.errors.full_messages }
end

STEPS["E04"] = lambda do
  # `RecordInvalid` reads `activerecord.errors.messages.record_invalid` first (the library file defines it), so the
  # override must sit there; the global `errors.messages.record_invalid` is only its fallback.
  store(activerecord: { errors: { messages: { record_invalid: "Oops: %{errors}" } } })
  text = begin
    Post.create!(title: "", views: 1)
    nil
  rescue ActiveRecord::RecordInvalid => e
    e.message
  end
  { text: text }
end

STEPS["E05"] = lambda do
  store(activerecord: { attributes: { post: { title: "Headline" } },
                        errors: { models: { post: { attributes: {
                          title: { too_short: "%{attribute} has under %{count} letters" },
                          views: { greater_than: "%{attribute} (%{value}) must exceed %{count}" } } } } } })
  p = broken(title: "abc", views: -4)
  { title: p.errors.messages_for(:title), views: p.errors.messages_for(:views) }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
