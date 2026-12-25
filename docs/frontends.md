---
title: Frontends
description: Replace the terminal interface with another one, or make your own in any language
---

Taste differs, so `pocketop` can open any interface you like. The service underneath stays the
same: it reads the machine, keeps the history and follows the alert rules. A frontend only shows
that.

## Use another one

A frontend is a folder in `~/.config/pocketop/frontends`, or in `%APPDATA%\pocketop\frontends` on
Windows. Put the folder there, and name it in your own config file, which is
`~/.config/pocketop/config.toml` or `%APPDATA%\pocketop\config.toml`:

```toml
[ui]
frontend = "mine"
```

Now `pocketop` opens it.

| Command | Does |
|---|---|
| `pocketop frontend list` | Lists what is there. The one in use has a star |
| `pocketop --frontend mine` | Opens one without changing the config |
| `pocketop --frontend default` | Opens the built-in [interface](tui.md) |

When a frontend cannot start, the built-in interface opens instead and says why.

A frontend is a program, and it runs with your rights, like anything else you start. Only use one
that you trust. As root, `pocketop` only opens a frontend when nobody else can change its files or
the folders above them. So with `sudo pocketop`, you get the built-in interface.

## Make your own

```sh
pocketop frontend new mine
pocketop --frontend mine
```

That is a small interface that works, in one file, to change as you like. It needs
[Node.js](https://nodejs.org) 22.18 or newer, and nothing has to be installed or built.

| File | |
|---|---|
| `frontend.toml` | How to start it |
| `main.ts` | The frontend: graph, memory, alerts, and a list of processes that can be ended |
| `protocol.d.ts` | All data and requests with their explanations, so your editor completes them |

Change `main.ts`, open it again, and that is the whole cycle. It also runs on its own with
`node main.ts`.

### Any language

Nothing ties you to TypeScript. In `frontend.toml`, `run` is any program with its arguments:

| Setting | |
|---|---|
| `api` | Required. The version of the data it was made for, now `1` |
| `run` | Required. The program is a file in the folder, or one that is installed, such as `["python3", "main.py"]` or `["my-program"]` |
| `description` | For `pocketop frontend list` |

The program starts inside its folder and has the terminal to itself. On Windows, `.exe` can be left
out.

### Get the data

Start `pocketop api` from your program. It takes one JSON text per line on its input, and writes one
per line on its output. The variable `POCKETOP` has the path of the right `pocketop`. This is a
complete frontend in Python:

```python
import json, os, subprocess

api = subprocess.Popen(
    [os.environ.get("POCKETOP", "pocketop"), "api"],
    stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1,
)
watch = {"id": 1, "request": {"type": "watch", "needs": {"cpu": True}}}
print(json.dumps(watch), file=api.stdin)

for line in api.stdout:
    message = json.loads(line)
    if message["type"] == "update" and message["update"]["cpu"]:
        print(f"\rCPU {message['update']['cpu']['usage']:5.1f}%", end="", flush=True)
```

To look at the data, a shell is enough:

```sh
echo '{"id":1,"request":{"type":"watch","needs":{"memory":true}}}' | pocketop api
```

[Data and requests](api.md) has everything there is to ask.

### Good to know

- **Watch only what you show.** Pocketop reads what someone looks at every second, and everything
  else rarely. Watching all processes on a page without processes costs CPU time for nothing.
  Send a new `watch` when the page changes.
- **It works without the agent.** `pocketop api` then reads the machine itself. History and alerts
  are missing, and the message `source` says so.
- **Names are not safe to print.** Anyone can name a process so that it contains commands for your
  terminal. Remove control characters from every text. `ratatui`, Textual and similar libraries do it
  for you.
- **Give the terminal back.** Leave the other screen and show the cursor, even after a mistake in
  your program. If it stays broken, type `reset`.
- **A slow frontend does not fall behind.** Changes add up until you read the next line.

## Share it

A frontend is only its folder, so an archive of the folder is all that others need. Leave the
right program for each system in it, or use a language that runs everywhere.
