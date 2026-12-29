---
title: Performance
description: What Pocketop costs next to other monitors, how we measured it, and where it is not the best
---

We measured Pocketop and seven well known monitors on one machine, under the same conditions, on
28 December 2026. Processor is the percentage of **one** core. Memory is what a tool holds itself.
Where nothing else is said, a number is the middle one of three runs.

A tool that runs only while you look at it is not the same as a service that keeps a history, so
they are in separate tables.

## In the background, with history

Each at its own interval:

| Tool | Processor | Memory | In the kernel | Reads every | Keeps by default |
|---|---|---|---|---|---|
| Pocketop | 0.012% | 1.9 MB | 5.8 MB | 10 s, processes 30 s | 1 year, single processes 14 days |
| Beszel, agent and hub | 0.012% | 24 MB | 1.2 MB | 60 s | 30 days, no processes |
| atop | 0.004% | 5.4 MB | 3.1 MB | 10 min | 28 days |
| Netdata | 2.7% | 131 MB | 13 MB | 1 s | 14 days by the second, up to 2 years by the hour |

**atop needs less processor time than Pocketop here, and Beszel about as much**, because they look
less often: atop once in ten minutes, Beszel once a minute. A tool that looks less often has less to
do and also sees less. So we also set them to the same interval:

| Both read everything every | Pocketop | The other tool |
|---|---|---|
| 10 s | 0.028%, 2.1 MB | atop 0.41%, 7.2 MB |
| 60 s | 0.005%, 1.8 MB | Beszel 0.012%, 24 MB |
| 10 min | 0.001%, 1.4 MB | atop 0.004%, 5.4 MB |

**In the kernel, Pocketop needs more than Beszel and atop.** More than half of it is the tables of its
network meter, which counts for each process and each address. They have a fixed size, also on a quiet
machine.

They do not record the same things. Netdata reads far more, every second, and draws it in a web page.
Beszel has no processes. atop at its default takes one look in ten minutes, so what happens in
between is only there as a sum.

These are the first 13 minutes of a service with an empty history. Its memory grows in the first
hours: the service that we use on the same machine held 3.7 MB after six and a half hours, with five
days of history and the app connected. After nine and a half hours it was 3.8 MB, the same as an hour
before. We did not let the other tools run that long.

## On the screen

A terminal of 160 by 48 characters with the list of processes, refreshed every second.

| Tool | Processor | Memory | In the kernel | At its own interval |
|---|---|---|---|---|
| Pocketop on its own | 0.30% | 1.1 MB | 1.1 MB | 1 s |
| Pocketop with its service, which records | 0.30% | 2.9 MB | 6.1 MB | 1 s |
| btop | 0.43% | 1.3 MB | 1.3 MB | 0.21% at 2 s |
| bottom | 0.83% | 2.1 MB | 1.1 MB | 1 s |
| htop | 1.3% | 1.9 MB | 3.0 MB | 0.94% at 1.5 s |
| atop | 2.7% | 6.4 MB | 3.2 MB | 0.28% at 10 s |
| Glances | 6.3% | 37 MB | 2.8 MB | 3.2% at 2 s |

**With its service, Pocketop needs more memory than btop, bottom and htop**, which keep no history:
9 MB with the part in the kernel, and they need 2.6 to 4.9 MB. The screens also do not show the same
things. The first screen of the Pocketop that was measured had no list of processes by default, and without it
Pocketop on its own needed 0.15% and 0.7 MB. The numbers above have the list on it, because every other
tool shows one. Newer versions have it there by default, with another layout that was not measured yet.

### Ready-made faces

The [faces](faces.md) are other screens for Pocketop. Each one, counted together with the
`pocketop api` that it starts, needs 0.41% to 0.52% of a core, 4.8 to 6.1 MB, and 3.4 MB in the kernel.
These were measured once, for 90 seconds each, and are not in the raw results.

## Both in one picture

![While it records, Pocketop is further left and further down than every other tool that looks as often](images/weight.svg)

While it records, Pocketop is lighter than each tool that looks as often. On the screen it is the
lightest one on its own. Together with its service it still needs the least processor time, but more
memory than btop, htop and bottom.

A dotted line is the same tool: looking more and more often, or with its service. Both axes grow by ten
times with each step, because Netdata and Pocketop would not fit into one picture otherwise. The memory
is what a tool holds itself, without the part in the kernel.

## The limits that every change has to keep

Every change is measured on GitHub's machines, and refused when the service needs more than 0.5% of a
core or 20 MB of private memory while nobody watches. There are fewer processes there, on Linux no
meter of network use per process, and it is the first minute after the start. The clocks there are
coarse, so single builds differ. These are the builds of 28 December since the version that we
compared, 17 on Linux and 14 on Windows:

| System | Processor, middle | Lowest and highest | Private memory |
|---|---|---|---|
| Linux | 0.03% | 0.00% to 0.05% | 1.4 to 1.5 MB |
| Windows | 0.16% | 0.00% to 0.23% | 14.4 to 15.5 MB |

