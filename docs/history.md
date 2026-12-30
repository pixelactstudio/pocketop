---
title: History
description: What is recorded, how it is stored, and when it is removed
---

The history is a SQLite database on the machine and nowhere else: `/var/lib/pocketop` on Linux,
`C:\ProgramData\pocketop\state` on Windows, `/usr/local/var/pocketop` on macOS. Only the agent and
administrators can read it.

## What is recorded

- CPU, memory, disks, network, GPU, temperatures, fans, battery with its wear, and the power of the
  processor, every 10 seconds. Of the [health of disks](calculations.md#disk-health), whether one is
  failing and how worn it is
- Every process, every 30 seconds: name, command line, user, service, container, and how much CPU,
  memory, disk and network it used
- The remote addresses that programs exchange data with, and how much
- Events: services, containers and ports that change, programs that
  [crash or run out of memory](how-it-works.md#how-programs-end), alerts, gaps,
  [restarts](#after-a-restart) and what paired devices do

[Configuration](configuration.md#collectors) can turn off each part.

## After a restart

When the agent starts, the events say what happened since it last ran:

| Message of the event | Severity | What happened |
|---|---|---|
| The machine restarted after a clean shutdown | info | A restart, or switched off and on again |
| The machine went down without a clean shutdown | warning | Such as a power cut, a freeze or a reset. Pocketop does not know which |
| The agent ended without being stopped, while the machine kept running | warning | The agent crashed, or something killed it |
| The machine restarted. It is not known whether it shut down cleanly | info | The agent was stopped before the machine was, so it did not see the end |

Each one goes on with how long before the start the last record was made. Records are
[written once a minute](#when-it-is-written), so the machine can have run for a minute longer. Sleep,
hibernation and an update of the agent add none of these. On Windows with fast startup, "Shut down" puts the
agent to sleep with the machine, so only a restart is recorded.

## Three levels of detail

```mermaid
flowchart LR
  raw[Every sample<br/>2 days] -->|average| minute[1 minute<br/>14 days]
  raw -->|average, by app| quarter[15 minutes<br/>1 year]
```

When a quarter hour is over, its samples become 15 averages of a minute and one of the whole. All
three stay until they are too old. A question always gets the finest data that is still there and that
[makes a difference](calculations.md#a-chart).

Minutes still know each process. Quarter hours add processes up by app, which is a name with its user,
service and container. So for a moment last week you see single processes, and for one last spring
you see apps.

The app shows single runs of a program, from start to end. What they used is known as far back as there
are minutes. A run that began before that shows less than it really used. On Linux, the end is mostly exact.
Otherwise it is when the process was last seen, up to one interval before it ended.

## How it stays small

- One row holds everything of one interval. Numbers have variable lengths, and lists only store the
  distance to the entry before.
- The name of an app is stored once, and a command line once per process. Rows refer to them by number.
- Processes that did nothing and have less than 1 MB of memory are only noted as running.
- Command lines longer than 1000 characters lose their middle.
- Of the processes that lived for less than one interval, the ten largest are listed. The others are
  added up by app.
- One interval lists at most 2048 processes, 1024 apps and 409 remote addresses by name, those that
  used the most. Further processes are added up by app, apps as "other", and addresses by program.
  [`names`](configuration.md#history) changes how many.

## When it is written

Records wait in memory and are written once a minute, in one transaction. This lets disks sleep and
spares flash memory. When the agent stops, it writes what is left. After a power cut, the last minutes
can be missing, but the file is intact.

## When it is removed

**By age.** What is older than its level allows is removed a little at a time, with each write. If the
clock is wrong for a moment, only little is lost. Of the events, the newest 100,000 stay at most. What
paired devices did has 100,000 of its own, so that other events cannot push it out, and stays for at
least 30 days.

**By size.** The files never grow beyond `max_size`. When they get close to it, room is made in this
order, the oldest first:

1. Samples older than 6 hours
2. Minutes older than 2 days
3. Quarter hours older than 30 days
4. Then the rest of the samples, the minutes and the quarter hours
5. Only then events, and those about paired devices last. The newest 10,000 of these stay whatever
   the limit, which is about 1 MB

So a busy machine with a small limit still has a long history, only with less detail.

## Passwords in command lines

Command lines can hold passwords. With `commands = "redacted"`, the default, these become `***` before
anything is stored:

- Values of options and variables whose names end like `password`, `token`, `secret` or `apikey`
- Passwords in addresses, such as `https://user:password@host`
- Short options of well-known tools, such as `mysql -p`, `sshpass -p` or `curl -u`
- Tokens with a known beginning, such as those of GitHub, GitLab and Slack

When in doubt, too much is hidden. It is still a guess: a password without any sign of one stays. To be
sure, use `commands = "name"`, which keeps only the name of the program.
