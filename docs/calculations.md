---
title: Calculations
description: What each number means, and how it is worked out
---

Most counters of a system only go up: CPU time since the start, bytes since the start. A rate is the
difference between two readings, divided by the time between them:

```text
rate = (counter now − counter before) / seconds between
```

So the first reading shows zero, because there is nothing to compare it with. The time comes from a
clock that does not jump when someone sets the time.

Sizes are in powers of 1024, also with the unit MB or GB.

## CPU

**The machine and each core**, 0 to 100%:

```text
CPU % = time not idle / all time × 100
```

On Linux, waiting for a disk counts as idle, and time that the host of a virtual machine took away
counts as busy. A core that is switched off keeps its number and shows 0%.

Linux also says both on their own, over all cores: **disk wait**, the time in which a core had
nothing to do but wait for a disk, and **steal**, the time that the host took away. The terminal shows
them from 1%.

On Windows, Task Manager can show another total, because it weighs each core by its clock speed.

**Clock speed**, not on macOS, is the mean of the cores that are switched on. On Linux it is from
`cpufreq/scaling_cur_freq` of each core, or from `/proc/cpuinfo` where there is no such file, as in
most virtual machines. On Windows it is the base speed times the counter `% Processor Performance`, as
in Task Manager. A processor changes it many times a second, so it is what it was at that
moment. It is only read while somebody watches, and is not kept in the history.

**A process**, in percent of one core. One that keeps three cores busy has 300%:

```text
CPU % = CPU time used / time between readings × 100
```

This differs from the CPU of the machine: on 16 cores, a process with 1600% fills all of it. Task Manager
shows the part of the whole machine instead, so 100% here are 6.25% there. The programs on the overview
of the terminal interface do the same, so that they add up to the number of the machine.

On a Linux machine with little to do, all processes together can show more than the machine. The kernel
measures the time of a process exactly, but that of the machine only by looking at each core up to a
thousand times per second. It misses programs that wake up for a moment. `top` and `htop` have the
same numbers. The more there is to do, the closer they get.

**Processes that come and go.** A compiler starts thousands of processes that live for less than a
second, between two readings. On Linux, the kernel adds what they used to their parent when they
end. Pocketop counts that for the parent, and takes out what it has already counted for a child it
saw:

```text
parent = own time + time of ended children − what was already counted for them
```

The same goes for bytes read and written.

**Load** is the average of 1, 5 and 15 minutes that Linux and macOS report. The history and the
alerts use that of 1 minute.

**Power**, only on Linux. The processor counts the energy that it uses, and only root and the agent may read
that:

```text
watts = energy used / time between readings
```

## Memory

**The machine:**

```text
used   = total − available
used % = used / total × 100
cache  = file cache + buffers + reclaimable slab − shared memory
free   = what holds nothing
```

Available is what programs could get without swapping. It includes the file cache, which the system
gives up when it is needed. So this is lower than tools that count the cache as used.

Cache is what the system keeps to be faster and gives back when a program needs the room. Pocketop
tells it on Linux only, and free on Linux and macOS. On Linux both come from `/proc/meminfo`. The
`buff/cache` of `free` includes shared memory, which cannot be given back, so it is a little more.

**Swap** on Windows is how much of the page files is in use, as `% Usage` of the counter `Paging File`
says. What programs have reserved can be much more: Task Manager calls that "committed".

**ZFS** keeps a cache of its own (the ARC), which Linux does not count as available. Pocketop counts
the part above its smallest size (`c_min`) as cache and not as used. `free` and `top` count it as
used. In an LXC container that has a `/proc/meminfo` of its own, the ARC is that of the host, so it is
left out.

**A process:** the part of it that is in memory now, with the libraries it shares with others.
Adding up all processes therefore gives more than the machine uses. On Windows, it is without what is
shared, as in the processes of Task Manager.

**A container:** what its control group uses, without file cache that was not used lately. `docker
stats` counts the same way.

## Disks

```text
used   = total − free for normal users
used % = used / total × 100
```

Linux file systems can keep some space for the administrator. That counts as used, because your
programs cannot have it. `df` leaves it out of the percentage, so it can show a little less.

- A disk that is mounted several times is listed once.
- The traffic is that of the partition. Btrfs can use several, and then it is their sum. ZFS counts what
  programs read and write in each dataset, also when it comes from memory.
- Network drives, images such as snaps, and file systems in memory are left out.
- A disk that was just attached starts at zero, although its counter has everything since the start.
- **Busy**, not on macOS, is the time in which the disk had at least one thing to do. On Linux it is from
  `/proc/diskstats`, as `iostat` shows it in `%util`. On Windows it is the time in which the volume was
  not idle. For Btrfs on several disks it is that of the
  busiest one. A fast disk can do much more than one thing at once, so 100% does not have to mean that
  it cannot do more.
