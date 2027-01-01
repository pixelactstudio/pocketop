---
title: How it works
description: The parts of Pocketop, and what happens between them
---

## The parts

There is one program. Depending on how it is started, it is the interface, the agent, the helper or the
server of the [page in the browser](web.md).

```mermaid
flowchart TB
  os[Your machine] --> collector
  subgraph agent [Agent]
    collector[Collector] --> recorder[Recorder] --> history[(History)]
    collector --> engine[Alert rules] --> notifier[Notifier]
    history -->|past| server[Clients]
    collector -->|live| server
  end
  server <-->|local socket| tui[Interface]
  tui <-->|JSON lines| face[Your own face]
  tui <-->|JSON lines| web[pocketop web]
  server <-->|TLS| app[Android app, or pocketop web<br/>of another computer]
  notifier --> receivers[ntfy, email<br/>and others]
```

- The **agent** is a service with its own account and few rights. It reads the machine, keeps the
  history, follows the alert rules and answers the clients.
- The **interface** asks the agent. When there is none, it reads the machine itself, with the same
  code, and only history, alerts and network use per process are missing. It switches over when the
  agent comes or goes.
- A **[face](faces.md)** can take the place of the interface. It is any program, and gets the
  same data and actions from `pocketop api`, which is the interface without its screen.
