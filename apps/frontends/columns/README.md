# columns

The whole screen is one table. The columns are CPU, memory, disk and network. The rows are your programs.
The graph at the top of a column is made of the rows below it, in the same colors, so you see at once who
does it. Pick a row, and it lights up in every column while the others step back.

In a small window two columns are wide and two have only numbers. `w` changes which ones.
History is the same table over any time, from five minutes to a year.

## Colors

- Each busy program has its own color, the same on every page. Gray-blue is all the others, and the
  darkest part is the system itself.
- Blue tiles are cores, from dark (quiet) to light (busy).
- Orange and red mean trouble, and nothing else.

## Keys

| Key | |
| --- | --- |
| `1`-`7` `tab` | Now, Processes, Services, Containers, Ports, History, Alerts |
| `↑ ↓` `enter` `esc` | pick a row, look at it closely, one step back |
| `space` `a` | open or close a program, or all of them |
| `s` `S` `/` | sort by another column, find |
| `w` | disk and network in front, in a small window |
| `d` `D` `n` `N` `v` | drive, network adapter, show virtual adapters |
| `c` | all cores with their last minutes |
| `← →` `h` | back in time (with shift: more), show that time in History |
| `x` `r` | end a process, restart a service (both ask first) |
| `g` `t` `l` | processes as groups, as a tree, as a list |
| `?` `q` | help, quit |

In History: `+ -` range, `[ ]` earlier and later, `a` all records, `c` choose dates, `enter` closer, `p` peak,
`e E` events, `o` only problems, `0` back to now. On Alerts, `space` switches a rule on or off.
Everything that looks like a button can be clicked.
