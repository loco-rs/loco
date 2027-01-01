# Golden blog

A small blog that shows how a Loco app is written: users have posts, posts have comments. Each file is the shape
`cargo loco generate` writes, with the app's own logic in the model.

```sh
cargo loco db prepare
cargo loco db fixtures load   # the test data: ann@example.com and bob@example.com, password `password`
cargo loco start
```

```sh
curl localhost:5150/api/posts
curl -c jar -H 'Content-Type: application/json' localhost:5150/api/session \
  -d '{"email":"ann@example.com","password":"password"}'
curl -b jar -H 'Content-Type: application/json' localhost:5150/api/posts -d '{"title":"New","body":"Text"}'
```

`cargo test` runs the tests.

- `controllers/api/posts.rs` is the JSON API and `controllers/posts.rs` a page for readers. An app with one of them
  has only `controllers/posts.rs`, which is what `generate scaffold` writes.
- The page is an Inertia one, to show that it uses the same model method and the same view as the API. Its component,
  `frontend/src/pages/Posts/Show.tsx`, is not here, so a browser shows an empty page.
- Sign-in is the shortest that works. `generate authentication` writes more: sessions in the database that can be
  ended, a limit on attempts and a password reset.
