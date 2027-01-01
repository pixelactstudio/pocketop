<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
    <img alt="Pocketop" src="docs/images/logo-light.svg" height="56">
  </picture>
</h1>

A system monitor for Linux and Windows, written in Rust. It shows what a machine does now and what
it did before, in the terminal, in the browser and on your Android phone.

![The terminal interface: the overview, the processes, one of them up close, a day of history and the alerts](docs/images/demo.gif)

<p>
  <img src="docs/images/app/overview.png" width="24%" alt="Android app: the live CPU use of a machine, with memory, network, disks and graphics card">
  <img src="docs/images/app/history.png" width="24%" alt="Android app: charts of one day">
  <img src="docs/images/app/running.png" width="24%" alt="Android app: the processes, sorted by CPU use">
  <img src="docs/images/app/alerts.png" width="24%" alt="Android app: alerts, with the chart of a disk that is almost full">
</p>

<sub>The machine in these pictures is invented.</sub>

One program does two jobs:

- `pocketop` opens an interface in the terminal: CPU, memory, disks, network, GPU, temperatures,
  battery, processes, services, containers, open ports and logs.
- The **agent** is a small background service. It records what the machine does, so you can look
  back later, and sends alerts.

`pocketop web` shows this computer and your other machines on a page in the browser, and an Android app
can pair with the agent. The interface also works without the agent, only without history, alerts and
network use per process.

There are no accounts and there is no cloud. What Pocketop records stays on your machine.
It asks GitHub once a day whether there is a newer version, which you can turn off.

Pocketop is in early development. macOS builds, but gets best-effort support only.

History shows what the machine did, and what was running at that moment:

![History: charts of one day, with the processes at the cursor below](docs/images/history.png)

<details>
<summary>Processes, and one of the light themes</summary>

![Processes with their use of processor, memory, disk and network](docs/images/processes.png)
![History in the light theme](docs/images/light.png)

</details>

## Install

```sh
# Linux and macOS
curl -fsSL https://pocketop.damnlabs.com/install.sh | sh
```

```powershell
# Windows, in PowerShell as administrator
irm https://pocketop.damnlabs.com/install.ps1 | iex
```

