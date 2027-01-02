---
title: Encrypted credentials
description: "config/credentials/<env>.yml.enc: secrets you can commit, read from YAML or code."
sidebar:
  order: 6
---

Rails' `credentials`, for Loco. One encrypted YAML file per environment,
`config/credentials/<env>.yml.enc` (AES-256-GCM, the environment name is bound
into the ciphertext), safe to commit. The key is not: it is read from
`LOCO_MASTER_KEY` (64 hex characters), else from `config/credentials/<env>.key`
(`loco new` git-ignores it; `credentials edit` adds the rule to `.gitignore`
and `.dockerignore` when it creates a key). Under `LOCO_CONFIG_FOLDER` the
folder moves with it.

```sh
cargo loco credentials edit --environment production   # opens $VISUAL / $EDITOR
cargo loco credentials edit --from-file secrets.yml    # no terminal needed (`-` = stdin)
cargo loco credentials show --environment production
cargo loco credentials fetch smtp.password             # one value, for a script
```

`edit` creates the file and key the first time, validates the YAML, and
writes nothing when it is unchanged. Without a terminal it exits 3 rather than
open an editor.

While the editor is open, the decrypted file is in a folder only you can read,
`loco-credentials-<16 hex digits>` in the system's temporary folder. It is
removed when the command ends, also by Ctrl-C, a closed terminal or `kill`.
Nothing can clean up after `kill -9`, so on Unix the next `credentials` command
removes what a killed `edit` left. It removes only folders the command made
itself and that no running `edit` uses.

The encrypted file gets the permissions of any new file, so the account that
runs the app can read it. The key file is readable by its owner only.

A file that was changed in any way does not open, except for whitespace around
it. That includes hex digits written in upper case.

## Reading a credential

In `config/<env>.yaml`, next to `get_env`:

```yaml
mailer:
  smtp:
    auth:
      user: bob
      password: "<%= credential(name="smtp.password") %>"
```

Quote it: the value is substituted as text. There is no `default`: a missing
credential, or a missing key, fails the config load.

In code, by dotted name: `ctx.credential("smtp.password")` or
`ctx.config.credential(..)`, an `Option<String>` (scalars are stringified).

The keys under `active_record_encryption` encrypt database columns. Any other
name there stops the app, and so does a `deterministic_key` or a
`key_derivation_salt` under another block, or a `primary_key` under one named
nearly like it (`record_encryption`), when no block has this name. Production
does not start with a `primary_key` or `deterministic_key` that is short (under
32 characters) or a common placeholder, nor with such a `LOCO_MASTER_KEY`. The
salt is not a secret, so its text is not checked. To replace a
key, see [Rotate encryption keys](/docs/how-to/rotate-encryption-keys).

## Seeing the config without the secrets

```sh
cargo loco config show --environment production --json
```

prints the merged config with every secret as `"[secret]"`: values under
`settings:` or `initializers:` that came from an environment variable, any other text
from a variable but for plain settings such as `host`, `level` or `bucket` (a command
under `scheduler:` with a variable in it is masked whole), values that came
from credentials (anywhere, including inside a longer string), values under
keys named like a secret (`password`, `token`, `api_key`, `access_key`,
`authorization`, `bearer`, `passcode`, `pepper`, `otp`, `webhook_url`, `webhook.url`, anything under `headers`, ...), words that look generated
(`sk_live_4eC39HqLyjWDarjt`) under any key, also inside a sentence, a command or the path of a URL, all after the host in the
webhook URL of Slack, Discord, Teams, Telegram or Zapier, any URL under a key named `..webhook..`, and the
password of a URI (`postgres://user:[secret]@host/db`, whatever characters it
holds; of one that is malformed, all before the last `@`), of a connection string (`host=db password=[secret]`,
`Server=db;Pwd=[secret]`) and in SQL (`ALTER ROLE app PASSWORD [secret]`, `ATTACH 'a.db' AS a KEY [secret]`). In a URL, parameters named like a secret
are masked too (`?token=[secret]`, `?sig=[secret]`, `signature`), and in a command the options named like one
(`--password [secret]`, `--api-token=[secret]`). `doctor --config` and
`{:?}` of a `Config` mask the same way. What prints
as is: a value written in the YAML file under a key that is not named like a
secret, that does not look generated and has none of the forms above (`run: "backup -p hunter2"`, or `door: sunflower-river` under `settings:`), and a framework setting from an environment variable whose name and key
are not secret, such as the port. Keep secrets in credentials or the
environment, never in the file.

Errors about the config do not quote a value that came from a variable or a
credential; they name the setting.
