---
title: Terminal interface
description: Tabs, keys, themes and layout
---

`pocketop` opens it, unless you chose [another face](faces.md). With the agent running, it shows what the agent collects. Without it, it reads
everything itself, except for history, alerts and network use per process. It switches over by
itself, and the lower right corner says which one it is: `● agent` or `○ no agent`. With `● agent !`
it cannot measure everything. A click there tells more.

## Tabs

| Key | Tab | Shows |
|---|---|---|
| `1` | Overview | CPU, memory, disks, network, GPU, temperatures, fans, battery |
| `2` | Processes | All processes, as a list or a tree |
| `3` | Services | systemd units or Windows services |
| `4` | Containers | Docker and Podman |
| `5` | Ports | What listens where |
| `6` | History | The past of all of it, with what ran at any moment. Needs the agent |
| `7` | Alerts | What is wrong now, what was before, the rules and the receivers. Needs the agent |
| `8` | Logs | The journal or the event log, of everything or of one service |

On the overview, the list below the network graphs has what each interface receives and sends now,
and its totals since it came up. The IP addresses of an interface follow its name where there is
room. In a narrow window the totals are left out before the first address, and then only that one is
shown. The fans are below the temperatures, in turns per minute. Only Linux tells them.

On Linux, the title of the CPU panel has the clock speed, and from 1% also disk wait and steal, where
there is room. The disks say how busy they are, and from above 80% how many of their inodes are used.
Under a graphics card are the programs that use most of its memory, where there is room and the driver
says. [Calculations](calculations.md) says what each number means.

The details of a process on Linux also show its control group.

## Keys

`?` lists all keys of the current tab. `:` or `Ctrl-P` searches commands, processes, services,
themes and views. These are the ones to know:

| Key | Does |
|---|---|
| `↑` `↓` `PgUp` `PgDn` `Home` `End` | Move. `j` and `k` work as well |
| `/` | Filter. All words must match. `a \| b` shows either, `!a` leaves out `a`. Without an exact match, similar names are shown |
| `Tab` | Next tab |
| `←` `→` `r` | Sort by the next column, reverse the order. In the history, `<` and `>` sort |
| `c` | Choose columns |
| `Enter` | Open: details of a process, logs of a service, processes of a container |
| `t` | Processes as a tree or as a list |
| `p` `l` | Processes of a service, logs of the service of a process |
| `x` | End a process. A dialog asks first: `y` asks it to end, `f` forces it |
| `n` | Change the priority of a process, on Linux and macOS |
| `z` | Pause the display, and continue it |
| `R` | Restart a service. A dialog asks first |
| `h` | Go back in time |
| `Esc` | Back, or clear the filter, then the selection |
| `q` | Quit |

`z` stops what is on the screen from changing, so you can read it, and says `PAUSED` at the top, or
`‖` in a narrow window. It works on the tabs that show what happens now: overview, processes, services,
containers, ports and the details of a process. Sorting and filtering still work. Going to another tab
or opening the details of a process continues it. The live graphs then show the time of the pause as
well, and the agent goes on recording all the time.

On Linux and macOS, `←` and `→` in the dialog of `x` choose a signal instead: HUP, INT, STOP, CONT,
USR1, USR2, TERM or KILL. `Enter` or `y` sends it. This only works in the terminal, never from a
phone or the [page in the browser](web.md).

On Linux and macOS, `n` changes the priority of a process: its nice value, from -20 to 19. The higher
it is, the more the process lets others go first. `←` and `→` choose, and `Enter` sets it. On Linux
all threads of the process get it. This also only works in the terminal.

Ending processes, sending signals, changing priorities and restarting services uses your own rights,
never those of the agent. Without more rights you can only raise the nice value of your own processes,
and not lower it again. If your rights are
not enough, start `sudo pocketop`, or open the terminal as administrator on Windows.

The mouse works everywhere: click tabs, rows, column titles and the hints in the last line. A
second click on a row opens it.

### History

| Key | Does |
|---|---|
| `←` `→` | Move the cursor. The table shows what ran at that moment |
| `+` `-` or the wheel | Zoom, from 5 minutes to a year |
| `[` `]`, `Shift` with `←` `→`, or dragging | Move the timeline |
| `p` | Go to the highest peak of the chart in focus |
| `m` or a click on a name | Another chart. The table is then sorted by what explains it |
| `v` | Switch between the moment, totals and events |
| `g` | Totals by app, user, service, container or address |
| `a` | Addresses that the selected app talked to |
| `n` | Back to now |

