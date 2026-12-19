require_relative "_setup"
probe("p4 Post.new(user: alice).valid?") { Post.new(user: User.first).valid? }
probe("p4 create!(user: alice) without title") { Post.create!(user: User.first) }
probe("p4 create (non-bang) without title") { Post.create(user: User.first) }
