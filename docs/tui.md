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
| `1` | Overview | What is wrong, CPU, memory, disks, network, temperatures, GPU, battery, fans and the busiest programs |
| `2` | Processes | All processes, as a list or a tree |
| `3` | Services | systemd units, Windows services or launchd jobs |
| `4` | Containers | Docker and Podman |
| `5` | Ports | What listens where |
| `6` | History | The past of all of it, with what ran at any moment. Needs the agent |
| `7` | Alerts | What is wrong now, what was before, the rules and the receivers. Needs the agent |
| `8` | Logs | The journal or the event log, of everything or of one service |

The overview answers three questions, from the top: is something wrong, how busy is the computer, and
which programs keep it busy.

- The first line says which alerts are firing. It is only there when some are, and a click opens them.
- `CPU` has the last minutes. The box next to them has the last seconds of each core, the temperature,
  the clock speed, the power and the load, and a line for each graphics card with its memory. What the
  system does not say is left out. On the lower border are disk wait and steal, from 1% on and only on
  Linux. In a small window only the cores stay.
- `Disks` says how full each one is, and what is left where there is room. If not all fit, the fullest
  ones are there. One that says it is `failing` has that in red. In a larger window there is also its
  [health](calculations.md#disk-health), such as how worn it is.
- `Network` has what all real interfaces receive and send now, and the addresses of this computer.
  Those of container bridges are left out.
- `Hardware` has the hottest sensor of each part, the battery with how much of its original capacity
  it still holds, how busy the graphics card is, and the fans, in turns per minute. Only Linux tells the
  fans by itself. Windows needs [another program](install.md#sensors-on-windows).
- `v` switches the list between `Programs`, `Processes` and `Tree`, and so does a click on one of the
  names. Under `Programs`, all processes of a program are one line, and `Enter` shows or hides them.
  The threads of the Linux kernel are one line too. CPU is the share of the whole computer here, so
  that everything adds up to the number at the top. The tab `Processes` has the share of one core
  instead. Selecting, sorting, filtering and ending a process work as in that tab.

In a large window, from 170 columns and 40 lines on, the four boxes are below each other on the right,
with graphs for the memory and the network, and the list has the full height on the left.

In the lists, the more it is, the brighter: numbers under 1% of CPU, 100 MB of memory or 100 KB/s step
back, and those from 10%, 1 GB or 1 MB/s are bold. Sorting by a column still shows the exact order.

[Calculations](calculations.md) says what each number means. More details, such as what each disk reads
and writes or the totals of each interface, are in the [panels](#layout-of-the-overview) of a layout of
your own.

### Details of a process

`Enter` on a process shows what it uses in four boxes: CPU, memory, disk and network. Each has the last
minutes, and below them the last 24 hours, or the time since the process started. The agent recorded
those, so without it only the last minutes are there. A click on the last 24 hours opens the history at
that moment. Below are its command, user and parents, the processes it started, its ports, its
connections and its open files. On Linux, its control group is there as well. In a low window, disk and
network are lines of text instead of boxes.

### How often the lists change

The numbers of a process change every second, and a list that is sorted by them would never stand still.
So the lists of processes on `Overview` and `Processes` change every 3 seconds, and show the average of
that time. `+` and `-`, or a click on `every 3s` in the border, choose 1, 2, 3, 5 or 10 seconds. That
lasts until you quit, so set [`every`](configuration.md#ui) to keep it. The graphs and all other numbers
go on every second. `z` stops everything.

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
| `Enter` | Open: details of a process, processes of a program, logs of a service, processes of a container |
| `t` | Processes as a tree or as a list, or on the overview by program |
| `p` `l` | Processes of a service, logs of the service of a process |
| `x` | End a process. A dialog asks first: `y` asks it to end, `f` forces it |
| `n` | Change the priority of a process |
| `z` | Pause the display, and continue it |
| `+` `-` | Change the lists of processes less often, or more often |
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
all threads of the process get it. On Windows there are five steps instead, as in Task Manager: low,
below normal, normal, above normal and high. This also only works in the terminal.

Ending processes, sending signals, changing priorities and restarting services uses your own rights,
never those of the agent. Without more rights, on Linux and macOS you can only raise the nice value of your own processes,
and not lower it again. If your rights are
not enough, start `sudo pocketop`, or open the terminal as administrator on Windows.

The mouse works everywhere: click tabs, rows, column titles and the hints in the last line. A
second click on a row opens it.

### History

| Key | Does |
|---|---|
| `←` `→` or the wheel | Go through the time. The table shows what ran at the cursor |
| `+` `-` | Zoom, from 5 minutes to a year. The wheel does it too on the ranges at the top, and on the charts with `Ctrl` or `Alt` where the terminal passes that on |
| Right click, middle click | Zoom in at that place, and out again |
| `[` `]`, `Shift` with `←` `→`, or dragging | Move the timeline |
| `p` | Go to the highest peak of the chart in focus |
| `m` or a click on a name | Another chart. The table is then sorted by what explains it |
| `v` | Switch between the moment, totals and events |
| `g` | Totals by app, user, service, container or address |
| `a` | Addresses that the selected app talked to |
| `n` | Back to now |

The timeline ends where the records begin.

To find out what used the network this month: `6`, click `30d` and `Download`, then `v`.

Bars are averages. The dots above them are the highest values, so short spikes stay visible in long
ranges. The chart in focus is the brightest one, and the table below explains it. On the overview, a
click on a graph opens the history at that moment.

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
| `dark` | Shades of gray and one warm light, on the background of the terminal. Only what needs a look is yellow or red |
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
names are `background`, `text`, `dim`, `border`, `accent`, `selected`, `good`, `warn`, `bad`, `down`,
`up`, `cpu`, `memory`, `disk` and `gpu`. The last six are for the parts of the computer: a meter or a
graph has the color of its part until it needs a look, and then that of `warn` or `bad`. In `dark` they
all have the same, and `light`, `contrast`, `catppuccin` and `gruvbox` tell the parts apart.

With `NO_COLOR` set, there are no colors at all. Nothing is said by color alone.

### Layout of the overview

```toml
[ui.overview]
top = ["cpu"]                                         # over the full width
row = ["memory", "disks", "network", "hardware"]      # next to each other, a few numbers each
bottom = ["processes"]                                # over the full width, below all others
heights = { cpu = 12 }                                # in lines, the others share the rest
```

Two sides with larger panels, and graphs for the memory and the network:

```toml
[ui.overview]
left = ["memory", "network"]
right = ["disks", "gpu", "battery", "temperatures"]
split = 50                                            # width of the left side in percent
```

Panels are `cpu`, `memory`, `battery`, `network`, `disks`, `gpu`, `temperatures`, `hardware` and
`processes`, which lists what runs. What you leave out is not read for this tab either, except
for CPU, memory and network, which the top line shows on every other tab. `cpu` also reads the
temperatures and the graphics cards.

With `top`, `left` or `right` in the file, but neither `row` nor `bottom`, these two are empty. So a
layout from an older version stays as it was.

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