To find out what used the network this month: `6`, click `30d` and `Download`, then `v`.

Bars are averages. The dots above them are the highest values, so short spikes stay visible in long
ranges. On the overview, a click on a graph opens the history at that moment.

### Logs

| Key | Does |
|---|---|
| `f` | Follow: keep showing the newest lines. Moving up stops it |
| `s` | Leave out what is less than a warning, then less than critical, then show all lines |
| `a` | All services again, after `Enter` on a service |

### Alerts

`v` switches between what is firing, the history, the rules and the receivers. While there is no
receiver, a line says so: alerts are only shown here then, and nobody gets a message.

| Key | In the rules | In the receivers |
|---|---|---|
| `a` | Make a rule | Add a receiver |
| `Enter` or a second click | Open the rule | Replace the settings |
| `Space` | Switch it on or off | |
| `x` | Remove it. A dialog asks first | The same |
| `t` | | Send a test message, and say whether it arrived |
| `m` | Add a receiver, also from the other lists | |

`FROM` says where a rule comes from:

| | |
|---|---|
| `preset` | Comes with Pocketop. It can be changed and switched off, but not removed |
| `changed` | A preset that was changed. `x` brings the original back |
| `own` | Made here, in the app or on the page in the browser |
| `file` | From the config file. It opens to look at, and is changed in the file |

In a form, `Tab` goes to the next field, `Ctrl-S` saves, `Ctrl-U` empties a text and `Esc` leaves.
`Esc` asks first when something was typed. The form stays open until the agent has saved it, and
says what is wrong if the agent refuses.

Nobody has to know how a condition is written: in `When`, type a word such as `disk` or `service`,
choose with `↓` and `Enter`, and change the number. The list then offers what else can be done, such
as only one disk, or a second condition that must hold as well. Everything in
[Alerts](alerts.md#conditions) can also be typed.

The agent never shows the address or token of a receiver again. To change one, fill in everything
once more. Passwords and tokens are hidden while they are typed or pasted.

## Settings

They are in the `[ui]` section of a config file. Your own file is used first:
`~/.config/pocketop/config.toml`, or `%APPDATA%\pocketop\config.toml` on Windows. Without a `[ui]`
section there, the one of the system counts, see `pocketop config path`. On Linux and Windows, only
administrators can read that file, so for everyone else the defaults apply. A mistake is shown at the
start, and the defaults are used until it is fixed. [Configuration](configuration.md#ui) lists every
setting with its limits.

### Themes

```toml
[ui]
theme = "dark"
```

| Theme | |
|---|---|
| `dark` | On the background of the terminal |
| `light` | |
| `contrast` | Strong colors on black |
| `catppuccin`, `gruvbox` | |
| `terminal` | Only the 16 colors of your terminal |

To try them, press `:` and type `theme`. That lasts until you quit, so set `theme` to keep one. Your
own theme starts from one of these and replaces some colors:

```toml
[ui]
theme = "mine"

[ui.themes.mine]
base = "dark"
accent = "#ff8800"
background = "none"
```

A color is `#rrggbb`, a number of the 256-color palette, or `none` for what the terminal uses. The
names are `background`, `text`, `dim`, `border`, `accent`, `selected`, `good`, `warn`, `bad`, `down`
and `up`.

With `NO_COLOR` set, there are no colors at all. Nothing is said by color alone.

### Layout of the overview

```toml
[ui.overview]
top = ["cpu"]                              # over the full width
left = ["memory", "battery", "network"]
right = ["disks", "gpu", "processes"]
split = 50                                 # width of the left side in percent
heights = { cpu = 12 }                     # in lines, the others share the rest
```

Panels are `cpu`, `memory`, `battery`, `network`, `disks`, `gpu`, `temperatures` and `processes`.
What you leave out is not read for this tab either, except for CPU, memory and network, which the top
line always shows. `processes` lists the busiest ones. It is not there by
default, because reading all processes every second is most of the work.

## Views

A view is a tab with its filter, order, columns and tree. `w` saves the current one under a name,
and `:` finds it again. The same name replaces it. They are in `views.json` in
`~/.local/state/pocketop`, or in `%LOCALAPPDATA%\pocketop` on Windows.

## Working on it

```sh
POCKETOP_SOCKET=/tmp/demo.sock cargo run -p pocketop-tui --example demo
```

runs the interface with an invented machine behind it. That one agrees to every change of a rule or
receiver, but forgets it.
