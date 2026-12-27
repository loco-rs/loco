require "test_helper"

class UserTest < ActiveSupport::TestCase
  test "user_rejects_bad_or_duplicate_email" do
    assert_not User.new(name: "Ann", email: "not-an-email").valid?
    assert_not User.new(name: "Ann", email: "a b@example.com").valid?
    assert_not User.new(name: "Ann", email: "").valid?
    assert_not User.new(name: "", email: "ann@example.com").valid?

    User.create!(name: "Ann", email: "ann@example.com")
    duplicate = User.new(name: "Other", email: "ann@example.com")
    assert_not duplicate.valid?
    assert duplicate.errors.of_kind?(:email, :taken)
  end
end
