require_relative "_setup"
probe("p5 post.user not preloaded (default)") { Post.find(1).user.email }
probe("p5 with strict_loading") { Post.strict_loading.find(1).user.email }
