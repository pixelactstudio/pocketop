---
title: AI coding agents
description: A text for the memory of Claude Code, Codex and others, so that they ask Pocketop before they guess
---

An AI agent in your terminal, such as Claude Code or Codex, sees only the present. When you ask why the build
was slow an hour ago, or what restarted last night, it has to guess. Pocketop has recorded it. Tell your
agent once that it is there, and it asks.

There is nothing to connect: no server, no key and no plugin. The agent runs the same
[commands](commands.md) as you do.

## Set it up

1. [Install](install.md) Pocketop with its agent, the service that records. The two have the same name, but
   nothing else in common.
2. Put [the text below](#the-text) into the memory of your AI agent, the file that it reads at the start of
   each session.

One line does the second step. It adds the text to the end of the file and leaves the rest as it is, so run
it only once.

**Claude Code**

```sh
mkdir -p ~/.claude && curl -fsSL https://pocketop.damnlabs.com/agents.md >> ~/.claude/CLAUDE.md
```

**Codex**

```sh
mkdir -p ~/.codex && curl -fsSL https://pocketop.damnlabs.com/agents.md >> ~/.codex/AGENTS.md
```

**On Windows,** in PowerShell, here for Claude Code:

```powershell
New-Item -ItemType Directory -Force ~/.claude | Out-Null
irm https://pocketop.damnlabs.com/agents.md | Add-Content ~/.claude/CLAUDE.md
```

| Agent | Its memory for all projects |
|---|---|
| Claude Code | `~/.claude/CLAUDE.md` |
| Codex | `~/.codex/AGENTS.md`. If there is an `AGENTS.override.md` next to it, Codex reads only that one |
| Gemini CLI | `~/.gemini/GEMINI.md` |
| GitHub Copilot CLI | `~/.copilot/copilot-instructions.md` |
| opencode | `~/.config/opencode/AGENTS.md` |
| Others | The file or the setting for instructions that count everywhere |

To have it in one project only, put the text into the `AGENTS.md` or `CLAUDE.md` of that project. That fits a
server where one repository is deployed. For your own computer, the memory for all projects is better,
because the machine is the same in each.

## The text

```markdown
## What happened on this machine
Pocketop records load, processes, services, alerts and restarts, and on Linux crashes and programs
killed for memory. When something on this machine is slow, broke, crashed, restarted or ran out of
memory, ask it first, before you guess:
- `pocketop why`: alerts, warnings of the last hour, and what is unusual now.
- `pocketop why --at 15:37` (or `--at "2026-12-29 15:37"`): what happened around that moment: crashes,
  starts and ends, errors in the log, load. Facts close in time, not causes. Start here when something broke.
- `echo '{"id":1,"request":{"type":"events","range":{"from":0,"to":9999999999999},"kinds":[],"limit":50}}' | pocketop api`
  lists the newest events. Times are Unix milliseconds.
- `pocketop api --help`: history, the processes of a past moment, usage and logs.
- `pocketop status`: whether it runs, and what it cannot measure here.
Only look with it. Do not end processes, restart services or change alerts unless you are asked to.
If `pocketop` is not found, say so, and point to https://pocketop.damnlabs.com/docs/install. Do not
install it without asking.
```

It is short on purpose, because an agent reads its memory with every session. All else is one command away.

## Try it

Open a new session, because the memory is read at its start. Then ask something that only the past can
answer:

- "Why was this computer slow around 15:30?"
- "Did anything crash today?"
- "Which program used the most memory last night?"
- "The database went away an hour ago. What happened?"

```mermaid
sequenceDiagram
  participant Y as You
  participant A as AI agent
  participant P as pocketop
  participant S as The service
  Y->>A: Why did the build die at 15:37?
  Note over A: its memory names Pocketop
  A->>P: pocketop why --at 15:37
  P->>S: what happened around then?
  S->>P: events, starts and ends, load
  P->>A: 15:37:12 rustc was ended, memory ran out
  A->>Y: The answer, with the facts
```

## What it can ask

| Question | Command |
|---|---|
| Is something wrong now? | `pocketop why` |
| What happened back then? | [`pocketop why --at <time>`](commands.md#what-happened-back-then) |
| Does Pocketop run, and what can it not see? | `pocketop status --json` |
| Which alert rules are there, and which are firing? | `pocketop alerts list --json` |
| All values once, as text | `pocketop metrics` |
| Who used what in a day, by program, user, service, container or address | [`usage`](api.md#usage) |
| A value over time | [`history`](api.md#history) |
| What ran at one moment | [`processesAt`](api.md#processesat) |
| Lines of the log | [`logs`](api.md#logs) |

The last four are requests for [`pocketop api`](api.md). An agent that needs more than its `--help` can
read the whole reference as plain text at `https://pocketop.damnlabs.com/docs/api.md`. Every page of these docs
is there with `.md` behind its address, and `https://pocketop.damnlabs.com/llms.txt` lists them.

## What you should know

- **It has your rights.** An agent that runs `pocketop` can do what you can do with it. `pocketop api` can also
  end your processes and change alert rules. The text says to only look, but that is a request and no lock.
  What locks is the way your agent asks before it runs commands. `pocketop why`, `pocketop status` and
  `pocketop alerts list` only read, so these are safe to allow always. Do not allow `pocketop api` always.
- **What it reads goes to the company behind the agent,** like everything else in its session. That can be
  names of programs, users and services, command lines and lines of the log. Pocketop
  [hides what looks like a password](history.md#passwords-in-command-lines) in command lines, but that is a
  guess.
- **A sandbox can be in the way.** Some agents run commands where they cannot reach the socket of the
  service. Then `pocketop` says that it cannot reach the agent, or that you may not use it, although it works in your
  own terminal. Let the agent run `pocketop` outside of its sandbox.
- **In a container or on another machine,** `pocketop` knows only what runs there. For a server, let the agent
  run it over SSH: `ssh me@server pocketop why`.

## Take it out again

Open the file and delete the part from `## What happened on this machine` to its end.
[Uninstalling](install.md#uninstall) Pocketop does not touch these files.

An agent can also [make you an interface](build-a-face.md#or-let-an-ai-make-it) of your own.
