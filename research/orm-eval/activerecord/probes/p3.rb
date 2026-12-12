require_relative "_setup"
probe("p3 where(users: {email:}) without join") { Post.where(users: { email: "bob@x.test" }).to_a }
probe("p3 same with joins(:user)") { Post.joins(:user).where(users: { email: "bob@x.test" }).pluck(:title) }
