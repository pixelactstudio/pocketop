---
title: Build a frontend
description: Your own interface for Pocketop, step by step, in any language or with the help of an AI
---

A frontend is a program that `pocketop` opens in the place of the built-in interface. It decides how
everything looks and which keys do what. Reading the machine, keeping the history and following the
alert rules stays the work of Pocketop, so a useful frontend can be one short file.

This page takes you from nothing to a frontend that you can share. [Data and requests](api.md) is the
reference next to it.

## How it fits together

```mermaid
flowchart LR
  you[Your terminal] <-->|keys and text| frontend[Your frontend]
  frontend -->|requests| api[pocketop api]
  api -->|replies and live numbers| frontend
  api <--> agent[Agent<br/>history, alerts]
  api -.->|when there is no agent| os[Your machine]
```

1. You type `pocketop`. It reads the name of the frontend in your config file, and starts the program that
   the folder of the frontend names.
2. That program has the terminal to itself. It starts `pocketop api` as a child, and talks to it over
   standard input and output.
3. `pocketop api` finds the agent. If there is none, it reads the machine itself, so your frontend works
   either way.
4. When your program ends, you are back in the shell, and `pocketop api` ends too.

There is no library that you need, no network, no port and no key. If a language can start a program and
read JSON, it can be a frontend.

## Start with one that works

```sh
pocketop frontend new mine
pocketop --frontend mine
```

The folder `~/.config/pocketop/frontends/mine`, or `%APPDATA%\pocketop\frontends\mine` on Windows, now has
three files:

| File | |
|---|---|
| `frontend.toml` | How to start it |
| `main.ts` | The frontend: graph, memory, alerts, and a list of processes that can be ended |
| `protocol.d.ts` | All data and requests with their explanations, so your editor completes them |