We did not compare other tools on Windows, macOS or ARM.

## How we measured

- **Machine:** AMD Ryzen 5 3500, 6 cores, Arch Linux with kernel 7.3.6, about 230 processes, ordinary
  services and one database container running.
- **Versions:** Pocketop built from `main` at commit `3c7fa9e`. Release 0.1.0 is older and needs more
  than these numbers say. The others are releases: btop 1.4.8, htop 3.5.3, bottom 0.16.1,
  Glances 5.0.1, atop 2.13.0, Netdata 2.13.1, Beszel 0.21.2.
- **Containers:** each tool ran alone in containers of its own, one after the other, with the processes
  and the network of the machine. Processor time and memory are the counters that the Linux kernel
  keeps for a container, so programs that a tool starts are included.
- **Time:** a service ran for 3 minutes and was then measured for 10. A screen ran for 30 seconds and
  was then measured for 2 minutes. All tools took their turn before the next round began.
- **Repeated runs:** during the third round, other programs on the machine used about twice as much
  processor time as usual for some minutes. The runs of that time were made once more, and the
  disturbed ones do not count: htop, bottom and Glances at their own interval, and atop at 10 s and at
  1 s. They are still in the raw results, marked as `disturbed`. With them in place of their
  repeats, three numbers in the tables would change: htop to 0.93% and Glances to 3.3%, both at their
  own interval, and the memory of atop on the screen to 6.9 MB.
- **Pocketop with everything every 10 s** was measured after all others, also three times.
- **Memory** is anonymous and shared memory, and what went to swap. Program files are left out, because
  who is charged for a file in memory depends on who read it first. "In the kernel" is what the kernel
  holds on behalf of the tool, such as the tables of a network meter.
- **Rights:** the screens and atop ran as root in a container that may also read the processes and
  files of others. The Pocketop service, also when it ran together with its screen, had only what
  `pocketop install` gives it, and the bus of the system to read the services.
- **What the others could not do:** in containers, not every tool does all that it can. Netdata did not
  get the root folder, the logs, the bus, `SYS_ADMIN` or Docker's socket, which its documentation
  offers, and Netdata Cloud was not connected. Beszel did not get Docker's socket or the bus, so it
  watched no containers and no services. atop ran without process accounting, so it missed processes
  that ended between two looks. All of this makes their numbers lower, not higher. Pocketop did not
  get Docker's socket either.

Not counted, for any tool, is what other programs do because of it, and whatever draws the terminal.
Two of these concern Pocketop most. Its network meter puts small programs into the kernel, and their
time is charged to the program that sends or receives. And systemd and the bus spend about 0.005% of a
core more to tell it about the services.

A single machine is not every machine. Run it on yours. It needs a Linux system with systemd and cgroup
v2, Docker that runs as root, Node.js 20 or newer, a `pocketop` binary, and the ports 8090, 19999 and
45876 free:

```sh
node scripts/compare/measure.mjs /path/to/pocketop --rounds 3 --out results.json
```

Measuring takes about seven hours, and btop, htop and atop come in the newest version that Arch Linux
has. The script and
[our raw results](https://github.com/pixelactstudio/pocketop/blob/main/scripts/compare/results-2026-12-28.json)
are in the repository, and `chart.mjs` next to them draws the picture above. In the results we joined
the repeated runs by hand, and added the commit and the marks.
What each tool can and cannot do, with a source for every cell, is in
[the feature comparison](https://github.com/pixelactstudio/pocketop/blob/main/research/alternatives.md).

## Half a block on the home page

The table on the [home page](https://pocketop.damnlabs.com) shows half a block where a tool does a part
of something:

| | Tool | What it does |
|---|---|---|
| What ran last Tuesday | Netdata | groups of processes, not each one |
| Network use of each program | atop | only with the extra module netatop |
| | Glances | each container |
| | Beszel | each container |
| | Netdata | each service and container |
| Where each one connects | Netdata | connections of this moment, after signing in to Netdata Cloud |
| Alerts that reach you | Glances | runs a command that you write |
| An Android app | Netdata | on a paid plan, and for the iPhone, too |

htop and bottom are not on the home page. They need more processor time and memory than btop. Of the
things in its table, they only show the machine live, except that htop can list the connections of a
process with lsof.

## What others have that Pocketop does not

| Feature | Who has it |
|---|---|
| A web page | Glances, Netdata, Beszel |
| An iPhone app | Netdata, on a paid plan |
| Other machines on the desktop | Glances, Netdata, Beszel |
| An HTTP API | Glances, Netdata, Beszel |
| Disk health (SMART) | Glances, Netdata, Beszel |
| Intel graphics on Linux | btop, bottom, Glances, Netdata, Beszel |
| FreeBSD | btop, htop, bottom (not officially), Glances, Netdata, Beszel |
| Container logs | Beszel |

The list is not complete. The [feature comparison](https://github.com/pixelactstudio/pocketop/blob/main/research/alternatives.md)
has more.
