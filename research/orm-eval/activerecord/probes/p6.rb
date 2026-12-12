require_relative "_setup"
probe("p6 title = nil; save") { p = Post.find(1); p.title = nil; p.save }
probe("p6 update_column(:title, nil)") { Post.find(1).update_column(:title, nil) }
