# readsx, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
ar_connect(path)

class Author < ActiveRecord::Base
  has_many :books
end

class Book < ActiveRecord::Base
  belongs_to :author
end

STEPS = {}

STEPS["R01"] = lambda do
  Book.select("title, pages * 2 AS double_pages, upper(title) AS shout").order(:id).limit(4)
      .map { |b| [b.title, b.double_pages, b.shout] }
end

STEPS["R02"] = lambda do
  Book.joins(:author).where(authors: { country: "us" }).order(:id).pluck("authors.name", "books.title")
end

STEPS["R03"] = lambda do
  { one: Book.where(genre: "sci").order(:id).pick(:title),
    two: Book.order(pages: :desc).pick(:title, :pages),
    none: Book.where(genre: "cooking").pick(:title) }
end

STEPS["R04"] = lambda do
  { joined: Author.joins(:books).order(:id).ids, distinct: Author.joins(:books).distinct.order(:id).ids }
end

STEPS["R05"] = lambda do
  { genres: Book.distinct.order(:genre).pluck(:genre),
    author_genres: Book.distinct.order(:author_id, :genre).pluck(:author_id, :genre) }
end

STEPS["R06"] = lambda do
  sync = Book.order(:id).pluck(:title)
  async = Book.order(:id).async_pluck(:title).value
  { equal: async == sync, count: async.size }
end

STEPS["R07"] = lambda do
  { count: Book.count, count_distinct_genre: Book.select(:genre).distinct.count, count_star: Book.select("count(*)").first.attributes.values.compact.first.to_i }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
