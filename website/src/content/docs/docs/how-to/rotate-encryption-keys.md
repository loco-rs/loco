---
title: Rotate Encryption Keys
description: "Replace the key of #[encrypts] columns: add a new key, encrypt the old rows again, remove the old key."
sidebar:
  order: 46
---

Goal: replace the key that encrypts your [`#[encrypts]` columns](/docs/how-to/add-model#8-encrypt-a-column), for example after it leaked, while the app keeps running.

As in Rails, `primary_key` can be a list. **The last key encrypts, and every key in the list decrypts.** So a rotation adds the new key at the end, writes the old rows again, and then removes the old key.

The example is a `Patient` with an encrypted `ssn`:

```rust
// src/models/patient.rs
use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
pub struct Patient {
    pub id: Id<Patient>,
    #[encrypts]
    pub ssn: Option<String>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}
```

Its credentials hold one key:

```yaml
active_record_encryption:
  primary_key: "<old key>"
  deterministic_key: "<deterministic key>"
  key_derivation_salt: "<salt>"
```

Keep the quotes. Without them a key made only of digits is read as a number.

## 1. Add the new key

Make a key:

```sh
openssl rand -hex 32
```

Open the credentials with `LOCO_ACTOR=ana cargo loco credentials edit --environment production --write` and put the new key last ([why `--write` and `LOCO_ACTOR`](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production)):

```yaml
active_record_encryption:
  primary_key: ["<old key>", "<new key>"]
  deterministic_key: "<deterministic key>"
  key_derivation_salt: "<salt>"
```

Leave the other two as they are: every key is derived with the same salt. Deploy. The app reads its keys when it starts, so restart the workers and the scheduler too. From now on new values use the new key, and old rows still open.

**If old and new servers run side by side during a deploy**, a server that has only the old key cannot read what a new one writes. Deploy twice: first with the new key in front, `["<new key>", "<old key>"]`, which adds it for reading only, then with the order above.

## 2. Encrypt the old rows again

Old rows keep the old key until something writes them. Generate a [task](/docs/how-to/write-task) that writes them all:

```sh
cargo loco generate task reencrypt_patients
```

```rust
use loco_rs::prelude::*;

use crate::models::patient::Patient;

pub struct ReencryptPatients;
impl Task for ReencryptPatients {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "reencrypt_patients".to_string(),
            detail: "Encrypt every patient again with the current key".to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, _vars: &task::Vars) -> Result<()> {
        let ids = Patient::unscoped().with_deleted().ids().await?;
        for id in &ids {
            ctx.db
                .transaction(async |_tx| {
                    // Read under a lock, so a change the app makes meanwhile is not lost.
                    let patient = Patient::unscoped()
                        .with_deleted()
                        .filter(Patient::id.eq(*id))
                        .lock()
                        .first()
                        .await?;
                    if let Some(patient) = patient {
                        patient.encrypt().await?;
                    }
                    Ok::<_, Error>(())
                })
                .await?;
        }
        println!("encrypted {} patients again", ids.len());
        Ok(())
    }
}
```

- `encrypt()` is Rails' `encrypt`: it writes the encrypted columns of one row and nothing else. No callbacks run and `updated_at` stays.
- `unscoped()` skips a default scope. `with_deleted()` adds the rows of a `#[soft_delete]` model that are marked as deleted; leave it out for a model without one, where it does not compile.
- `encrypt()` covers `#[encrypts]` columns, which are text. Write `EncryptedBytes` and `EncryptedJson` columns again yourself.

Run it on the server, once for every model with encrypted columns. If it stops halfway, run it again: writing a row twice does no harm.

```sh
LOCO_ACTOR=ana cargo loco task reencrypt_patients --write
```

## 3. Check that nothing needs the old key

Somewhere that is not serving users, such as a staging copy of the database, set `primary_key` to the new key alone and run the task again. It reads every row, so a row that still needs the old key stops it with `could not decrypt`. If that happens, put the old key back and repeat step 2.

## 4. Remove the old key

```yaml
active_record_encryption:
  primary_key: "<new key>"
  deterministic_key: "<deterministic key>"
  key_derivation_salt: "<salt>"
```

Deploy. A value that was missed is now an error when it is read, not silently wrong, and it opens again if you put the old key back.

Backups made before step 2 still hold values the old key opens. If the key leaked, delete those backups or guard them as you would the plain values. A backup you want to restore needs the old key back in the list.

## Deterministic keys cannot be rotated

A `deterministic` column is looked up by its ciphertext, so all its rows must use one key. As in Rails, a list of more than one `deterministic_key` stops the app at boot with `Deterministic encryption keys can't be rotated`. Rotating `primary_key` leaves these columns readable and searchable, and under the same key as before.

## Coming from `LOCO_MASTER_KEY`

Without `active_record_encryption` in the credentials, the keys are made from `LOCO_MASTER_KEY`. Write them out before you change anything, with the variable's value in place of `<master key>`:

```yaml
active_record_encryption:
  primary_key: "primary_key:<master key>"
  deterministic_key: "deterministic_key:<master key>"
  key_derivation_salt: loco.active_record_encryption
```

These are the same keys, so stored values still open, and `primary_key` can now be rotated with the steps above. This does not change `LOCO_MASTER_KEY` itself, which still opens the credentials file.

## Result

Every row is encrypted with the new key, and the old key opens nothing in the database except `deterministic` columns if it was also their key.

## Related

- [Encrypt a column](/docs/how-to/add-model#8-encrypt-a-column)
- [Encrypted credentials](/docs/reference/credentials)
- [Write a task](/docs/how-to/write-task)
