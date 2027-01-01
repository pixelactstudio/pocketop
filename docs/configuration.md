---
title: Configuration
description: Every setting, with its default and its limits
---

The settings of the machine are in one file, in the format [TOML](https://toml.io):

| System | Path |
|---|---|
| Linux | `/etc/pocketop/config.toml` |
| Windows | `C:\ProgramData\pocketop\config.toml` |
| macOS | `/usr/local/etc/pocketop/config.toml` |

`pocketop install` writes it with all defaults and an explanation of each. Every setting is
optional, so an empty or missing file is fine too.

## Which file

There can be a second file, your own. It is only for how Pocketop looks to you, and needs no administrator:

| | Of the machine | Your own |
|---|---|---|
| Path on Linux | `/etc/pocketop/config.toml` | `~/.config/pocketop/config.toml` |
| Path on Windows | `C:\ProgramData\pocketop\config.toml` | `%APPDATA%\pocketop\config.toml` |
| Path on macOS | `/usr/local/etc/pocketop/config.toml` | `~/.config/pocketop/config.toml` |
| Who may change it | Administrators | You |
| Who reads it | The agent | The interface and `pocketop web` |
| Sections | All | Only [`[ui]`](#ui) and [`[web]`](#web) |
| It is there | After `pocketop install` | When you or `pocketop face use` make it |

```mermaid
flowchart LR
  system[Config of the machine] --> agent[Agent:<br/>recording, alerts, devices]
  app[Changes from the app<br/>or the page] -->|only what the file<br/>leaves at its default| agent
  own[Your own config] --> looks[Interface and<br/>pocketop web]
  system -.->|a section that is<br/>not in your own| looks
```

A section in your own file replaces that of the machine as a whole. The two are not mixed line by line.

Three more places hold settings. You never have to open them: the agent keeps [changes from the
app](#from-the-app) in `recording-edits.json`, [rules and receivers](alerts.md) that were made in the interface, on
the page or in the app in `alert-edits.json`, and paired devices in its state directory. What is in the config file
wins over the first two.

To change the file of the machine:

```sh
sudo nano /etc/pocketop/config.toml   # or any other editor
sudo pocketop config check            # finds mistakes
pocketop status                       # says so when the agent still uses the old settings
```

On Windows, open the editor as administrator, such as with
`Start-Process notepad C:\ProgramData\pocketop\config.toml -Verb RunAs`, and leave out `sudo`.

## How changes apply

The agent notices changes by itself. It looks at the file each time it reads the machine, so every
10 seconds by default, and waits until the file has stayed the same for a second. No restart is
needed.

A setting that does not exist or does not make sense is an error, never ignored. Then the agent
keeps the old settings, and `pocketop status` says what is wrong. If it starts with a broken file,
it uses the last settings that worked, from a copy in its state directory. Without a copy, it uses the
defaults, and removes no history until the file is fixed. `sudo pocketop config check` finds mistakes
before that.

## From the app

A paired device with the right `--settings` can change what is recorded: `[collectors]`, the times
under `[history]` with `enabled` and `max_size`, and `system` and `processes` under `[sampling]`. For
`quiet_hours` it needs `--alerts` instead. Nothing else is within its reach. The
[page in the browser](web.md#what-the-page-may-do) of another computer is such a device. On its own computer,
it can only change `quiet_hours`, because the rest takes an administrator. To allow it:

```sh
pocketop devices allow <device> --settings
```

The agent cannot write the config file. It keeps these changes in its state directory, in
`recording-edits.json`.

- A setting that has its default in the config file counts as not set there. Otherwise nothing could
  be changed, because `pocketop install` writes a file with all defaults. The change from the app
  applies.
- Any other value in the config file wins, and the app cannot change it. Only `containers` can always be
  changed in the app, because its default was another one up to version 0.2.
- When a level of the history would end before a finer one, because the config file has changed since,
  what is not in the config file gives way.
- While the config file has a mistake, the app can change nothing, and earlier changes from it delete
  no history.
- When `recording-edits.json` is damaged, nobody knows what was set there. Then everything in the
  history stays, and `pocketop status` says so. The app shows 100 years and 1024 TB in this case, until
  somebody sets other values there.
- When two people change something at the same time, the second one gets an error and sees the new
  values, instead of undoing the first.

A shorter time or a smaller size deletes older history for good, with the next writing. Every change
is recorded with the old and the new value.

## What changed

An update never changes your config file. A setting that is new has its default until you write it into the file.
A default that is different only applies to you when your file does not have that line. The file that `pocketop
install` once wrote has all lines, so there the old value stays.

**After version 0.3.0**

| Setting | What is new |
|---|---|
| [`[sensors]`](#sensors) | New: more sensors on Windows, from LibreHardwareMonitor |

**Version 0.3.0**

| Setting | What is new |
|---|---|
| [`[collectors]`](#collectors) `containers` | The default was `false` and is `true`. It still needs [access to Docker](install.md#linux) |
| [`[history]`](#history) `names` | New: how many processes one interval lists by name |
| [`[history]`](#history) `events` | Also holds programs that crashed |
| [`[remote]`](#remote) `enabled` | The default was `false` and is `true`. Still no port is open until you pair a device |
| [`[remote]`](#remote) `interface` | The default was `"tailscale"` and is the new value `"auto"`: only the networks that you choose when pairing |
| [`[people]`](#people) | New: whose devices get in without pairing |
| [`[ui]`](#ui) `every` | New: how often the lists of processes change |
| [`[ui.overview]`](#uioverview) `row`, `bottom` | New, with the panel `hardware`. The overview looks different by default. A layout of your own stays |
| [`[ui.themes.<name>]`](#uithemesname) | The new colors `cpu`, `memory`, `disk` and `gpu` |
| [`[web]`](#web) | New: the page in the browser |
| [Ready-made rules](alerts.md#presets) | The new rule `disk failing`. Leave it out with `skip` |
| [Conditions of rules](alerts.md#conditions) | `disk.failing`, `disk.wear_percent`, `battery.health_percent` and `battery.cycles` |

To get the new defaults for devices and containers in an older file, you need no editor: `pocketop pair` offers to
turn access on, and `sudo pocketop setup --docker` turns on containers.

**Version 0.2.0**

| Setting | What is new |
|---|---|
| [`[telemetry]`](#telemetry) | New: usage data and crash reports |
| [`[updates]`](#updates) | New: the daily look for a newer version |
| [`[ui]`](#ui) `face` | New: another interface in the place of the built-in one |

An older version of Pocketop does not know the new settings, and calls them a mistake. So take them out of the file
before you go back to one.

## Values

| Kind | Examples | |
|---|---|---|
| Time | `"500ms"` `"30s"` `"5m"` `"1h"` `"14d"` `"1y"` | A year has 365 days |
| Size | `"500MB"` `"2GB"` | `B`, `KB`, `MB`, `GB` and `TB`, in powers of 1024 |
| Secret | `"text"`, `{ env = "NAME" }`, `{ file = "/path" }` | For addresses, tokens and passwords |

A secret never appears in a log or in an error. On Linux, `/etc/pocketop/environment` sets the
environment of the agent: see [Install](install.md#secrets).

## `[sampling]`

How often things are read.

| Setting | Default | Limits | Meaning |
|---|---|---|---|
| `system` | `"10s"` | 1s to 10m | CPU, memory, disks, network and sensors, while nobody is watching |
| `processes` | `"30s"` | 1s to 1h | Processes, services and ports, while nobody is watching |
| `live` | `"1s"` | 250ms to 1m | What is on a screen, while someone is watching |
| `write` | `"1m"` | 1s to 1h | How long history stays in memory before it is written to disk in one go |

Shorter times make a finer history, and cost more CPU time and space. After a power cut, the
history since the last write is missing.

## `[collectors]`

What gets recorded in the background. A screen always reads what it shows, and an alert rule what
it needs, whatever is set here. Only `traffic` also turns it off on the screens.

| Setting | Default | Records |
|---|---|---|
| `temperatures` | `true` | All temperature sensors and fans |
| `gpus` | `true` | Use, memory, temperature and power of graphics cards |
| `processes` | `true` | Every process and what it used. On Linux and Windows also programs that crash |
| `traffic` | `true` | Network use per process and remote address. Needs `processes` too |
| `services` | `true` | Services that start, stop or fail |
| `ports` | `true` | Ports that open or close |
| `containers` | `true` | Containers that start or stop. Only works with [access to the Docker or Podman socket](install.md#linux), which amounts to full control of the machine |

CPU with its power, memory, disks, network and batteries are always recorded while the history is on.

Up to version 0.2, `containers` was `false`, and the config file that came with it says so. An update does
not change your file. To record containers there, run `pocketop setup --docker`, set it to `true`, or turn it
on in the app.

## `[sensors]`

| Setting | Default | Meaning |
|---|---|---|
| `libre_hardware_monitor` | `false` | On Windows, also read the sensors of the processor, fans and the power of the processor from LibreHardwareMonitor. [Sensors on Windows](install.md#sensors-on-windows) says how to set it up |

On Linux and macOS, it changes nothing.

## `[history]`

What is kept, and for how long. [History](history.md) explains the three levels.

| Setting | Default | Limits | Meaning |
|---|---|---|---|
| `enabled` | `true` | | `false` records nothing at all |
| `raw` | `"2d"` | | Every sample as it was taken |
| `minute` | `"14d"` | not shorter than `raw` | 1-minute averages |
| `quarter_hour` | `"1y"` | not shorter than `minute`, up to 100y | 15-minute averages |
| `max_size` | `"500MB"` | at least 10MB | The database never grows beyond this |
| `events` | `"90d"` | up to 100y | Changes of services, containers and ports, programs that crashed, and what paired devices did. The last part stays for at least 30 days |
| `alerts` | `"1y"` | up to 100y | Alerts that fired and ended |
| `commands` | `"redacted"` | `full`, `redacted`, `name` | How much of each command line is kept: everything, without values that look like a password, or only the name of the program |
| `names` | `2048` | 64 to 20000 | The most processes that one interval lists by name, with half as many apps and a fifth as many remote addresses. [The rest is added up](history.md#how-it-stays-small). More of them make the history larger, so less fits into `max_size` |

`commands` also decides what paired devices see of command lines. In messages of the log, both
`redacted` and `name` hide what looks like a password. A change counts from then on: what is already
in the history stays as it is.

## `[remote]`

Access for [paired devices](install.md#paired-devices).

| Setting | Default | Meaning |
|---|---|---|
| `enabled` | `true` | `false` keeps all devices out |
| `interface` | `"auto"` | `auto` listens only in the networks that you choose when pairing, and in Tailscale while [`[people]`](#people) names somebody there. Without either, on nothing. `tailscale`, `lan` or the name of an interface listens there all the time, and nowhere else. An address such as `0.0.0.0` is refused: the agent never listens everywhere |
| `port` | `7677` | TCP port |

Up to version 0.2, `enabled` was `false` and `interface` was `"tailscale"`, and the config file that came with
it says so. An update does not change your file. `pocketop pair` asks whether to turn access on there.

## `[people]`

People whose devices get in without pairing, because [Tailscale](https://tailscale.com) says whose they
are. It is for [`pocketop web`](web.md#from-your-tailscale-and-ssh-config) on another computer: the
Android app pairs with a code.

```toml
[people.maya]
is = ["tailscale:maya@example.com"]
may = ["kill", "logs"]
```

| Setting | Default | Meaning |
|---|---|---|
| `is` | required | How to recognize them: `tailscale:` and the login of their account, as `tailscale whois <address>` shows it |
| `may` | `[]` | What their devices may do besides looking: `kill`, `services`, `alerts`, `logs`, `settings` and `invite`, the [rights of paired devices](install.md#paired-devices). `look` can be written too, and changes nothing |

- The name, here `maya`, is your choice. The log and the list of devices show it.
- `sudo pocketop devices trust` adds your own account, to look only.
- A device with tags in Tailscale belongs to nobody, so it does not get in this way.
- Only connections through Tailscale count, so none while [`interface`](#remote) names another network.
- A paired device keeps the rights of its pairing.
- To end it, remove the section.

[Security](security.md#without-pairing) says what you trust with this.

## `[telemetry]`

[Usage data and crash reports](telemetry.md) for the makers of Pocketop.

| Setting | Default | Meaning |
|---|---|---|
| `usage` | not set | Whether usage data is sent |
| `crashes` | not set | Whether crash reports are sent |

Without them, whoever uses the machine decides, and until then the country does. `false` is final: it can only be
turned on again here. With `true`, nobody is asked, and it can still be turned off everywhere.

## `[updates]`

| Setting | Default | Meaning |
|---|---|---|
| `check` | `true` | Ask GitHub once a day for the version of the newest release, or nightly build |

When there is a newer one, `pocketop status` and the interface say so. The agent never installs
anything: [`pocketop update`](install.md#upgrade) does that, when you run it.
[Security](security.md#what-leaves-the-machine) says what GitHub sees.
While the file has a mistake, the agent does not ask, because the mistake can be in this line.

## `[alerting]`

| Setting | Default | Meaning |
|---|---|---|
| `presets` | `true` | The [ready-made rules](alerts.md#presets) |
| `skip` | `[]` | Names of ready-made rules to leave out |
| `quiet_hours` | none | Such as `"22:00-07:00"`, in local time. Only critical alerts are sent then |

### `[alerting.routes]`

`info`, `warning` and `critical` each take a list of receivers. A severity that is not listed goes
to all of them, and an empty list goes to nobody.

### `[alerting.heartbeat]`

| Setting | Default | Meaning |
|---|---|---|
| `url` | required | An address to request regularly, so that another service notices when this machine is dead |
| `every` | `"5m"` | How often, at least `"10s"` |

## `[receivers.<name>]`

You choose the name. `type` decides which other settings there are. Those in bold are required.

| Type | Settings |
|---|---|
| `ntfy` | **`url`** with the topic, `token` |
| `gotify` | **`url`**, **`token`** |
| `telegram` | **`token`**, **`chat`** |
| `discord` | **`url`** |
| `slack` | **`url`** |
| `email` | **`host`**, `port`, `user`, `password`, **`from`**, **`to`** |
| `webhook` | **`url`**, `headers`, `body` |

`port` is `587` unless you set it, and `user` and `password` only work together.
[Alerts](alerts.md#receivers) has an example of each.

## `[[alerts]]`

One block for each rule of your own. A rule with the name of a ready-made one replaces it.

| Setting | Default | Meaning |
|---|---|---|
| `name` | required | Title of the message |
| `when` | required | The [condition](alerts.md#conditions) |
| `for` | at once, `"1m"` for `stopped` | How long it must hold |
| `severity` | `"warning"` | `info`, `warning` or `critical` |
| `cooldown` | `"1h"` | Time between two messages about the same thing |
| `except` | `[]` | Names of disks, services and so on to leave out |
| `notify` | by severity | Receivers, instead of the routes |
| `message` | made from the value | Your own text, with `{subject}` and `{value}` |
| `recovery` | made from the value | Your own text for when it is over, or `false` for none |
| `quiet_hours` | from `[alerting]` | Only for this rule. An error with `critical`, which is always sent |

## `[ui]`

The [terminal interface](tui.md#settings). This section can also be in a file of your own, which then
replaces the one of the system: `~/.config/pocketop/config.toml`, or `%APPDATA%\pocketop\config.toml`
on Windows. Use that file unless you are the administrator: on Linux and Windows, nobody else can read
the one of the system, so the interface would use the defaults.

| Setting | Default | Meaning |
|---|---|---|
| `face` | `"default"` | The program that `pocketop` opens: the built-in interface, or the name of [another one](faces.md). The settings below are only for the built-in one |
| `theme` | `"dark"` | `dark`, `light`, `contrast`, `catppuccin`, `gruvbox`, `terminal` or one of your own |
| `every` | `"3s"` | How often the lists of processes change, `1s` to `60s`. They show the average of that time |

### `[ui.overview]`

| Setting | Default | Meaning |
|---|---|---|
| `top` | `["cpu"]` | Panels over the full width |
| `row` | `["memory", "disks", "network", "hardware"]` | Panels next to each other, with a few numbers each |
| `left` | `[]` | Panels on the left |
| `right` | `[]` | Panels on the right |
| `bottom` | `["processes"]` | Panels over the full width, below all others |
| `split` | `50` | Width of the left side in percent, 20 to 80 |
| `heights` | `{}` | Fixed heights in lines, 3 to 100, such as `{ cpu = 12 }`. The other panels share the rest |

Panels are `cpu`, `memory`, `battery`, `network`, `disks`, `gpu`, `temperatures`, `hardware` and
`processes`. Each can be there once. With `top`, `left` or `right` in the file, but neither `row` nor
`bottom`, the defaults are those of version 0.2: `row` and `bottom` are empty, `left` is
`["memory", "battery", "network"]` and `right` is `["disks", "gpu", "temperatures"]`.

### `[ui.themes.<name>]`

| Setting | Meaning |
|---|---|
| `base` | The theme to start from |
| `background`, `text`, `dim`, `border`, `accent`, `selected`, `good`, `warn`, `bad`, `down`, `up`, `cpu`, `memory`, `disk`, `gpu` | A color: `"#rrggbb"`, a number of the 256-color palette, or `"none"` for what the terminal uses |

## `[web]`

The [page in the browser](web.md), `pocketop web`. As with `[ui]`, this section can be in a file of your
own, which then replaces the one of the system: `~/.config/pocketop/config.toml`, or
`%APPDATA%\pocketop\config.toml` on Windows. Use that file unless you are the administrator: on Linux and
Windows, nobody else can read the one of the system, so the defaults would apply.

| Setting | Default | Meaning |
|---|---|---|
| `port` | `7678` | The port of the page on this computer, not 0. `--port` wins over it |
| `tailscale_port` | the one after `port` | The [second port that Tailscale needs](web.md#from-a-phone-or-another-computer), for the HTTPS address of the page in your tailnet. Not 0, and not the port of the page |
| `open` | `true` | Open the page in the browser. `false` is the same as `--no-open` |
| `sign_in_lasts` | `"never"` | How long a sign-in with a link lasts, counted from the sign-in, not from the last visit. `"never"`, or at least `"1m"`, such as `"12h"` or `"30d"`. `m` is minutes |

- After you change `port`, run the command that you used again: `pocketop web --always on` or
  `--tailscale on`. After you change `tailscale_port`, run `--tailscale on` again.
- `sign_in_lasts` applies at once, also to who is signed in already. It does not apply to
  [your own devices](web.md#who-needs-a-link), where Pocketop recognises you without a link.
- While the file has a mistake, `pocketop web` says what is wrong and changes nothing. A page that already
  runs goes on, but only who needs no link gets in.

## An example

```toml
[sampling]
processes = "1m"            # a small server, where less detail is enough

[history]
max_size = "200MB"

[alerting]
quiet_hours = "23:00-07:00"

[receivers.phone]
type = "ntfy"
url = "https://ntfy.sh/a-name-that-nobody-guesses"

[[alerts]]
name = "database"
when = 'process["postgres"] stopped'
severity = "critical"
```
