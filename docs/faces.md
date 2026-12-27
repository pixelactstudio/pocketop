---
title: Faces
description: Replace the terminal interface with a ready-made one, or make your own in any language
---

Taste differs, so `pocketop` can open any interface you like. Such an interface is called a face. The
service underneath stays the same: it reads the machine, keeps the history and follows the alert
rules. A face only shows that.

## Use another one

A face is a folder in `~/.config/pocketop/faces`, or in `%APPDATA%\pocketop\faces` on
Windows. Put the folder there, and name it in your own config file, which is
`~/.config/pocketop/config.toml` or `%APPDATA%\pocketop\config.toml`:

```toml
[ui]
face = "mine"
```

Now `pocketop` opens it.

| Command | Does |
|---|---|
| `pocketop face list` | Lists what is there. The one in use has a star |
| `pocketop --face mine` | Opens one without changing the config |
| `pocketop --face default` | Opens the built-in [interface](tui.md) |

When a face cannot start, the built-in interface opens instead and says why.

A face is a program, and it runs with your rights, like anything else you start. Only use one
that you trust. As root, `pocketop` only opens a face when nobody else can change its files or
the folders above them. So with `sudo pocketop`, you get the built-in interface.

## Ready-made ones

Ten interfaces that differ in taste, not in what they know. All show live numbers, the history,
processes, services, containers, ports and alerts, and all work with keyboard and mouse. `?` lists the
keys.

| Name | |
|---|---|
| `panels` | Clear panels with your programs in color, for live numbers and for the whole history |
| `headline` | The processor leads on a large graph, and everything else follows in smaller cards |
| `split` | The computer on one side and your programs on the other, always both in sight |
| `tracks` | Every resource and every program as a wide track over the same time, like in a video editor |
| `columns` | One table: a column for each resource, a row for each program, in the same colors everywhere |
| `timeline` | Everything on one time axis, so that a peak stands right above the program that caused it |
| `traces` | Every part of the computer as a fine line, which comes from its last minutes and ends in its number now |
| `spotlight` | A list tells how the whole computer is, and what you pick in it is shown very large |
| `tiles` | A home screen of tiles, each with a picture of its own, that open into pages |
| `blocks` | A map of your memory: every program is a block, and its color says how hard it works |

They are all on the [website](https://pocketop.damnlabs.com/faces), with pictures.

One download has all of them. Unpack it in the folder for faces:

**Linux**

```sh
mkdir -p ~/.config/pocketop/faces
curl -fsSL "https://github.com/pixelactstudio/pocketop/releases/latest/download/pocketop-faces-$(uname -m)-unknown-linux-gnu.tar.gz" |
  tar -xz --no-same-owner -C ~/.config/pocketop/faces
```

**macOS**

```sh
mkdir -p ~/.config/pocketop/faces
curl -fsSL "https://github.com/pixelactstudio/pocketop/releases/latest/download/pocketop-faces-$(uname -m | sed s/arm64/aarch64/)-apple-darwin.tar.gz" |
  tar -xz -C ~/.config/pocketop/faces
```

**Windows**, in PowerShell:

```powershell
$system = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'aarch64' } else { 'x86_64' }
$file = "pocketop-faces-$system-pc-windows-msvc.zip"
Invoke-WebRequest "https://github.com/pixelactstudio/pocketop/releases/latest/download/$file" -OutFile "$env:TEMP\$file"
Expand-Archive "$env:TEMP\$file" "$env:APPDATA\pocketop\faces" -Force
```

Then look at one, without changing anything:

```sh
pocketop --face panels
```

To keep it, name it in your config file, as described above. To update them, do the same again. To
remove one, delete its folder. For a nightly build of Pocketop, put `download/nightly` in the place of
`latest/download`.

Their source code is in [apps/faces](https://github.com/pixelactstudio/pocketop/tree/main/apps/faces).

## Make your own

```sh
pocketop face new mine
pocketop --face mine
```

That is a small interface that works, in one TypeScript file, to change as you like. It needs
[Node.js](https://nodejs.org) 22.18 or newer, and nothing has to be installed or built.

It can also be any other language. All that a face does is to start `pocketop api`, write requests to it
and read what comes back, one JSON text per line. This is a complete one in Python:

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

| Read on | |
|---|---|
| [Build a face](build-a-face.md) | Step by step: the folder, the connection, the screen, tests, and how to share it |
| [Or let an AI make it](build-a-face.md#or-let-an-ai-make-it) | A text to copy for Claude, ChatGPT, Codex and others |
| [Data and requests](api.md) | Every request, message and type, with examples |
| [Examples](examples.md) | Small scripts to copy |
