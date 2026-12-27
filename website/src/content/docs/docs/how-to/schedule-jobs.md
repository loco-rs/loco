---
title: Schedule recurring jobs
description: Configure the scheduler to run a task or shell command on a cron or English-language schedule.
sidebar:
  order: 22
---

Goal: run a [task](/docs/how-to/write-task) or a shell command on a recurring schedule, without hand-rolling `crontab`.

## 1. Create a scheduler config

Generate a dedicated file:

```sh
cargo loco generate scheduler
```

This creates `config/scheduler.yaml`. Alternatively, add a `scheduler:` block directly to your environment YAML (`config/development.yaml`, etc.). The dedicated file has the same keys without `scheduler:` around them: `output` and `jobs` are at the top.

## 2. Define jobs

```yaml
scheduler:
  output: stdout # default output for all jobs: stdout | silent
  jobs:
    write_content:
      shell: true # run `run` as a shell command (default: false = run a task)
      run: "echo loco >> ./scheduler.txt"
      schedule: run every 1 second # English syntax
      output: silent # overrides the default above
      tags: ["base", "infra"]

    run_task:
      run: "user_report" # a registered task name
      schedule: "at 10:00 am"
      run_on_start: true # also run once when the scheduler starts

    vacuum:
      run: "psql -c 'VACUUM ANALYZE'"
      shell: true
      schedule: "0 0 2 * * *" # cron syntax: at 2:00:00
      tags: ["base", "db"]
```

Each job entry has:

| Key | Required? | Notes |
|---|---|---|
| `run` | yes | A shell command (if `shell: true`) or a registered task name plus optional `KEY:VALUE` args (if `shell: false`, the default) |
| `schedule` | yes | English phrase or cron expression — see below |
| `shell` | no, default `false` | `false` runs `run` as a task; `true` runs it as a shell command |
| `run_on_start` | no, default `false` | Also fire once immediately when the scheduler starts |
| `tags` | no | Group jobs so you can run them together with `--tag` |
| `output` | no | Overrides `scheduler.output` for this job only |

### Schedule syntax

`schedule` accepts either form — Loco auto-detects cron syntax by checking whether the string starts with a digit or `*`; anything else is parsed as English via `english_to_cron`. Both are in UTC:

- English: `every 15 seconds`, `run every minute`, `fire every day at 4:00 pm`, `at 10:00 am`, `run at midnight on the 1st and 15th of the month`, `On Sunday at 12:00`, `every Thursday at 7 pm`, `midnight on Tuesdays`. A phrase that starts with a digit, such as `7pm every Thursday`, is read as cron and refused.
- Cron (**UTC**, starts with seconds, 6 fields and an optional year; a 5-field crontab line is refused):

  ```
  sec   min   hour   day of month   month   day of week   [year]
  *     *     *      *              *       *             *
  ```

## 3. Verify the config

```sh
# dedicated file
cargo loco scheduler --config config/scheduler.yaml --list

# scheduler: block embedded in the environment file
LOCO_ENV=production cargo loco scheduler --list
```

`--list` checks that the file can be read, that every task exists and that every schedule can be parsed. It fails and names the job otherwise, as starting the scheduler does. `cargo loco doctor` checks the same for the `scheduler:` block and `SCHEDULER_CONFIG`.

With `--json`, the list is `{"ok": true, "jobs": [..]}`: each job with its `name`, `run`, `shell`, `schedule`, `run_on_start`, `tags` and `output`.

## 4. Run it

:::caution[Run exactly one scheduler]
Schedulers don't know about each other: two of them run every job twice. Of `cargo loco scheduler`, `cargo loco start --scheduler` and `cargo loco start --all`, have one process per deployment, on one machine, however many web and worker processes you run. During a deploy, stop the old scheduler before you start the new one.
:::

As a standalone process:

```sh
cargo loco scheduler                                    # uses scheduler: in config/<env>.yaml
cargo loco scheduler --config config/scheduler.yaml      # uses a dedicated file
```

In production, `--config` needs `--write` and `LOCO_ACTOR`, like every command that [can change data](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production): the file can hold any command. The `scheduler:` block and `SCHEDULER_CONFIG` (below) are part of the deployment and need neither. Both ways, every run is recorded in the audit file before it starts, shell jobs with the command as `code`; a run that cannot be recorded does not start.

Or bundled with the server and worker in one process:

```sh
cargo loco start --all
```

If your jobs live in a dedicated `scheduler.yaml` rather than embedded in the environment file, `start --all` needs to be told where to find it — set `SCHEDULER_CONFIG`, which `cargo loco scheduler` reads too:

```sh
SCHEDULER_CONFIG=config/scheduler.yaml cargo loco start --all
```

Each firing spawns a **subprocess**: the app's own binary for a task, or a shell (`/bin/sh -c` on Unix, `cmd.exe /C` on Windows) with `shell: true`. `LOCO_ENV` is propagated to it, so a task job resolves the same config/environment as the parent process. A run that is slower than its schedule does not hold up the next one: both then run at the same time.

### Missed runs

A run that falls due while no scheduler is running, such as during a deploy, is **not made up** later. At its start the scheduler logs the next run of every job, in UTC:

```text
INFO job scheduled; runs due while no scheduler was running are not made up job_name="nightly" next_run=2026-03-02 03:00:00 UTC
```

When the scheduler itself is late, because the machine slept or its clock moved forward, it does the run that was due once and logs the ones it passed over:

```text
WARN the scheduler was late; missed runs are not made up job_name="sync" missed_runs=3 first=2026-03-01 10:10:00 UTC last=2026-03-01 10:30:00 UTC
```

So write a task to handle everything that is due, not only the last interval: "invoices not sent yet" rather than "invoices of the last hour". For work that must run once at a given time, queue a [background job](/docs/how-to/add-worker) that is due then instead: the queue keeps it until a worker takes it.

### Shutdown

On Ctrl+C or `SIGTERM` the scheduler starts nothing new and waits for running jobs, up to [`shutdown_timeout`](/docs/reference/configuration#shutdown_timeout) (25 seconds by default). A job that is still running then gets a `SIGTERM`, and two seconds later a `SIGKILL`; both are logged with the job's name. A second Ctrl+C stops the jobs at once. The stopped run is not started again, so give a long job a `shutdown_timeout` that fits it, or have it queue background jobs.

With `shell: true` the signal goes to the shell. In a script of more than one command, start the long one with `exec`, or it goes on without the shell.

## 5. Run a subset by name or tag

```sh
LOCO_ENV=production cargo loco scheduler --name 'run_task'
LOCO_ENV=production cargo loco scheduler --tag 'base'
```

Both start a scheduler with only those jobs, on their schedules. A job without tags is in no `--tag` subset. To run a task once now, use `cargo loco task <name>`.

## Reference

- Writing the task a scheduler job invokes: [Write a task](/docs/how-to/write-task)
- `scheduler`/`SCHEDULER_CONFIG` config keys: [Configuration reference](/docs/reference/configuration)
- `cargo loco scheduler` flags: [CLI reference](/docs/reference/cli)
