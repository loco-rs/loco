---
title: Hash and Verify Passwords
description: "Store passwords with #[has_secure_password], hash other secrets with loco_rs::hash, and generate random tokens."
sidebar:
  order: 43
---

Goal: store passwords safely, check them at sign-in, and generate random strings for things like API keys.

## Passwords on a model: `#[has_secure_password]`

`cargo loco generate authentication` (already run in a new app with a database) writes a `User` with it, as Rails' `has_secure_password`:

```rust
#[model(crate = loco_rs::orm, timestamps)]
#[has_secure_password(algorithm = argon2id)]
pub struct User {
    pub id: Id<User>,
    #[validate(email, uniqueness)]
    pub email: String,
}
```

It adds the `password_digest` column (your migration declares it with `t.string("password_digest")`) and three fields that are never stored: `password`, `password_confirmation` and `password_challenge`. A password is required, at most 1024 bytes (72 with bcrypt), and must match the confirmation when one is given.

```rust
let user = User::new()
    .set(User::email, "ann@example.com")
    .set(User::password, "correct horse battery")
    .create()
    .await?;

assert!(user.authenticate("correct horse battery"));

// the record the condition finds, if the password is its password
let found = User::authenticate_by(User::email.eq("ann@example.com"), "correct horse battery").await?;

// a signed token for a reset link: 15 minutes, and a new password ends it
let token = user.password_reset_token()?;
let same = User::find_by_password_reset_token(&token).await?;
```

A new password does not sign anyone out: as in Rails, `.change().set(User::password, ..)` leaves the user's sessions alive. In the generated app, `user.reset_password(..)` ends them all. In a "change password" page of your own, call `user.sign_out_everywhere()` after the update.

### Which hash

| | `algorithm = argon2id` | `algorithm = bcrypt`, the default |
|---|---|---|
| used by | generated apps | `#[has_secure_password]` alone, as in Rails |
| cost | 19 MiB, 2 passes, 1 lane (the OWASP minimum) | `cost = 12` |
| longest password | 1024 bytes | 72 bytes |

Both kinds of digest are accepted whatever the setting, so users moved from Rails (bcrypt) or from Loco 1.x (Argon2id) keep their passwords. A stored digest that asks for much more work never matches: bcrypt above cost 16, or Argon2id above 64 MiB of memory, 256 MiB of memory times passes, or 16 lanes. With `algorithm = argon2id`, a sign-in through `authenticate_by` replaces a bcrypt digest, or an Argon2id one made with less work, by one with the settings above. With bcrypt nothing is replaced. The replacement also ends that user's open reset links.

When `authenticate_by` refuses a sign-in, it does the same hashing whether or not the record exists, and whatever the password's length, so the time of the hashing does not tell who has an account. If a stored digest costs more than the column's setting, refusals cost as much as that digest from the first time the app checks it. An empty password is refused at once, without a query.

It hashes on the blocking pool, on half of the CPU cores (at least one, at most 8). Others wait their turn, up to 16 for each digest that runs, and at least 64. Beyond that `authenticate_by` returns an error, which a handler answers with `503`.

Passwords are compared byte for byte, as in Rails: `é` typed as one character and as `e` plus an accent are different passwords. To accept both, normalise the text to one form (NFKC) wherever a password is set and wherever it is checked.

The options are `#[has_secure_password(recovery_password, algorithm = bcrypt, cost = 12, reset_token = false, validations = false)]`: another attribute name, the hash, the bcrypt cost, no reset token, no rules. `reset_token(expires_in = seconds)` changes how long a token lasts.

## Other secrets: `loco_rs::hash`

For anything that is not a model's password.

`loco_rs::hash` wraps Argon2id (`argon2` crate) for password hashing and a random alphanumeric generator for tokens. `hash_password` and `verify_password` need the `auth` feature, which is on by default; `random_string` is always available.

## Hash a value

```rust
use loco_rs::hash;

let hashed = hash::hash_password("the-users-plaintext-password")?;
// store `hashed`, never the plaintext
```

`hash_password` uses Argon2id with a fresh random salt (`OsRng`) per call, so hashing the same password twice produces two different strings — that's expected; `verify_password` (below) handles the comparison. It returns Loco's `Result<String>`; a hashing failure surfaces as `Error::Message` via `Error::msg`.

## Verify it against the hash

```rust
use loco_rs::hash;

let hashed = hash::hash_password("the-users-plaintext-password")?; // the value you stored

if hash::verify_password("what-somebody-typed", &hashed) {
    // they match
} else {
    // refuse
}
```

`verify_password` returns a plain `bool`, not a `Result` — it returns `false` for both "wrong password" and "malformed/foreign hash string", so a bad row in the database fails closed rather than raising an error you'd have to remember to handle. It's `#[must_use]`, so the compiler will warn if you ignore the result.

## Generate random tokens

```rust
use loco_rs::hash;

let reset_token = hash::random_string(32);
let api_key = hash::random_string(40);
```

`random_string(length)` returns an alphanumeric string of exactly `length` characters, suitable for password-reset tokens or per-user API keys — see [Protect a route with an API key](/docs/how-to/api-key-auth) for wiring a generated key into `find_by_api_key`.

## Verify it works

A quick round-trip in a test or a scratch binary:

```rust
use loco_rs::hash;

let pass = "correct horse battery staple";
let hashed = hash::hash_password(pass)?;

assert!(hash::verify_password(pass, &hashed));
assert!(!hash::verify_password("wrong password", &hashed));
```

## Related

- [Protect a route with an API key](/docs/how-to/api-key-auth) — use `random_string` to mint the key, `find_by_api_key` to look it up.
- [Add a model](/docs/how-to/add-model#8-encrypt-a-column) — `#[encrypts]` for values you have to read back.
- [Protect a route](/docs/how-to/jwt-auth) — sign-in, sessions and tokens.
- [Error model reference](/docs/reference/errors) — how `Error::msg`/`Error::Message` fit into the crate's error type.
