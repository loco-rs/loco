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
```

`edit` creates the file and key the first time, validates the YAML, and
writes nothing when it is unchanged. Without a terminal it exits 3 rather than
open an editor.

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

## Seeing the config without the secrets

```sh
cargo loco config show --environment production --json
```

prints the merged config with every secret as `"[secret]"`: values under
`settings:` or `initializers:` that came from an environment variable, values that came
from credentials (anywhere, including inside a longer string), values under
keys named like a secret (`password`, `token`, `api_key`, `access_key`,
`authorization`, `webhook_url`, anything under `headers`, ...), and the
password of a URI (`postgres://user:[secret]@host/db`). `doctor --config` and
`{:?}` of a `Config` mask the same way. What prints
as is: a value written in the YAML file under a key that is not named like a
secret, and a framework setting from an environment variable whose name and key
are not secret, such as the port. Keep secrets in credentials or the
environment, never in the file.

Errors about the config do not quote a value that came from a variable or a
credential; they name the setting.
