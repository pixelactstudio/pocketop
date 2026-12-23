---
title: Terminal interface
description: Tabs, keys, themes and layout
---

`pocketop` opens it. With the agent running, it shows what the agent collects. Without it, it reads
everything itself, except for history and alerts. It switches over by itself, and the lower right
corner says which one it is: `● agent` or `○ no agent`. With `● agent !` it cannot measure
everything. A click there tells more.

## Tabs

| Key | Tab | Shows |
|---|---|---|
| `1` | Overview | CPU, memory, disks, network, GPU, temperatures, battery |
| `2` | Processes | All processes, as a list or a tree |
| `3` | Services | systemd units or Windows services |
| `4` | Containers | Docker and Podman |
| `5` | Ports | What listens where |
| `6` | History | The past of all of it, with what ran at any moment. Needs the agent |
| `7` | Alerts | What is wrong now, what was before, and the rules. Needs the agent |
| `8` | Logs | The journal or the event log, of everything or of one service |

## Keys

`?` lists all keys of the current tab. `:` or `Ctrl-P` searches commands, processes, services,
themes and views. These are the ones to know:

| Key | Does |
|---|---|
| `↑` `↓` `PgUp` `PgDn` `Home` `End` | Move. `j` and `k` work as well |
| `/` | Filter. All words must match. Without an exact match, similar names are shown |
| `←` `→` `r` | Sort by the next column, reverse the order |
| `c` | Choose columns |
| `Enter` | Open: details of a process, logs of a service, processes of a container |
| `x` | End a process. A dialog asks first: `y` asks it to end, `f` forces it |
| `R` | Restart a service. A dialog asks first |
| `h` | Go back in time |
| `Esc` | Back, or clear the filter, then the selection |

Ending processes and restarting services uses your own rights, never those of the agent.

The mouse works everywhere: click tabs, rows, column titles and the hints in the last line. A
second click on a row opens it.

### History

| Key | Does |
|---|---|
| `←` `→` | Move the cursor. The table shows what ran at that moment |
| `+` `-` or the wheel | Zoom, from 5 minutes to a year |
| `[` `]` or dragging | Move the timeline |
| `p` | Go to the highest peak of the chart in focus |
| `m` or a click on a name | Another chart. The table is then sorted by what explains it |
| `v` | Switch between the moment, totals and events |
| `g` | Totals by app, user, service, container or address |
| `a` | Addresses that the selected app talked to |
| `n` | Back to now |

To find out what used the network this month: `6`, click `30d` and `Download`, then `v`.

Bars are averages. The dots above them are the highest values, so short spikes stay visible in long
ranges. On the overview, a click on a graph opens the history at that moment.

## Settings

They are in the `[ui]` section of a config file. Your own file is used first:
`~/.config/pocketop/config.toml`, or `%APPDATA%\pocketop\config.toml` on Windows. Without a `[ui]`
section there, the one of the system counts, see `pocketop config path`. A mistake is shown at the
start, and the defaults are used until it is fixed.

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

To try them, press `:` and type `theme`. Your own theme starts from one of these and replaces some
colors:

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
What you leave out is not collected either. `processes` lists the busiest ones. It is not there by
default, because reading all processes every second is most of the work.

## Views

A view is a tab with its filter, order, columns and tree. `w` saves the current one under a name,
and `:` finds it again. The same name replaces it. They are in `views.json` in
`~/.local/state/pocketop`, or in `%LOCALAPPDATA%\pocketop` on Windows.

## Working on it

```sh
POCKETOP_SOCKET=/tmp/demo.sock cargo run -p pocketop-tui --example demo
```

runs the interface with an invented machine behind it.
