---
title: Performance
description: What Pocketop costs next to other monitors, how we measured it, and where it is not the best
---

We measured Pocketop and seven well known monitors on one machine, under the same conditions, on
28 December 2026. Processor is the percentage of **one** core. Memory is what a tool holds itself.
Each number is the average of two runs, which were close to each other.

A tool that runs only while you look at it is not the same as a service that keeps a history, so
they are in separate tables.

## In the background, with history

| Tool | Processor | Memory | In the kernel | Reads every | Keeps by default |
|---|---|---|---|---|---|
| Pocketop | 0.065% | 2.2 MB | 5.8 MB | 10 s, processes 30 s | 1 year, single processes 14 days |
| Netdata | 2.7% | 128 MB | 13 MB | 1 s | 14 days by the second, up to 2 years by the hour |
| Beszel, agent and hub | 0.012% | 23 MB | 1.2 MB | 60 s | 30 days, no processes |
| atop, as installed | 0.004% | 5.0 MB | 3.0 MB | 10 min | 28 days |
| atop, set to 10 s | 0.29% | 6.9 MB | 3.1 MB | 10 s | 28 days |

They do not record the same things. Netdata reads far more, every second, and draws it in a web page.
Beszel has no processes. atop at its default takes one look in ten minutes, so what happens in
between is only there as a sum.

## On the screen

A terminal of 160 by 48 characters with the list of processes, refreshed every second.

| Tool | Processor | Memory | At its own interval |
|---|---|---|---|
| btop | 0.41% | 1.3 MB | 0.21% at 2 s |
| Pocketop on its own | 0.48% | 2.5 MB | 1 s |
| Pocketop with its service, which records | 0.56% | 4.4 MB | 1 s |
| bottom | 0.85% | 2.1 MB | 1 s |
| htop | 0.98% | 1.8 MB | 0.86% at 1.5 s |
| atop | 2.7% | 6.3 MB | 0.26% at 10 s |
| Glances | 6.1% | 39 MB | 3.3% at 2 s |

**btop needs less than Pocketop here**, in processor time and in memory. The screens also do not show
the same things. Pocketop's first screen has no list of processes, and without it Pocketop needs
0.31% and 1.5 MB. The numbers above have the list on it, because every other tool shows one.

### Ready-made faces

The [faces](faces.md) are other screens for Pocketop. Each one, on its own and together with the
`pocketop api` that it starts, needs 0.63% to 0.91% of a core and 6 to 10 MB. These were measured
once, for 90 seconds each.

## The limits that every change has to keep

Every change is measured on GitHub's machines, and refused when the service needs more than 0.5% of a
core or 20 MB of private memory while nobody watches. There are fewer processes there, and no meter of
network use per process. At the time of this comparison it showed:

| System | Processor | Private memory |
|---|---|---|
| Linux | 0.033% | 1.5 MB |
| Windows | 0.13% | 14.6 MB |

We did not compare other tools on Windows, macOS or ARM.

## How we measured

- **Machine:** AMD Ryzen 5 3500, 6 cores, Arch Linux with kernel 7.3.6, about 220 processes, ordinary
  services and one database container running.
- **Versions:** Pocketop built from `main` (after release 0.1.0, at commit `36b0cb8`), btop 1.4.8,
  htop 3.5.3, bottom 0.16.1, Glances 5.0.1, atop 2.13.0, Netdata 2.13.1, Beszel 0.21.2.
- **Containers:** each tool ran alone in containers of its own, one after the other, with the processes
  and the network of the machine. Processor time and memory are the counters that the Linux kernel
  keeps for a container, so programs that a tool starts are included.
- **Time:** a service ran for 3 minutes and was then measured for 10. A screen ran for 30 seconds and
  was then measured for 2 minutes.
- **Memory** is anonymous and shared memory, and what went to swap. Program files are left out, because
  who is charged for a file in memory depends on who read it first. "In the kernel" is what the kernel
  holds on behalf of the tool, such as the tables of a network meter.
- **Rights:** every screen and atop got the same rights to read the processes of others. The Pocketop
  service got what `pocketop install` gives it. Netdata ran as its documentation says, without access
  to the files of the host and without Docker's socket. Netdata Cloud was not connected.

Not counted, for any tool, is what other programs do because of it: the programs that a network meter
puts into the kernel, and whatever draws the terminal. For Pocketop, systemd and the bus daemon spend
about 0.003% of a core more to tell it about the services.

A single machine is not every machine. Run it on yours, with a `pocketop` binary, Docker and Node.js:

```sh
node scripts/compare/measure.mjs /path/to/pocketop --out results.json
```

It takes about three hours. The script and
[our raw results](https://github.com/pixelactstudio/pocketop/blob/main/scripts/compare/results-2026-12-28.json)
are in the repository. What each tool can and cannot do, with a source for every cell, is in
[the feature comparison](https://github.com/pixelactstudio/pocketop/blob/main/research/alternatives.md).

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