Packages and nightly builds: [download page](https://pocketop.damnlabs.com/download). All details:
[docs/install.md](docs/install.md).

To see it without installing anything, unpack an archive and run `./pocketop`.

## First steps

```sh
pocketop                 # the interface. `pkt` is short for `pocketop`
pocketop status          # what the agent does, what it uses, what it misses
pocketop alerts list     # the rules, and which ones are firing
pocketop web             # the page in your browser
```

The config file is `/etc/pocketop/config.toml`, or `C:\ProgramData\pocketop\config.toml` on
Windows. `pocketop config path` prints the place. Every setting is explained in the file and has
a default: see [docs/configuration.md](docs/configuration.md). The agent notices changes by itself,
and `sudo pocketop config check` finds mistakes.

**Alerts.** Rules for common problems are there from the start. They need to know where to send
messages, for example to [ntfy](https://ntfy.sh). Open the Alerts tab (`7`) and press `m`, or put it
into the config file:

```toml
[receivers.phone]
type = "ntfy"
url = "https://ntfy.sh/a-name-that-nobody-guesses"
```

Then try it with `pocketop alerts test phone`. The same tab makes and changes rules, and so does the
page in the browser, and the app if you permit it. [docs/alerts.md](docs/alerts.md) explains rules and
all receivers. [docs/tui.md](docs/tui.md) is about the interface.

**AI agents.** Claude Code, Codex and others can ask Pocketop why something was slow or broke, instead of
guessing. One line tells them that it is there, here for Claude Code:

```sh
mkdir -p ~/.claude && curl -fsSL https://pocketop.damnlabs.com/agents.md >> ~/.claude/CLAUDE.md
```

[docs/ai-agents.md](docs/ai-agents.md) has the text that this adds, and the lines for others.

**Another interface.** Any program can take the place of the built-in one, with all of its data. That
is called a face. Ten are ready-made, and `pocketop face new mine` writes a small one that works, to
change as you like: see [docs/faces.md](docs/faces.md).

**In the browser.** The page is live, with the history, processes, services, logs and alerts. It runs on
your computer, and only that computer can reach it, until you let your other devices in:

```sh
pocketop web                  # opens the page on this computer
pocketop web --tailscale on   # your phone and other computers reach it, over Tailscale
pocketop web --link           # a link for a browser that Pocketop cannot recognise as yours
```

To add another machine, pick one that the page finds in your Tailscale or your SSH config, type a server to
reach over SSH, or run `pocketop pair` there and paste its link.
[docs/web.md](docs/web.md) says what the page can do, how to keep it on, and how
[Tailscale](https://tailscale.com) passes it on.

**Android app.** Pair it with the machine, over [Tailscale](https://tailscale.com) or in the local network.
One code can then add your machines to another phone or computer.

```sh
pocketop pair             # asks how it connects and what it may do, then shows a QR code
pocketop devices          # pick one to change what it may do, or to remove it
```

A device may only look, until an administrator allows more:
[docs/install.md](docs/install.md#paired-devices).

## What is recorded

The agent keeps this on the machine and nowhere else:

- CPU, memory, disks and their health, network, GPU, temperatures and battery, every 10 seconds
- Every process, every 30 seconds: name, command line, user, service, container, and how much
  CPU, memory, disk and network it used
- The remote addresses that programs exchange data with, and how much
- Services, containers and open ports that change, alerts, and what paired devices do

On Windows, the disk use of a process includes everything it reads and writes, also over the
network and to other programs. Windows does not count them apart.

Command lines can hold passwords. Values that look like one are replaced before they are stored.
`commands = "name"` keeps only the name of the program.

Details stay for 2 days, 1-minute averages for 14 days and 15-minute averages for a year. The
database never grows beyond 500 MB. All of this can be changed, and turned off:

```toml
[history]
enabled = false     # records nothing at all

[collectors]
processes = false   # or only leave out single things
traffic = false
```

`sudo pocketop uninstall --purge` removes the agent with everything it recorded.

## Usage data and crash reports

To show its makers what to improve, Pocketop sends usage data and crash reports: which systems and features
are used, and where in the code something went wrong. They are not linked to your name or account. They
never hold names of processes or machines, command lines or IP addresses. In the EU, the EEA, the UK,
Switzerland and India, and when the country is unknown, nothing is sent before you agree. Elsewhere it is
on by default.

```sh
pocketop telemetry         # what is collected, and whether it is on
pocketop telemetry show    # exactly what gets sent
pocketop telemetry off
```

[docs/telemetry.md](docs/telemetry.md) has the details.

## Security

- The agent does not run as root or as administrator. It has its own account with the few rights
  that it needs to see all processes. [docs/install.md](docs/install.md#what-the-agent-may-do)
  lists them. They let it read a lot, so treat its account like that of an administrator.
- Only the user who installed the agent, and administrators, can use it.
- What you do in the interface, such as ending a process, happens with your own rights. So does what you
  do on the page in the browser with this computer.
- `pocketop web` listens on this computer only, and other devices reach it only through Tailscale, if
  you say so. Your own devices need no sign-in, except this computer when it runs macOS or Windows.
  Everybody else needs a link that works once. Whoever is signed in can also change things.
- The agent opens no port until you pair a device, or let your own Tailscale devices look with
  `pocketop devices trust`. Then it listens only in the networks that this takes, with TLS and its own
  certificate. The QR code carries the fingerprint of that certificate, works once and expires after five
  minutes.
- A paired device proves who it is with its own key every time, before the agent sends anything.
  It may only look, until an administrator permits more. Every action is recorded.
- Ending processes and restarting services from a device takes a second, very small service with
  full rights. It only exists if you say yes to it when you give such a right, or run
  `pocketop install --helper`.

[docs/permissions.md](docs/permissions.md) says what each part may do, and
[docs/network.md](docs/network.md) which ports and connections there are.
[docs/protocol.md](docs/protocol.md) describes how devices connect, and
[docs/how-it-works.md](docs/how-it-works.md) how everything else does. If you find a hole,
[report it in private](SECURITY.md).

## What each system reports

| | Linux | Windows | macOS |
|---|---|---|---|
| GPU usage and memory | NVIDIA, AMD | all vendors | yes, no total memory |
| GPU temperature and power | NVIDIA, AMD | NVIDIA | no |
| Temperatures | yes | NVMe drives, and around the processor on most laptops | yes |
| Battery | yes | yes | yes, not tried on a real one yet |
| Network use per process | yes, Linux 5.11 or newer, on ARM 6.4 | yes | yes |
| Programs that crash | yes, Linux 5.11 or newer | yes | yes |

[docs/platforms.md](docs/platforms.md) has the whole list, with where everything is on each system.

On Linux, a sleeping GPU is shown as asleep and not read, because reading would wake it.

## Build

Needs Rust 1.95 or newer, a C compiler, Node 24 and pnpm.

```sh
pnpm install
pnpm --filter @pocketop/browser build
cd apps/agent
cargo build --release
```

The first two lines make the page of `pocketop web`. Without them everything else still works, and Node
and pnpm are not needed.

For everything else in this repository:

```sh
pnpm install
pnpm lint
pnpm test
```

| Path | |
|---|---|
| `apps/agent` | The program: agent, interface and command line |
| `apps/browser` | The page of `pocketop web` |
| `apps/faces` | The ready-made faces |
| `apps/mobile` | The Android app |
| `apps/web` | The website. It shows the pages in `docs` |
| `packages/client` | What a client does that is not about the phone: the connection, live values, the words for them |
| `packages/protocol` | TypeScript types, generated from the Rust types |
| `packaging` | Packages, and the test that installs and removes the agent |

`node packaging/e2e.mjs <program> --foreground` tries most features against an agent in a
temporary directory. `node scripts/measure-idle.mjs <program>` measures what the agent costs.
The limits are 0.5% of one core and 20 MB.

[CONTRIBUTING.md](CONTRIBUTING.md) says how to report a problem or send a change.

## License

[GPL-3.0](LICENSE)
