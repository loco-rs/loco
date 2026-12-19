# Readonlyx corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Author < ActiveRecord::Base
  has_many :books
  has_many :frozen_books, -> { readonly }, class_name: "Book", foreign_key: :author_id
end

class Book < ActiveRecord::Base
  belongs_to :author
end

def label(e)
  case e
  when ActiveRecord::ReadOnlyError then "read_only"
  when ActiveRecord::StrictLoadingViolationError then "strict_loading"
  when ActiveRecord::ReadOnlyRecord then "read_only_record"
  else "#{e.class}:#{e.message}"
  end
end

def attempt
  yield
  nil
rescue ActiveRecord::ActiveRecordError => e
  { label: label(e), message: e.message.sub(/#<(\w+):0x[0-9a-f]+>/, '\1').sub(/ RETURNING .*\z/, "") }
end

STEPS = {}

STEPS["R01"] = lambda do
  { plain: Book.find(1).readonly?, readonly: Book.readonly.first.readonly?,
    joins: Book.joins(:author).order(:id).first.readonly?,
    readonly_false: Book.readonly.readonly(false).first.readonly?,
    readonly_relation: Author.find(1).frozen_books.first.readonly?,
    strict_loading: Book.strict_loading.first.readonly?,
    strict_and_readonly: Book.strict_loading.readonly.first.readonly? }
end

STEPS["R02"] = lambda do
  a = Book.joins(:author).order(:id).first
  a.update!(qty: 9)
  b = Book.readonly.readonly(false).order(:id).first
  b.update!(title: "renamed")
  { joined_qty: a.qty, writable_title: b.title }
end

STEPS["R03"] = lambda do
  both = Book.strict_loading.readonly.first
  { readonly: both.readonly?, error: attempt { both.author } }
end

STEPS["R04"] = lambda do
  book = Book.find(1)
  ActiveRecord::Base.while_preventing_writes do
    { update: attempt { book.update!(qty: 1) }, destroy: attempt { book.destroy },
      create: attempt { Book.create!(author_id: 1, title: "x") },
      update_all: attempt { Book.update_all(qty: 2) },
      delete_all: attempt { Book.delete_all } }
  end
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
