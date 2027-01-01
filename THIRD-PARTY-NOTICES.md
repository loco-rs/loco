# Third-party notices

Loco is licensed under Apache-2.0 (see `LICENSE`). The material below comes from
other projects and keeps its own copyright notice. The published crates that
contain such material carry the same notices in their packages.

## Ruby on Rails

These paths contain code, tests, fixtures, schemas, recorded results or test
tables that are derived from Ruby on Rails (<https://github.com/rails/rails>):

| Path | What | Published |
|---|---|---|
| `loco-orm-conformance/` | Active Record and Arel tests ported to Rust, their schemas, fixtures and manifest, and the results recorded from Rails (`oracle/`) | no |
| `loco-orm/tests/` | tests ported from Active Record | no |
| `loco-orm-corpus/` | applications whose recorded results come from Rails | no |
| `loco-inflector/src/inflector_cases.rs` | Active Support's inflector test table | no |
| `loco-inflector/src/lib.rs` | Active Support's inflection rules | `loco-inflector` |
| `loco-orm/src/`, `loco-orm-macros/src/` | parts ported from Active Record, Arel and Active Support | `loco-orm`, `loco-orm-macros` |
| `src/controller/views/helpers.rs` | wording and boundaries of Action View's date and number helpers | `loco-core` |
| `src/controller/views/helpers/tests.rs` | test cases of those helpers | no |
| `src/instrumentation/record.rs` | wording of the request log lines of `format: rails` | `loco-core` |
| `src/logger/filter.rs`, `src/auth/session.rs` | the default list of filtered parameters | `loco-core` |
| `skills/loco/recipes/config.md`, `skills/loco/recipes/endpoint.md`, `website/src/content/docs/`, `CHANGELOG.md` | the same list, in the documentation | no |
| `loco-new/base_template/.claude/skills/loco/recipes/config.md`, `loco-new/base_template/.claude/skills/loco/recipes/endpoint.md` | the same list, in the documentation of a new app | `loco` |
| `skills/loco/errors.md`, `skills/loco/recipes/background-job.md` | Active Record's error messages that `loco-orm` gives, quoted: "You are attempting to modify a database that was last run in", "Environment data not found in the schema", "could not obtain a connection from the pool" | no |
| the same two files in `loco-new/base_template/.claude/skills/loco/` | the same messages, in the documentation of a new app | `loco` |
| `loco-orm/docs/`, `loco-orm/SPEC.md` | Active Record's error messages and option names, quoted where the guide, the test notes and the specification explain them | no |
| `src/controller/rate_limit.rs` | the message "Try again later." of a request over the limit (the authentication generator) | `loco-core` |
| `src/console/repl.rs` | the greeting of the sandbox console | `loco-core` |
| `src/db/mod.rs` | the message for a database that does not exist | `loco-core` |
| `facade/testing/response.rs` | the failure messages of `assert_response` (Action Dispatch) | `loco-rs` |
| `src/controller/middleware/request_id.rs` | how a request id is cleaned (Action Dispatch) | `loco-core` |
| `src/attachments/mod.rs`, `src/attachments/routes.rs` | how a filename is cleaned, and the types served as binary (Active Storage) | `loco-core` |
| `loco-gen/src/templates/authentication/` | wording and structure of the authentication generator | `loco-gen` |
| `loco-gen/src/templates/attachments/migration.t` | tables and columns of Active Storage | `loco-gen` |
| `loco-gen/tests/templates/snapshots/*@authentication.snap` | output of those templates | no |
| `tests/orm_seam/schema_dump/schema.rs` | the comment at the top of a schema dump | no |
| `loco-new/base_template/frontend/src/auth/` | wording of the sign-in and password reset pages | `loco` |
| `examples/reference_spa/frontend/src/auth/`, `examples/reference_spa/src/controllers/sessions.rs`, `examples/reference_spa/assets/views/passwords_mailer/`, `examples/golden_blog/src/controllers/api/sessions.rs` | the same text in the example apps | no |
| `src/validation.rs`, `src/controller/extractor/valid.rs` | the messages of Active Model's validations | `loco-core` |
| `loco-new/base_template/config/deploy.yml.t` | the layout and example values of the Kamal configuration that `rails new` writes | `loco` |
| `loco-new/base_template/assets/views/errors/` | wording of the error pages | `loco` |
| `tests/golden/*/src/controllers/{sessions,passwords}.rs`, `tests/golden/*/assets/views/` | the same text in generated apps | no |

An app that `loco new` writes, or that `cargo loco generate authentication` adds
this text to, has the notice in `licenses/ruby-on-rails.txt`.

The lists of Rails tests that only Loco's own development uses are named in
`loco-orm-conformance/THIRD-PARTY-NOTICES.md`.

Rails is under the MIT licence:

```text
Copyright (c) David Heinemeier Hansson
Copyright (c) David Heinemeier Hansson, 37signals LLC

Arel originally copyright (c) 2007-2016 Nick Kallen, Bryan Helmkamp, Emilio Tagua, Aaron Patterson

Permission is hereby granted, free of charge, to any person obtaining
a copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to
the following conditions:

The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION
WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## SeaQuery

The parenthesisation rules in `loco-orm/src/render` are ported from SeaQuery
(<https://github.com/SeaQL/sea-query>), available under MIT or Apache-2.0 and
used here under the MIT licence:

```text
Copyright (c) 2020 Tsang Hao Fung

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## Ruby

The rounding of a float to a number of digits (`ruby_round` in `loco-orm/src/types.rs` and
`ruby_float_round` in `loco-orm/src/validate.rs`) follows `numeric.c` of Ruby
(<https://github.com/ruby/ruby>), which is available under Ruby's licence or
the 2-clause BSD licence and is used here under the latter:

```text
Copyright (C) 1993-2013 Yukihiro Matsumoto. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR AND CONTRIBUTORS ``AS IS'' AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED.  IN NO EVENT SHALL THE AUTHOR OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
SUCH DAMAGE.
```

## secure_headers

The presets in `src/controller/middleware/secure_headers.json` are derived from
the secure_headers Ruby library (<https://github.com/github/secure_headers>),
under the MIT licence:

```text
Copyright 2013, 2014, 2015, 2016, 2017, 2018, 2019, 2020 Twitter, Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## Ruby on Rails Guides

`loco-orm/docs/guide-coverage.toml` lists the section headings of the Ruby on
Rails Guides 8.1 (<https://guides.rubyonrails.org>), by the Rails Guides
authors, to record where the loco-orm guide covers each of them. The Guides are
under the Creative Commons Attribution-ShareAlike 4.0 International licence
(<https://creativecommons.org/licenses/by-sa/4.0/>), and so is that file. The
headings are unchanged; the `anchor` and `na` entries were added. No published
crate contains it.

## Caveat

`website/public/fonts/caveat-latin.woff2` is the Latin subset of the Caveat font,
copyright 2014 The Caveat Project Authors
(<https://github.com/googlefonts/caveat>), under the SIL Open Font License 1.1:
`website/public/fonts/caveat-OFL.txt`. Only the website uses it.

## rrgen

`loco-gen/src/rrgen.rs` is a changed copy of the crate rrgen 0.6.0 by Dotan Nahum
(<https://github.com/jondot/rrgen>), under the Apache License 2.0, the licence
of Loco: see `LICENSE`.