It needs [Node.js](https://nodejs.org) 22.18 or newer, which runs TypeScript as it is. Nothing has to be
installed or built. Change `main.ts`, open it again, and that is the whole cycle.

**For another language,** write your own program next to it, name it as `run` in `frontend.toml`, and delete
`main.ts`. [The four parts](#the-four-parts) has a program in Python to begin with.

To open it with every `pocketop`, name it in your own config file, `~/.config/pocketop/config.toml` or
`%APPDATA%\pocketop\config.toml`:

```toml
[ui]
frontend = "mine"
```

## Or let an AI make it

Describe what you want to see. The pages of these docs are also there as plain Markdown, made for this:
put `.md` behind the address of any page. Copy this, and change the first lines:

```text
Make a terminal frontend for Pocketop, a system monitor.

What I want: <one large graph of the processor, the five busiest programs below it,
calm colors, and red only when an alert is firing>
Language: <TypeScript without packages, as in the starter>
Name: <mine>

Read these pages first. They are complete, so do not guess any request or field:
- https://pocketop.damnlabs.com/docs/build-a-frontend.md
- https://pocketop.damnlabs.com/docs/api.md

Begin with `pocketop frontend new <name>`, and keep what works: the connection, the handling of
updates, and giving the terminal back. Then go through "Before you share it" on the first page and
check each point. Test it with `pocketop --frontend <name>`.
```

An assistant that works in your terminal, such as Claude Code or Codex, can do all of that by itself. In
a chat, give it the files `main.ts` and `protocol.d.ts` as well, and put its answer into `main.ts`.

It is a program that runs with your rights. So read what it wrote, above all where it ends processes,
starts programs or opens connections. A frontend needs none of these but `pocketop api`.

## The folder

A frontend is any folder with a `frontend.toml`:

```toml
api = 1
run = ["python3", "main.py"]
description = "Processor and memory, and nothing else"
```

| Setting | |
|---|---|
| `api` | Required. The version of the data it was made for, now `1` |
| `run` | Required. A program and its arguments |
| `description` | One sentence for `pocketop frontend list` |

- The name of the folder is the name of the frontend: letters, digits, `-` and `_`, at most 64.
- The first entry of `run` is a file in the folder, such as `"mine"`, or a program that is installed,
  such as `"node"`. On Windows, `.exe` can be left out, so the same file fits all systems.
- It starts inside its folder, so it finds its own files with short paths.
- Any other setting is refused, so that a typing mistake does not go unnoticed. Settings of your own
  belong in a file of your own.

The variable `POCKETOP` has the path of the right `pocketop`. Use it to start `pocketop api`, and plain
`pocketop` when it is not set. Then your frontend also runs without being opened by Pocketop.

## The four parts

Every frontend has the same four parts. Here they are in Python, as one complete program. It shows
processor, memory, alerts and processes, and `p` finds the busiest moment of the last day. Save it as
`main.py` next to the `frontend.toml` above, and it runs. On Windows, `curses` needs the package
`windows-curses`.

```python
import curses, json, os, queue, signal, subprocess, sys, threading, time

api = subprocess.Popen(
    [os.environ.get("POCKETOP", "pocketop"), "api"],
    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
    encoding="utf-8", bufsize=1,
)
messages = queue.Queue()
last_id = 0


def read():
    for line in api.stdout:
        messages.put(json.loads(line))
    messages.put(None)  # pocketop api has ended


def ask(request):
    """Sends a request. The reply arrives later, with the same id."""
    global last_id
    last_id += 1
    print(json.dumps({"id": last_id, "request": request}), file=api.stdin)
    return last_id


def clean(text):
    """Any program can choose its name. Control characters could change your terminal."""
    return "".join(letter if letter.isprintable() else " " for letter in text)


def main(screen):
    curses.curs_set(0)
    screen.timeout(50)  # wait this long for a key, then look for messages
    machine, processes, alerts = {}, {}, []
    peak, peak_id = None, None

    ask({"type": "watch", "needs": {"cpu": True, "memory": True, "processes": True}})
    while True:
        key = screen.getch()
        if key == ord("q"):
            return
        if key == ord("p"):  # the busiest moment of the last day
            now = int(time.time() * 1000)
            day = {"from": now - 86_400_000, "to": now}
            peak_id = ask({"type": "history", "query": {
                "range": day, "points": 500, "metrics": ["cpu.used_percent"],
            }})

        while not messages.empty():
            message = messages.get()
            if message is None:
                return
            if message["type"] == "update":
                update = message["update"]
                changes = update.pop("processes")
                machine.update({name: part for name, part in update.items() if part is not None})
                if changes:
                    processes.update({process["pid"]: process for process in changes["changed"]})
                    for pid in changes["gone"]:
                        processes.pop(pid, None)
            elif message["type"] == "alerts":
                alerts = message["alerts"]
            elif message["type"] == "source" and not message["agent"]:
                alerts = []
            elif message["type"] == "reply" and message["id"] == peak_id:
                reply = message["reply"]
                if reply["type"] == "failed":
                    peak = reply["value"]
                elif points := [p for series in reply["value"] for p in series["points"]]:
                    top = max(points, key=lambda point: point["peak"])
                    peak = time.strftime("%H:%M", time.localtime(top["time"] / 1000))
                    peak = f"Busiest at {peak} with {top['peak']:.0f}%"

        height, width = screen.getmaxyx()
        lines = []
        if cpu := machine.get("cpu"):
            lines.append(f"CPU     {cpu['usage']:5.1f}%  " + "█" * int(cpu["usage"] / 100 * (width - 18)))
        if memory := machine.get("memory"):
            used = memory["used"] / memory["total"]
            lines.append(f"Memory  {used * 100:5.1f}%  " + "█" * int(used * (width - 18)))
        lines += [f"! {alert['message']}" for alert in alerts]
        lines += [peak or "p: busiest moment of the day   q: quit", ""]
        for process in sorted(processes.values(), key=lambda p: -p["cpu"]):
            lines.append(f"{process['cpu']:7.1f}%  {process['memory'] / 2**20:8.0f} MB  {process['name']}")

        screen.erase()
        for row, line in enumerate(lines[:height - 1]):
            screen.addnstr(row, 0, clean(line), width - 1)
        screen.refresh()


threading.Thread(target=read, daemon=True).start()
signal.signal(signal.SIGTERM, lambda *_: sys.exit())
try:
    curses.wrapper(main)  # gives the terminal back, also after a mistake
except KeyboardInterrupt:
    pass
```

### 1. The connection

Start `pocketop api` once and keep it open for as long as you run. **Read in one place**, on a thread of
its own or in an event loop, and do something according to `type`. Never send a request and then take the
next line for its reply: live numbers come in between. Remember what you asked by `id`.

Two traps:

- **Long lines.** The list of all processes is one line of several hundred KB. Some readers have a limit,
  such as `Scanner` in Go.
- **Output that waits.** Send each line right away. In Python that is `bufsize=1`, and in C and many
  others `flush`.

When the output ends, `pocketop api` is gone. End too, or say so.

### 2. What you know

Keep one state, and let messages change it:

- `update` brings only what changed. **`null` means "as before", not "nothing".**
- `processes` has only the changes. Keep a map by `pid`, put in everything from `changed`, and take out
  every PID in `gone`.
- `alerts` is always the complete list.
- `source` says whether there is an agent. When it comes or goes, the live numbers simply go on: do not send
  `watch` again, and keep your map. Only ask again for what came from the agent, such as the history.

After a new `watch`, everything arrives again from the start, so empty the map of processes when you send
one.

### 3. The screen

Draw from the state, never from a message. Then it does not matter what arrives when, and a change of the
size of the window is only another draw.

- **Use the other screen** of the terminal, hide the cursor, and undo both at the end. Libraries do it for
  you.
- **Draw all at once** and write over the old picture, instead of clearing it first. That does not flicker.
- **Remove control characters from every name.** Any program can choose its name, and with some it could
  give commands to your terminal.
- **Count columns, not letters.** Chinese, Japanese and Korean letters and most emoji take two columns.
  Libraries have a function for that.
- **Give the terminal back**, also after a mistake in your program and when it is told to end. If it stays
  broken, type `reset`.

### 4. Keys

`q` and Ctrl+C should end it, because everyone tries them first. Ask before you end a process or restart a
service: Pocketop does what you say without asking again.

## Add what you need

| You want | Send |
|---|---|
| Other live numbers | [`watch`](api.md#watch) with other `needs` |
| The busiest programs, without a list of all processes | [`watch`](api.md#watch) with `busiest` |
| A graph of the last day or year | [`history`](api.md#history), with the width of the graph as `points` |
| What caused a peak | [`processesAt`](api.md#processesat) with the time of the peak |
| What used the most today | [`usage`](api.md#usage) by app, user, service or container |
| A graph of what one program or service used | [`usageOver`](api.md#usageover) with its name |
| When a program ran, and for how long | [`runs`](api.md#runs) |
| Whom a program talks to | [`usage`](api.md#usage) by `remote`, with `app` |
| Names instead of addresses | [`names`](api.md#names) |
| A list of what happened | [`events`](api.md#events) |
| Details of a process | [`processDetails`](api.md#processdetails) |
| Logs of a service | [`logs`](api.md#logs) |
| Errors in the log, or a search | [`logs`](api.md#logs) with `severity` or `search` |
| A graph of when the log was busy | [`logActivity`](api.md#logactivity) |
| To end or restart something | [`kill`](api.md#kill-and-forcekill), [`restartService`](api.md#restartservice) |
| To change alerts | [Rules](api.md#rules) and [receivers](api.md#receivers) |
| To change what is recorded | [`recording` and `setRecording`](api.md#what-is-recorded) |

### Several pages

Send a new `watch` whenever the page changes, with only what that page shows. Pocketop reads what someone
looks at every second, and everything else rarely. Watching all processes on a page without processes costs
processor time for nothing.

### The past

Ask for as many `points` as your graph is wide, and ask again when somebody moves or zooms. Keep the answer
until then: the past does not change. When a second question is sent before the first one is answered, only
the newer `id` counts.

**A graph that ends now** takes its past from `history`, and goes on with the values of `update`. These come every
second, but one column mostly stands for more than that. So put both into the same columns:

```text
step   = (to - from) / (points - 1)      milliseconds that one column stands for, rounded up
column = floor(time / step)
```

The points of the history start at multiples of `step` as well, so they fit. Average the live values of one
column, and keep the highest as its peak. Peaks in the history are a little lower than what you saw live,
because one sample there is the average of 10 seconds.

**Gaps.** Points without data are missing. When two points are further apart than `step`, and also further than
the samples, which are 10 seconds unless the config says otherwise, nothing was recorded in between.

**When you come back to a page,** ask again, because nobody watched for it meanwhile.

### Without the agent

Many people try a frontend before they install the agent. When `source` says that there is none, leave out
history and alerts, and say in one line that `pocketop install` brings them. Everything else works.

## Other languages

Only the start differs. These print the processor use, and are all that you need to begin.

**Go**, without packages:

```go
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
)

type message struct {
	Type   string `json:"type"`
	Update struct {
		Cpu *struct {
			Usage float64 `json:"usage"`
		} `json:"cpu"`
	} `json:"update"`
}

func main() {
	program := os.Getenv("POCKETOP")
	if program == "" {
		program = "pocketop"
	}
	api := exec.Command(program, "api")
	input, _ := api.StdinPipe()
	output, _ := api.StdoutPipe()
	if err := api.Start(); err != nil {
		fmt.Fprintln(os.Stderr, "Cannot start pocketop:", err)
		os.Exit(1)
	}
	fmt.Fprintln(input, `{"id":1,"request":{"type":"watch","needs":{"cpu":true}}}`)

	lines := bufio.NewReader(output) // not a Scanner, whose lines are at most 64 KB
	for {
		line, err := lines.ReadBytes('\n')
		if err != nil {
			return
		}
		var next message
		if json.Unmarshal(line, &next) == nil && next.Update.Cpu != nil {
			fmt.Printf("\rCPU %5.1f%%", next.Update.Cpu.Usage)
		}
	}
}
```

**Rust**, with `serde_json`:

```rust
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let program = std::env::var("POCKETOP").unwrap_or("pocketop".into());
    let mut api = Command::new(program)
        .arg("api")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = api.stdin.take().unwrap();
    writeln!(input, r#"{{"id":1,"request":{{"type":"watch","needs":{{"cpu":true}}}}}}"#)?;

    for line in BufReader::new(api.stdout.take().unwrap()).lines() {
        let message: serde_json::Value = serde_json::from_str(&line?)?;
        if let Some(usage) = message["update"]["cpu"]["usage"].as_f64() {
            print!("\rCPU {usage:5.1}%");
            std::io::stdout().flush()?;
        }
    }
    Ok(())
}
```

**A shell**, with [`jq`](https://jqlang.org):

```sh
#!/usr/bin/env bash
{ echo '{"id":1,"request":{"type":"watch","needs":{"cpu":true}}}'; cat; } |
  "${POCKETOP:-pocketop}" api |
  jq --unbuffered -rj 'select(.update.cpu) | "\rCPU \(.update.cpu.usage | round)%  "'
```

For the screen, these libraries are a good start:

| Language | Library |
|---|---|
| Rust | [Ratatui](https://ratatui.rs) |
| Go | [Bubble Tea](https://github.com/charmbracelet/bubbletea) |
| Python | [Textual](https://textual.textualize.io) |
| JavaScript, TypeScript | [Ink](https://github.com/vadimdemedes/ink) |

It does not have to be a screen at all. A frontend can open a window, serve a page to your browser, or
speak.

## Find mistakes

- **Look at the data.** Everything your frontend gets, you can also see in a shell:

  ```sh
  echo '{"id":1,"request":{"type":"watch","needs":{"memory":true}}}' | pocketop api
  ```

- **Show every `failed`.** It has a sentence that says what is wrong with a request.
- **Write to a file.** What you print goes to the screen that you draw on. Write notes to a file, and read
  it with `tail -f` in another window.
- **Run it directly.** `node main.ts` or `python3 main.py` in its folder does the same, and shows errors of the
  language.
- **Without the agent,** your frontend runs when nothing answers at the address of the agent:
  `POCKETOP_SOCKET=/none pocketop --frontend mine`.
- **With an agent of your own.** This one needs no administrator, has its own history, and you can stop and
  start it while your frontend is open:

  ```sh
  export POCKETOP_SOCKET=~/try.sock POCKETOP_STATE=~/try-state POCKETOP_CONFIG=~/try.toml
  touch ~/try.toml && pocketop agent     # in one window
  pocketop --frontend mine               # in another one, after the same export
  ```

- **Read the reason.** When a frontend cannot start, the built-in interface opens and says why.
  `pocketop frontend list` shows mistakes in each `frontend.toml`.

To try it with a computer that you do not have, there is an invented one in the
[source code](https://github.com/pixelactstudio/pocketop/tree/main/apps/frontends). It speaks like
`pocketop api` and needs [Rust](https://rustup.rs) to build:

```sh
git clone https://github.com/pixelactstudio/pocketop && cd pocketop/apps/frontends
cargo build -p demo
POCKETOP=$PWD/target/debug/demo node ~/.config/pocketop/frontends/mine/main.ts
```

`DEMO=quiet` makes it a small server, `DEMO=huge` one with 128 cores, `DEMO_AGENT=no` takes away the agent,
`DEMO_NASTY=yes` has names that attack the terminal, and `DEMO_BROKEN=history,events` lets these requests fail.

## Before you share it

- It works at 80 by 24 and in a very large window, and when the size changes.
- It works without the agent, and when the agent comes or goes. [Find mistakes](#find-mistakes) says how to try
  that.
- It works on a machine without battery, without graphics card, and with 100 cores.
- It asks only for what is on the screen.
- It asks before it ends or restarts anything.
- Names with control characters, very long names and names in other scripts do not break it.
- It ignores fields and messages that it does not know.
- The terminal is as it was, after `q`, after Ctrl+C, and after a crash.
- `description` says in one sentence what is special about it.

## Share it

A frontend is only its folder, so an archive of the folder or a Git repository is all that others need:

```sh
git clone https://example.com/you/mine ~/.config/pocketop/frontends/mine
pocketop --frontend mine
```

Leave the right program for each system in it, or use a language that runs everywhere. Say which programs
have to be installed.

The ten [ready-made ones](frontends.md#ready-made-ones) are made in exactly this way, with nothing that
yours cannot have. Their source code is a good place to look something up.