- **Inodes**, only on Linux: a file system such as ext4 can name a fixed number of files, and is full
  when they are used up, even with space left. `used % = (all − free) / all × 100`. Btrfs and others
  have no fixed number, and show nothing.
- On Windows, the reads and writes of a process include the network and other programs. Windows does
  not count them apart.

### Disk health

Drives watch themselves (SMART). Pocketop repeats what they say, and judges nothing itself:

- **Failing:** a SATA drive says yes or no. An NVMe drive has a list of warnings, and any of them counts,
  except that it is too hot.
- **Worn:** how much of the life of an SSD is used, as its maker counts it. At 100% it has done what it
  was made for, and can go on for years. All NVMe drives tell it. For SATA there is no standard, so it
  is only there for drives from Intel and Samsung. Hard disks have none.
- **Hours in use**, and what went wrong: **data errors** of an NVMe drive, which it could not read back
  correctly, and **bad sectors** of a SATA drive.

A disk on LUKS, LVM, a RAID or Btrfs can be on several drives. It fails when one of them does, and then
the values are those of the drives that fail. Otherwise wear and hours are the highest of them, and
errors and bad sectors the sum.

| | What it takes |
|---|---|
| Linux | [UDisks2](https://storaged.org/doc/udisks2-api/latest/) must be running, and for NVMe drives it must be 2.10 or newer, which Debian 12 does not have. Most desktops have it, many servers do not: `sudo apt install udisks2` or `sudo dnf install udisks2` |
| Windows | Nothing for NVMe drives. SATA drives tell it if their driver passes the question on. Most USB cases and RAID cards do not |
| macOS | Not there |

UDisks2 reads the drives every ten minutes, and leaves those alone that sleep. Pocketop asks it for what it
has, as often. It never reads a drive itself, starts no test and does not start UDisks2, so it wakes no
drive and needs no more rights.

**Not known is not the same as well.** It says `not known` without UDisks2, for many USB cases and RAID
cards, in most virtual machines, for ZFS and Btrfs disks of which one drive says nothing, and before
UDisks2 has read the drive for the first time.

## Network

**The machine** counts physical interfaces only. What goes through a VPN, a bridge or a container also
goes through one of those, and would count twice. Inside a container, where no interface is
physical, all but loopback count.

**Addresses** are the IP addresses that the interface has now. The link-local ones of IPv6, which
start with `fe80`, are left out, because they only work on the cable that the interface is on.

**A process** counts the content that it sent or received over TCP and UDP, which includes QUIC. That
leaves out the headers of the packets and what had to be sent again, so the interface shows a few
percent more. Not counted for a process:

- Connections of the machine to itself. So with a proxy on the machine, the proxy has the traffic of the
  programs that use it
- Other protocols, such as ping
- What the kernel sends itself, such as the outside of a VPN tunnel
- On macOS, connections that began and ended between two readings, and what was sent between the last reading
  and the end of a connection

A process can also have much more than the interfaces show. What a program exchanges with a container on
the same machine never leaves the machine, so no physical interface sees it. When Docker passes a
port on, both `docker-proxy` and the program in the container have the bytes.

Up to 4096 pairs of process and address are kept apart between two readings. What does not fit still
counts for the process, only without the address. What a process used that came and went between two
readings is listed as `unknown`.

## GPU

Use, memory, temperature and power are what the driver reports. The percentage of memory is
`used / total × 100`. A card that sleeps, or whose driver does not answer within two seconds, has no
values, instead of zeros.

## Temperatures and fans

These are what the drivers report, under the names that `sensors` shows. When two have the same
name, such as those of two equal disks, the second temperature is called `name #2`, and the second fan
`name 2`. A sensor that gives no value, or belongs to a graphics card that sleeps, is left out
until it does.

Windows gives the sensors inside a processor only to drivers that run in its kernel, and Pocketop has
none. It reads two other sources, which need no administrator:

- **Thermal zones**, which the firmware of most laptops has around the processor. They are called
  `thermal zone` and the name from the firmware, such as `thermal zone TZ00`. The app and the page show
  the hottest one as the temperature of the processor, unless its name says that it is somewhere else. Many
  mainboards have a zone that always says the same because nothing measures there. So a zone is left out
  until its value has changed once, and `pocketop metrics`, which looks only for a second, rarely has one.
- **NVMe drives**, with their limit, under the same names as on Linux.

A PC whose firmware has no thermal zone shows no temperature of the processor.

For the sensors inside the processor, fans and the power of the processor, Pocketop can ask another program
that has such a driver: [LibreHardwareMonitor](install.md#sensors-on-windows). Its sensors get the names
that Linux has for them, such as `coretemp Package id 0`. Left out are its NVMe drives, because Windows already
tells them, and what is no measurement, such as limits and averages.

The Android app and the page in the browser show plain names instead, such as `SSD` for
`nvme Composite HFM512GD3JX013N`, and add the model when there are several. Alert rules and the
terminal keep the names of the drivers.

## Battery

Drivers report either energy and power, or charge and current:

```text
watts     = power, or current × voltage
time left = energy left / power             discharging
time left = (full − energy left) / power    charging
```

On Windows, percent and time left come from the system, and the watts from the driver of the battery. With several
batteries they are added up. On macOS, all of it is what the driver says, as in `ioreg -rc AppleSmartBattery`. We
have not tried that on a real MacBook yet, only with the text that one prints.

How worn it is comes from what it holds when it is full, and what it was built for:

```text
health = full now / full when new × 100     rounded, at most 100
```

A new battery often holds a little more than it was built for, which counts as 100. When a battery does
not tell one of the two, or says 0, there is no value. Charge cycles are what the battery counts, and 0
means that it does not. Both change over months, so they are read every 10 minutes. Windows shows
several batteries as one, so their capacities are added up, and there are no cycles.

## Between two recordings

The history gets one value every 10 seconds. While somebody watches, there are ten readings in that
time. Each one counts for the seconds it covers:

```text
average = sum of (value × seconds) / seconds
```

Amounts, such as CPU time and bytes of a process, are added up instead. So the history and the
alerts are the same, whether somebody watches or not.

## Averages over minutes and quarter hours

Each stored value has an average, a peak and the time it covers. To join several:

```text
average = sum of (average × time) / sum of time
peak    = largest peak
```

- Time in which nothing was recorded has no weight. A machine that was on for five minutes of a
  quarter hour has the average of those five.
- The peak is the highest **sample**, which is itself an average over 10 seconds. That is the dot above a
  bar in the charts.
- The peak memory of an app is the most that all its processes had together at one moment, not the
  sum of their single peaks.
- Values are stored with about six digits, and memory of processes in steps of 16 KB.

## A chart

A chart has a fixed number of points, and each one stands for an equal step of time:

```text
step = range / (points − 1), rounded up to a millisecond
```

The step decides which data is good enough:

| Step | Read from |
|---|---|
| Below 1 minute | Every sample |
| Below 15 minutes | 1-minute averages |
| Longer | 15-minute averages |

When the finer data has expired, the next level is used for that part. Steps start at round times,
so a chart that moves on does not flicker.

An average belongs to the step whose middle it covers. It can begin a few seconds before or after that
step, because readings do not start at a full minute.

## Totals

The totals of a range add up what every app, user, service, container or address used. An interval
that is only partly in the range counts by its share:

```text
total = sum of (amount × part of the interval that is in the range)
```

Memory is averaged over all the time that was recorded. An app that ran for half of it with 1 GB
has 512 MB.

`other` is what has no service or container, or was too small to be listed. One interval lists up to
512 processes, 256 apps and 100 addresses, chosen by their share of everything: CPU time, bytes and
memory together. The rest is added to `other`, so the totals stay complete.

## Alerts

```mermaid
stateDiagram-v2
  direction LR
  [*] --> Fine
  Fine --> Waiting: condition holds
  Waiting --> Fine: does not hold for a tenth of `for`,<br/>at most 5 minutes
  Waiting --> Firing: held for `for`
  Firing --> Fine: does not hold for as long as `for`,<br/>1 to 5 minutes
```

- The time a condition has held is added up from the time between readings. A gap that is longer than
  three intervals, and at least a minute, starts it over. So a longer standby never fires an alert.
- For processes, the rates since the last recording count, not those of the last second.
- A process or service that was not running when the agent started gets at least five minutes.
- A disk or sensor that is missing counts as gone after ten minutes.

**Trying again.** When a receiver does not answer, the wait doubles from 5 seconds up to 15 minutes,
and varies by a quarter in both directions:

```text
wait = min(5 s × 2^(failures − 1), 15 min) × (0.75 to 1.25)
```

If the receiver says how long to wait, that counts instead.

## The agent itself

`pocketop status` shows its CPU use as an average of about the last five minutes, in percent of one
core.

## Colors

Bars and graphs with a limit have the color that the [theme](tui.md#themes) gives their part of the
computer below 75%, yellow below 90% and red from there on. Numbers with a limit are plain text below 75%.
