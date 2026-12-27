ENV["RAILS_ENV"] ||= "test"
require_relative "../config/environment"
require "rails/test_help"

module ActiveSupport
  class TestCase
    parallelize(workers: :number_of_processors)

    def create_user(name: "Ann", email: "#{name.downcase}-#{SecureRandom.hex(3)}@example.com")
      User.create!(name:, email:)
    end

    def create_post(author: create_user, title: "Post #{SecureRandom.hex(3)}", **attrs)
      Post.create!(author:, title:, content: "Some content", **attrs)
    end
  end
end
