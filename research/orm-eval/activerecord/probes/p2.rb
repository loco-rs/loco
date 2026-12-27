require_relative "_setup"
rel = nil
probe("p2 build relation where(subject:)") { rel = Post.where(subject: "x"); "relation built, no query yet" }
probe("p2 load") { rel.to_a }
