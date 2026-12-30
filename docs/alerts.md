---
title: Alerts
description: Rules, receivers, quiet hours and the heartbeat
---

Pocketop watches the machine in the background and tells you when something is wrong. A **rule** says
what to watch for. A **receiver** is where the message goes: your phone, a chat or a mailbox.

There are two places to set them up, and both apply while the agent runs:

- The [**Alerts** tab](tui.md#alerts) of the terminal interface, the [page in the browser](web.md) and the
  app. This is the easy way.
- The config file (`pocketop config path`). It is good for setting up several machines the same way.
  Some things only work there: routes, quiet hours, `recovery`, the heartbeat, headers of a webhook,
  and secrets from a file or the environment.

What is in the config file always wins, and can only be changed there. The agent keeps the rest in
its state directory, in `alert-edits.json`, which only the agent and administrators can read. A rule
in the config file can only name receivers that are in the config file too.

To let a paired device change alerts:

```sh
sudo pocketop devices allow <id> --alerts
```

This gives that one right, and keeps the others.

The device can then make this machine send messages to any address, also inside your network, and
sees parts of the answer when that fails. So give it only to your own devices. Changes are recorded
in the history.

Alerts are shown in the terminal interface, the page in the browser and the app right away. To get a message as well, there are
two ways.

A **receiver** gets it at once, because the machine sends it. This is the one to rely on. In the
config file:

```toml
[receivers.phone]
type = "ntfy"
url = "https://ntfy.sh/my-secret-topic"
```

Then try it with `pocketop alerts test phone`.

The **app** can tell you by itself, without a receiver. Turn it on in the app, under Settings,
Notifications, and choose there what it tells. While it is closed, it asks each machine every 15
minutes, so an alert arrives later, and only from a machine that the phone can reach at that moment.
Android can delay it by hours while the phone lies still with its screen off. What you ignore in the
app is only silent on this phone: rules still fire, and receivers still get their messages.

## Presets

These rules are on from the start. A machine that is well stays silent, also while it compiles,
plays games or uses all of its swap.

| Name | Condition | For | Cooldown | Severity |
|---|---|---|---|---|
| disk almost full | `disk.used_percent > 90 and disk.free_bytes < 10GB` | 10m | 1d | warning |
| disk full | `disk.used_percent > 97 and disk.free_bytes < 2GB` | 1m | 6h | critical |
| disk failing | `disk.failing > 0` | 1m | 1d | critical |
| memory almost full | `memory.used_percent > 95` | 10m | 6h | warning |
| processor busy for hours | `cpu.used_percent > 95` | 2h | 1d | warning |
| overheating | `temperature.celsius > 97 and temperature.celsius < 120` | 15m | 6h | warning |
| graphics card overheating | `gpu.celsius > 95 and gpu.celsius < 120` | 15m | 6h | warning |
| service failed | `service failed` | 5m | 1d | warning |
| process keeps cores busy | `process.cpu_percent > 300` | 4h | 1d | info |
| process fills the memory | `process.memory_percent > 50 and memory.used_percent > 90` | 15m | 1d | warning |
| battery almost empty | `battery.percent < 10 and battery.discharging > 0` | 2m | 2h | warning |

The first two disk rules leave out `/boot`, `/boot/efi` and `/efi`. Sensors above 120 °C are ignored, because
that is what many report when nothing is connected. A preset about something that is turned off
under `[collectors]` is off too.

`disk failing` only repeats what the drive says about itself: a SATA drive that expects to fail, or an
NVMe drive that has few spare blocks left, is degraded or can only be read. An old or worn drive, or one
with a few bad sectors, is no reason, because many work for years like that. When a drive fails, each
disk on it has an alert of its own. Where the [health is not known](calculations.md#disk-health), this
rule stays silent, so its silence does not mean that a drive is well.

To change a preset, write a rule with the same name. It replaces the preset as a whole, so also
repeat what should stay, such as `for`, `cooldown` and `except`. To leave some out, or all:

```toml
[alerting]
skip = ["battery almost empty"]
# presets = false
```

## Rules

```toml
[[alerts]]
name = "database"
when = 'process["postgres"] stopped'
severity = "critical"
notify = ["phone"]
```

| Setting | Meaning |
|---|---|
| `name` | Title of the message |
| `when` | The condition, see below |
| `except` | Names to leave out, such as `["/mnt/backup"]` or `["fwupd.service"]` |
| `for` | How long it must hold before the alert fires. A dip shorter than a tenth of that is ignored, up to five minutes |
| `severity` | `info`, `warning` (default) or `critical` |
| `cooldown` | Time between two messages about the same thing, `1h` by default |
| `notify` | Receivers. Without it, `[alerting.routes]` decides |
| `message` | Your own text. `{subject}` and `{value}` are filled in |
| `recovery` | Your own text for when it is over, or `false` for no message |
| `quiet_hours` | Instead of the one under `[alerting]`. Not with `critical`, which is always sent |

### Conditions

```text
disk.used_percent > 90                        every disk, each with its own alert
disk.used_percent["/home"] > 90               one disk
disk.used_percent > 90 and disk.free_bytes < 5GB
network.down_rate > 50MB                      per second
process["postgres"] stopped
process.cpu_percent > 300                     three cores
process["node"].memory_bytes > 2GB
process.memory_percent > 50
service["nginx"] stopped
service["nginx"] failed
service failed                                any service
container["shop"] stopped
fan.rpm["nct6798 CPU Fan"] < 200
```

Compare with `>`, `>=`, `<` or `<=`. Units are B, KB, MB, GB and TB, and also %, °C, W and rpm. Put
the condition in single quotes when it has a name in it.

What can be compared: `cpu.used_percent`, `cpu.core_used_percent`, `cpu.load`, `cpu.watts`,
`memory.used_percent`, `memory.used_bytes`, `swap.used_percent`, `disk.used_percent`,
`disk.free_bytes`, `disk.read_rate`, `disk.write_rate`, `disk.busy_percent`,
`disk.inodes_used_percent`, `disk.failing`, `disk.wear_percent`, `network.down_rate`,
`network.up_rate`, `temperature.celsius`, `fan.rpm`, `gpu.used_percent`, `gpu.memory_used_percent`,
`gpu.celsius`, `gpu.watts`, `battery.percent`, `battery.watts`, `battery.discharging`,
`battery.health_percent`, `battery.cycles`, `process.cpu_percent`, `process.memory_bytes` and
`process.memory_percent`.

- A process is found by its name or by the program it runs. When several have the same name, each is
  looked at alone and not their sum. Both sides of `and` must hold for the same one.
- `nginx` and `nginx.service` are the same service, and `code` and `code.exe` the same process. On
  Windows, capital letters make no difference.
- `stopped` fires after one minute unless `for` says something else, so a restart is no alert. When
  the process, service or container was not running when the agent started, it gets at least five
  minutes to start. After that the alert fires, because you asked for it by name.
- A service that failed also counts as stopped.
- `service failed` leaves out `systemd-coredump@…`, `drkonqi-coredump-processor@…`,
  `apport-coredump-hook@…` and `apport-forward@…`, and so do the events. The system starts one of these
  for each crash of another program, with a name that never comes back, so when one fails, no service of
  yours did. They are still in the list of services, and a rule that names one watches it. The crash
  itself is [recorded as an event](how-it-works.md#how-programs-end).
- A container that does not exist counts as stopped, and so do all of them when Docker or Podman stops
  while the agent runs. The agent needs [access to it](install.md#linux). Without that, such a rule
  waits, and `pocketop status` says so. The rule works whatever is set under `[collectors]`.
- `cpu.watts` and `fan.rpm` are only there on Linux, and only when the hardware tells them.
- `disk.busy_percent` and `disk.inodes_used_percent` are only there on Linux.
- `disk.failing` is 1 when a drive below the disk says that it is failing, otherwise 0. `disk.wear_percent`
  is how much of the life of an SSD is used, and can pass 100. Both are only there where the
  [health is known](calculations.md#disk-health).
- `battery.discharging` is 1 while the battery runs down, otherwise 0. Without it, a rule about
  `battery.percent` also fires while the battery is being charged.
- `battery.health_percent` is how much of its original capacity a full battery still holds. It and
  `battery.cycles` are only there when the battery tells them.
- When two sensors have the same name, the second one is `name #2`. A rule for `name` covers both.

### When messages are sent

- One message when an alert fires, and one when it is over. An alert that goes on is not repeated.
- An alert ends when the condition has not held for as long as `for`, but at least one minute and
  at most five. So a value that hovers around the limit is one alert.
- When an alert comes back during the cooldown, the message waits until the cooldown is over. It is
  only sent if the alert is still firing then.
- A disk or sensor that is missing keeps its alert for ten minutes. After that it counts as gone
  and the alert ends.
- Alerts that are firing are not announced again after a restart of the agent.
- Standby starts the time of `for` over. Only a short one, of up to a minute, still counts, see
  [how it is counted](calculations.md#alerts).

### Quiet hours

```toml
[alerting]
quiet_hours = "22:00-07:00"
```

In local time. Critical alerts are sent anyway. All others wait: at the end of the quiet hours you
get a message for those that are still firing, with the value of that moment. Alerts that ended by
themselves in the meantime are only in the history.

The page in the browser and the app can change them too, as long as the config file has none. A paired
device needs the right `--alerts` for it.

### Who gets what

```toml
[alerting.routes]
info = []                       # nobody
warning = ["team"]
critical = ["phone", "team"]
```

A severity that is not listed goes to all receivers.

## Receivers

Every address, token and password can also come from the environment or a file, so it does not have
to be in the config: `token = { env = "NTFY_TOKEN" }` or `token = { file = "/etc/pocketop/token" }`.

```toml
[receivers.phone]
type = "ntfy"
url = "https://ntfy.sh/my-secret-topic"
token = "tk_..."                # optional

[receivers.gotify]
type = "gotify"
url = "https://gotify.example.com"
token = "A..."                  # of an application, not of a client

[receivers.telegram]
type = "telegram"
token = "123456:ABC..."         # from @BotFather
chat = "123456789"              # the chat must have written to the bot before

[receivers.discord]
type = "discord"
url = "https://discord.com/api/webhooks/..."

[receivers.slack]
type = "slack"
url = "https://hooks.slack.com/services/..."

[receivers.mail]
type = "email"
host = "smtp.example.com"
port = 587                      # 587 uses STARTTLS, 465 TLS
user = "me@example.com"         # optional, with password
password = { env = "MAIL_PASSWORD" }
from = "Pocketop <me@example.com>"
to = ["me@example.com"]

[receivers.webhook]
type = "webhook"
url = "https://example.com/hook"
headers = { Authorization = { file = "/etc/pocketop/hook.token" } }
body = '{"text": "{message}", "level": "{severity}"}'
```

- The body of a webhook is JSON or any other text. These are filled in: `{message}` (everything in
  one text), `{title}`, `{text}`, `{host}`, `{rule}`, `{subject}`, `{severity}`, `{status}`
  (`firing` or `resolved`), and `{since}` and `{time}` in Unix milliseconds. Without `body`, all of
  them are sent as JSON.
- Encrypted connections accept the certificates that the system trusts. If your server has a
  certificate from your own authority, add that authority to the system. There is no way to turn the
  check off.
- Email is always encrypted, except to a mail server on the same machine. When the server refuses
  one of several addresses, the others still get the message.
- Redirects are not followed, so a token never reaches another server.

What cannot be sent is kept in the state directory and tried again, with growing waits, for a day.
That includes a restart of the agent. Up to 100 messages wait for each receiver, then the oldest is
dropped. A message is given up earlier when it would fail every time, such as with a wrong token.
`pocketop status` shows receivers that do not work.

## Heartbeat

An agent that is not running cannot send an alert. A service such as
[Healthchecks](https://healthchecks.io) can: Pocketop requests an address regularly, and the
service tells you when the requests stop. Pocketop also stops them when it runs but could not read
the machine for five minutes, or for three times `sampling.system` if that is longer.

```toml
[alerting.heartbeat]
url = "https://hc-ping.com/your-id"
every = "5m"
```