- **`pocketop web`** serves the page to the browser. For its own computer it runs `pocketop api`, so it
  knows what a face knows, and acts as you. To another machine it connects as the Android app does, or it runs
  `pocketop api` there [over SSH](web.md#over-ssh).
- The **helper** has full rights, does only two things, and is only there if you
  [install it](security.md#the-helper).

[Network and ports](network.md) shows the same parts from the side of the network, and [Linux, Windows and
macOS](platforms.md) what is different on each system.

## When you type `pocketop`

```mermaid
flowchart LR
  start([pocketop]) -->|face = default| builtin[Built-in interface]
  start -->|another name| yours[Your face]
  yours -.->|cannot start| builtin
  yours <-->|JSON lines| api[pocketop api]
  builtin <--> source[Agent, or the<br/>machine without one]
  api <--> source
```

- On Linux and macOS, `pocketop` turns into the face, so nothing of it stays in memory. On Windows it
  waits for the face and passes on how it ended.
- Built-in interface and `pocketop api` share the code that finds the agent, collects without it, and
  switches over. So a face knows as much as the built-in interface, always.
- Ending a process, restarting a service, the log, a close look at a process and names of addresses are done
  by the interface or `pocketop api` itself, with your rights. The agent is not involved, and refuses all of
  them but names, because it may see more than you.
- A paired device has no other way than the agent. It gets these from there, as far as its
  [rights](security.md) go, and the helper does what needs full rights.

[The service](service.md) describes the agent from the outside, and [Build a face](build-a-face.md)
the other side.

## Inside the agent

Each job has its own thread, so none of them can hold up another:

| Thread | Does |
|---|---|
| Collector | Reads the machine, adds up what was used, and follows the alert rules |
| History | Owns the database. New records go before queries |
| Notifier | Sends messages. Each one goes out on a thread of its own, one at a time per receiver |
| Clients | Serves the interface and paired devices |

For paired devices, the agent also reads the log, looks closely at one process and asks for names of
addresses. That can take seconds. Each such answer gets a thread for as long as it takes, and is given up
when the client leaves. A name cannot be given up, so each device gets only a few at a time.

A disk or server that hangs would stop the collector, because asking for free space can take
forever. So another thread asks, and gets two seconds. After that, the collector goes on with the
last size it knows.

## Idle and live

Most of the time nobody is watching, and the agent should cost next to nothing. So there are two
speeds:

```mermaid
sequenceDiagram
  participant T as Interface
  participant A as Agent
  participant M as Machine
  loop every 10 s, idle
    A->>M: read CPU, memory, disks, network, sensors
  end
  loop every 30 s, idle
    A->>M: read processes, services, ports
  end
  T->>A: watch CPU and memory
  A->>M: read them now
  A->>T: everything the screen needs
  loop every second, live
    A->>M: read CPU and memory
    A->>T: only what changed
  end
  T->>A: leave
  Note over A: idle again
```

- A client says what its current screen shows, and only that is read more often. The process list is
  the expensive part. The overview of the app only shows the busiest programs, so the processes are read every 3
  seconds for it, and not with each reading.
- Several clients share one reading.
- The counter for the power of the processor starts over after a few minutes of heavy work. When
  `system` is longer than a minute, the agent looks at this counter once a minute.
- Readings that are due within 100 ms of each other become one. Two readings are never closer than
  200 ms, because CPU usage over less time is noise.
- The history gets the same averages, whether somebody watches or not:
  see [Calculations](calculations.md#between-two-recordings).

The limits while idle are 0.5% of one core and 20 MB of memory. Every change to the code is measured
against them. `pocketop status` shows what your agent uses, including program code in memory, which the
limit [does not count](service.md#what-it-costs).

## From a reading to the disk

```mermaid
flowchart TD
  read[Read the machine] --> add[Add up since the last recording]
  add --> sample[Metrics: 10 s<br/>Processes: 30 s]
  sample --> memory[Wait in memory]
  memory -->|every minute| db[(Raw rows)]
  db -->|quarter hour is over| minute[(1-minute averages)]
  db -->|quarter hour is over| quarter[(15-minute averages)]
  add --> rules{Rule holds<br/>long enough?}
  rules -->|yes| message[Message and event]
```

[History](history.md) describes the database, and [Alerts](alerts.md#when-messages-are-sent) when a
message is sent.

## Where the numbers come from

| | Linux | Windows |
|---|---|---|
| CPU, memory | `/proc/stat`, `/proc/meminfo` | System counters |
| Processes | A list that a small program writes in the kernel, and `/proc/<pid>` | Process list |
| Disks | `/proc/mounts`, `/proc/diskstats`, `statvfs` | Volumes and their counters |
| Health of disks | What UDisks2 has, over the system bus. Without UDisks2 it is not known | The health log of NVMe drives, and the SMART data of SATA drives |
| Network | Counters of all interfaces, over netlink | Counters of each interface |
| Network per process | eBPF programs in the kernel | Events of `Microsoft-Windows-Kernel-Network` |
| How programs end | An eBPF program in the kernel | Only crashes, from the event log |
| NVIDIA | NVML | System counters, and NVML for temperature and power |
| AMD | `/sys/bus/pci/drivers/amdgpu` | System counters |
| Services | systemd, over the system bus. Without a bus, `systemctl` | Service control manager |
| Containers | Docker or Podman socket, and control groups | Docker, also for their CPU and memory |
| Open ports | The kernel's list of sockets, over netlink, and the open files of each process | System tables |
| Battery | `/sys/class/power_supply` | `GetSystemPowerStatus`, and `IOCTL_BATTERY_QUERY_STATUS` for the watts |
| Wear of the battery, every 10 minutes | `/sys/class/power_supply` | `IOCTL_BATTERY_QUERY_INFORMATION` |
| Temperatures | `/sys/class/hwmon` | The counter `Thermal Zone Information`, NVMe drives themselves, and LibreHardwareMonitor if [you allow it](install.md#sensors-on-windows) |
| Fans | `/sys/class/hwmon` | LibreHardwareMonitor |
| Power of the processor | Energy counters in `/sys/class/powercap` | |
| Graphics memory per program | NVML, only for cards from NVIDIA | NVML, if the driver tells it |
| Logs | The journal | The event log |

On macOS, most numbers come from the same functions of the system that its Activity Monitor uses. Open ports and
connections are the lists `net.inet.tcp.pcblist_n` and `net.inet.udp.pcblist_n` of the kernel, as in `netstat`.
Services are what `launchctl print` lists for the system, and for your user while you are logged in at the desktop.
The jobs of Apple, whose names begin with `com.apple.`, are left out: there are more than four hundred, and most of
them run for a moment when something needs them. One that is not running and whose last run ended with an error
counts as failed. The battery is the entry `AppleSmartBattery` of
`ioreg`. Network use per process is from `nettop`, which comes with the system. The agent starts it for a
moment at each reading.

The log of a Mac is from `log show`, which only administrators may use. It reads forwards only, and a Mac writes
thousands of lines a minute, so the agent looks at the last ten seconds first and then further and further back. With
a service, that can take long, and then there are only the lines that were found in time. What Apple calls an error is
a warning here, because there are many of them every minute, and a fault is critical. Lines are not counted by minute.

Some work is left out on purpose:

- On Linux, the files that are read again and again stay open, because the way to a file costs more than
  what is in it. Lists such as those of mounts and sensors are only read again when they have changed.
- systemd says which service has changed, and only that one is read again. All of them are read every ten
  minutes, because it does not say everything.
- On Linux, all processes come [in one go](#all-processes-in-one-go). When one has not run since the last
  time, none of its files are read.
- Who opened a UDP port only to send something is only looked up while a screen shows it. Those ports come
  and go, and are not recorded.
- The health of disks is asked for every ten minutes, by a thread of its own that ends after the answer. A
  drive that fails can make it wait for long, and nothing else waits for it.
- A sleeping GPU is not asked, because that would wake it and drain the battery.
- While no screen shows disks, how full they are is read every third time, and the owner of a port that was
  known before is checked every fourth time.
- News about network cards that change nothing are ignored, such as a router that confirms an address.
- Which program uses the memory of a graphics card is only read while a screen shows it. For AMD, that
  is only in a file for every open file of every process, which would cost more than all the rest.

## All processes in one go

Linux shows each process as a folder with files. A tool that wants to know what all of them do has to open,
read and close several files for each, and the kernel writes numbers as text only for the tool to turn them
back into numbers.

The agent has the right to run small eBPF programs in the kernel, so it asks differently. One of them goes
through all threads, adds nothing and changes nothing, and writes for each process: CPU time, bytes from and
to disks, parent, start and name. The agent gets everything with one read, as numbers. It works that out for
the running kernel from the kernel's own description of its data types.

Without that right, such as in the interface without an agent, or on a kernel that does not allow it, the
same numbers come from the files in `/proc`. Then a cheap system call asks for the CPU time of each process,
and only the files of those that have run are read.

## How programs end

Between two looks at the processes, one can end without anybody seeing how. So on Linux 5.11 or newer, a third small
eBPF program runs in the kernel whenever a process ends. It keeps two things:

- **When a process ended that the agent knew**, so that the history has the exact time. Those that came and went
  between two looks are not kept. That is why a large build with thousands of short processes costs almost
  nothing: about half a microsecond for each.
- **Which program crashed**, also when it ran only for a moment, with the signal, the time, the service and the
  container.

A crash is an end by one of the signals that mean an error in the program: `SIGSEGV`, `SIGABRT`, `SIGBUS`, `SIGILL`,
`SIGFPE`, `SIGSYS` or `SIGTRAP`. When the kernel ends a program with `SIGKILL` because memory ran out, on the whole
machine or in its container, that is an event of its own. A program that ends by itself, even with an error, or that
somebody stops or kills, is none.

A program that crashes all the time does not fill the list. Crashes between two looks at the processes are one event
with their number. After five such events, there is only one about every hour, which says how often it was. Other
programs still get theirs.

Good to know:

- When the system writes a core dump, the process ends only after that. The time is then up to some seconds after the
  error.
- The kernel keeps 15 bytes of a name. The agent knows the rest if it has seen the process before, and since
  Linux 6.16 for all but scripts.
- The service and the container are only known with cgroup v2, which all current distributions use.
- Without the rights for eBPF, all else works as before, only without these events and exact times.

On Windows, the agent reads its event log instead: the events `1000` of `Application Error` and `1002` of
`Application Hang`, which Windows writes for each program that crashed, or that was closed because it did not answer.
The event says what the program did, and nothing about its service. The exact end of other programs is not known there.
Windows ends no program because memory ran out. It refuses to give more, and the program can crash from that.

On macOS, the agent looks for new crash reports in `Library/Logs/DiagnosticReports`, in your home folder and in `/`.
The system writes them some seconds after the crash. Those in `/` are about programs of the system, and only
administrators may read them. Programs that hang, or that the system ends because memory ran out, are not listed.

## Network use per process

The network interface only knows totals. To know who sent what, small eBPF programs in the Linux
kernel run whenever a process sends or receives over TCP or UDP, and add the bytes to a table by
process and remote address.

```mermaid
flowchart TB
  process[Process sends or receives] --> program[eBPF program in the kernel]
  program -->|adds bytes| table[(Table in use)]
  table -->|at each reading| meter[Agent]
  meter -.->|swaps in| spare[(Empty table)]
```

The agent swaps the full table for an empty one at each reading, so no byte is lost or counted
twice. At the start it sends itself a little data and checks that all of it was counted. If not, it
says so in `pocketop status`, instead of showing wrong numbers.

Windows reports each transfer as an event, and the agent adds them up.

## When something goes wrong

| What | Then |
|---|---|
| The machine sleeps | The gap is in the history as an event. It counts for no average and no alert |
| The clock jumps | Lengths of time come from a clock that never jumps |
| The config file is broken | The old settings stay, and `pocketop status` says why |
| The disk is full or slow | Records wait in memory, up to 4 MB. Then the oldest are dropped |
| The database is damaged | It is kept with `.damaged` at the end of its name, and a new one is started |
| A receiver does not answer | Messages wait on disk and are tried again for a day |
| The agent hangs or dies | The [heartbeat](alerts.md#heartbeat) stops, and another service can tell you |

## The code

| Path in `apps/agent/crates` | |
|---|---|
| `core` | Reads the machine, and has the types that all parts share |
| `traffic` | Network use per process |
| `bpf` | What it takes to run a program in the Linux kernel |
| `telemetry` | What is collected, and crash reports without private things |
| `daemon` | The agent: when to read, what to add up, who gets it |
| `store` | The history |
| `alerts` | Conditions, rules and receivers |
| `remote` | Devices that connect, and the helper |
| `ipc` | The local socket |
| `config` | The config file |
| `tui` | The interface |
| `cli` | Commands, and the installers |
