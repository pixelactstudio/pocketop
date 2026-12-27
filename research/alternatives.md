# Pocketop and its alternatives

A feature comparison, to build the comparison section of the website from. It was written on
2026-12-27.

## What was compared

| Tool | Version checked | Released | Kind |
|---|---|---|---|
| Pocketop (this repository) | `main` on 2026-12-27; latest release 0.1.0 | 0.1.0: 2026-12-24 | Terminal monitor with a background service and an Android app |
| [btop](https://github.com/aristocratos/btop) | 1.4.8 | 2026-10-25 | Terminal monitor |
| [htop](https://github.com/htop-dev/htop) | 3.5.3 | 2026-08-16 | Terminal process viewer |
| [bottom](https://github.com/ClementTsang/bottom) | 0.16.1 | 2026-12-25 | Terminal monitor |
| [Glances](https://github.com/nicolargo/glances) | 5.0.1 | 2026-12-24 | Terminal and web monitor |
| [Netdata](https://github.com/netdata/netdata) | 2.13.1 | 2026-12-17 | Monitoring agent with a web page |
| [Beszel](https://github.com/henrygd/beszel) | 0.21.2 | 2026-11-12 | Web hub with an agent on each server |
| [atop](https://github.com/Atoptool/atop) | 2.13.0 | 2026-07-19 | Terminal monitor that records to files (Linux) |

atop is here because it is the other well-known tool that can show what ran at a past moment.

## How it was checked

- For the alternatives: the README, official documentation, manual page and source code at the
  release tag above. For Pocketop: the code and documentation of `main`
  on that day, with the small gaps below already closed.
- Nothing was installed or run. These are claims from documents and source, not from testing.
- **yes**, **no**, **partly** (with a few words) or **unknown**. **no** means that the feature was
  not found in the documentation or the source of that version. It is weaker evidence than a
  **yes**, and a tool can have the feature through a plugin or a script that was not looked at.
- **n/a**: the question does not apply to this kind of tool.
- **†** marks what is on Pocketop's `main` branch but not in release 0.1.0. The Android app of
  0.1.0 is an earlier and much smaller one.
- The Netdata column is the free agent. Where Netdata Cloud is needed, the cell says so. "Free
  plans" means both a page with no sign-in and the free Community plan of Netdata Cloud.
- Footnotes name the source of each cell. Pocketop's sources are paths in this repository.

Before publishing: check the versions again, and check again the rows that are about to change in
Pocketop, such as the † marks and whether it sends usage data.

## Comparison

### Processor and memory

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| Usage of each core | yes[^p-over] | yes[^bt-readme] | yes[^ht-man] | yes[^bm-readme] | yes[^gl-cpu] | yes[^nd-stat] | yes[^bz-sys] | yes[^at-man] |
| Clock frequency | yes†, Linux[^p-types] | yes[^bt-cfg] | yes (option)[^ht-opt] | no[^bm-src] | yes[^gl-quick] | yes[^nd-stat] | no[^bz-sys] | yes[^at-man] |
| Load average | yes, not on Windows[^p-types] | yes[^bt-col] | yes[^ht-man] | yes[^bm-cpu] | yes[^gl-load] | yes[^nd-procp] | yes[^bz-sys] | yes[^at-man] |
| Processor power (watts) | yes†, Linux[^p-power][^p-types] | yes, Linux; needs extra rights[^bt-readme] | no[^ht-src] | no[^bm-src] | no[^gl-src] | yes[^nd-rapl] | no[^bz-sys] | no[^at-man] |
| CPU time by kind (I/O wait, steal) | partly†: disk wait and steal, Linux[^p-calc] | yes, as graph fields[^bt-cfg] | yes[^ht-man] | no[^bm-stat] | yes[^gl-cpu] | yes[^nd-stat] | yes[^bz-sys] | yes[^at-man] |
| Pressure stall information (PSI) | no[^p-src] | no[^bt-src] | yes[^ht-plat] | no[^bm-src] | no[^gl-src] | yes[^nd-procp] | no[^bz-src] | yes[^at-man] |
| Memory: cache, buffers, free | yes†: used, cache with buffers, free; no cache outside Linux[^p-calc] | partly: used, available, cached, free[^bt-col] | yes[^ht-lin] | yes, cache is an option[^bm-mem] | yes[^gl-mem] | yes[^nd-procp] | partly: used, cache and buffers[^bz-mem] | yes[^at-man] |
| Swap | yes[^p-types] | yes[^bt-col] | yes[^ht-man] | yes[^bm-mem] | yes[^gl-mem] | yes[^nd-procp] | yes[^bz-sys] | yes[^at-man] |
| zram | no[^p-src] | no[^bt-src] | yes[^ht-plat] | yes, option[^bm-mem] | no[^gl-src] | yes[^nd-procp] | no[^bz-src] | no[^at-src] |
| ZFS ARC shown apart | partly†: counted as cache and not as used, no line of its own[^p-calc] | yes[^bt-cfg] | yes[^ht-plat] | yes[^bm-opts] | yes[^gl-mem] | yes[^nd-procp] | yes[^bz-sys] | yes[^at-man] |

### Disks

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| Space used per filesystem | yes[^p-disks] | yes[^bt-cfg] | no[^ht-src] | yes[^bm-disk] | yes[^gl-fs] | yes[^nd-space] | yes[^bz-sys] | no[^at-man] |
| Read and write rate | yes; ZFS on Linux†[^p-disks] | yes[^bt-cfg] | yes, all disks together[^ht-disk] | yes[^bm-disk] | yes[^gl-disk] | yes[^nd-procp] | yes[^bz-sys] | yes[^at-man] |
| Busy time of a disk | yes†, Linux[^p-disks] | yes[^bt-cfg] | yes, all disks together[^ht-disk] | no[^bm-src] | partly: latency, no busy share[^gl-disk] | yes[^nd-procp] | yes[^bz-sys] | yes[^at-man] |
| Operations per second | no[^p-types] | no[^bt-src] | no[^ht-disk] | no[^bm-disk] | yes[^gl-disk] | yes[^nd-procp] | no[^bz-sys] | yes[^at-man] |
| SMART disk health | no[^p-src] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes, off by default, needs root[^gl-smart] | yes[^nd-smart] | yes[^bz-readme] | no[^at-src] |
| Inodes | yes†, Linux, with alerts; the terminal shows them above 80%[^p-disks][^p-tui] | no[^bt-src] | no[^ht-src] | no[^bm-disk] | no[^gl-src] | yes[^nd-space] | no[^bz-src] | no[^at-man] |
| Health of RAID or ZFS pools | no[^p-src] | no[^bt-src] | no[^ht-src] | no[^bm-src] | partly: software RAID, off by default[^gl-raid] | yes[^nd-procp][^nd-zfspool] | yes[^bz-readme] | no[^at-man] |

### Network

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| Live rate of each interface | yes†[^p-over][^p-mobile] | yes, one at a time[^bt-keys] | no, all together[^ht-net] | no, all together[^bm-net] | yes[^gl-net] | yes[^nd-procp] | yes[^bz-sys] | yes[^at-man] |
| Packet and error counts | no[^p-types] | no[^bt-src] | partly: packets, no errors[^ht-net] | partly: packets as an option, no errors[^bm-opts] | partly: errors raise alerts[^gl-net] | yes[^nd-procp] | no[^bz-sys] | yes[^at-man] |
| Network use of each process | yes: Linux 5.11 or newer, Windows[^p-readme] | no[^bt-src] | no[^ht-man] | no[^bm-proc] | no[^gl-ps] | partly: per service and container, with its eBPF plugin[^nd-ebpf][^nd-cg] | no, per container[^bz-sys] | partly: needs the netatop module or netatop-bpf[^at-man] |
| Records which remote addresses a program exchanged data with, and how much | yes[^p-hist] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no[^gl-src] | no, shows live connections[^nd-conn] | no[^bz-sys] | no[^at-man] |
| List of open connections | partly: per process[^p-det] | no[^bt-src] | partly: per process, through lsof[^ht-man] | no[^bm-src] | partly: counts by state, off by default[^gl-conn] | yes, needs Netdata Cloud sign-in[^nd-conn][^nd-limits] | no[^bz-sys] | no[^at-man] |
| Listening ports | yes[^p-tui] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no[^gl-conn] | yes, needs Netdata Cloud sign-in[^nd-conn][^nd-limits] | no[^bz-sys] | no[^at-man] |
| Wi-Fi signal | no[^p-types] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes, Linux[^gl-wifi] | yes[^nd-procp] | yes[^bz-sys] | no[^at-src] |
| IP addresses of the machine | yes†, of each interface; not the public one[^p-types] | partly: of the shown interface[^bt-draw] | no[^ht-src] | no[^bm-src] | yes; public address is opt-in[^gl-ip] | unknown | no[^bz-sys] | no[^at-man] |
| Checks of other hosts (ping, port, web address) | no[^p-src] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes[^gl-ports] | yes[^nd-readme] | yes[^bz-readme] | no[^at-man] |

### GPU, sensors and battery

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| GPU usage | yes: NVIDIA and AMD on Linux, all vendors on Windows[^p-readme] | yes: NVIDIA, AMD, Intel; not NVIDIA or AMD in static builds[^bt-readme] | partly: drivers that report DRM fdinfo[^ht-gpu] | yes: NVIDIA, AMD, Intel[^bm-gpu] | yes: NVIDIA, AMD, Intel, ARM[^gl-gpu] | yes: NVIDIA, AMD, Intel[^nd-nvidia][^nd-amd][^nd-intel] | yes: NVIDIA, AMD, Intel[^bz-readme] | partly: NVIDIA, with its atopgpud daemon[^at-man] |
| GPU memory | yes[^p-readme] | yes, not for Intel[^bt-readme] | no[^ht-gpu] | yes[^bm-mem] | yes[^gl-gpu] | yes[^nd-amd][^nd-nvidia] | yes[^bz-sys] | yes, NVIDIA[^at-man] |
| GPU temperature and power | yes: NVIDIA; AMD on Linux[^p-readme] | yes[^bt-readme] | no[^ht-gpu] | partly: temperature only[^bm-temp] | partly: temperature, no power[^gl-gpu] | yes[^nd-nvidia][^nd-sens] | yes[^bz-sys] | no[^at-man] |
| GPU use per process | partly†: NVIDIA memory[^p-gpu][^p-tui] | no[^bt-src] | yes[^ht-man] | yes[^bm-proc] | no[^gl-ps] | unknown | no[^bz-sys] | yes, NVIDIA, with atopgpud[^at-man] |
| Temperature sensors | yes[^p-types] | partly: CPU and GPU only[^bt-col] | partly: CPU only[^ht-man] | yes[^bm-temp] | yes[^gl-sens] | yes[^nd-sens] | yes[^bz-readme] | no[^at-src] |
| Fan speeds | yes†, Linux[^p-metric][^p-tui] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes[^gl-sens] | yes[^nd-sens] | yes[^bz-readme] | no[^at-src] |
| Voltages | no[^p-types] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no[^gl-sens] | yes[^nd-sens] | no[^bz-sys] | no[^at-src] |
| Battery | yes: Linux, Windows[^p-readme] | yes[^bt-cfg] | yes[^ht-bat] | yes[^bm-bat] | yes[^gl-sens] | yes[^nd-procp] | yes[^bz-readme] | no[^at-src] |

### Processes

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| List of processes | yes[^p-tui] | yes[^bt-keys] | yes[^ht-man] | yes[^bm-proc] | yes[^gl-ps] | yes, needs Netdata Cloud sign-in[^nd-proc][^nd-limits] | no[^bz-readme][^bz-sys] | yes[^at-man] |
| Tree view | yes[^p-tui] | yes[^bt-keys] | yes[^ht-man] | yes[^bm-proc] | no[^gl-cmds] | no[^nd-proc] | no[^bz-readme] | partly: tree of control groups[^at-man] |
| Text filter | yes[^p-table] | yes[^bt-keys] | yes[^ht-man] | yes[^bm-proc] | yes[^gl-ps] | yes[^nd-proc] | no[^bz-readme] | yes[^at-man] |
| Regular expressions in the filter | no[^p-table] | yes[^bt-keys] | no[^ht-man] | yes[^bm-proc] | yes[^gl-ps] | unknown | no[^bz-readme] | yes[^at-man] |
| Choose the columns | yes[^p-tui] | partly: a few display options[^bt-cfg] | yes, and their order[^ht-man] | yes[^bm-proc] | partly: some can be hidden[^gl-ps] | unknown | no[^bz-readme] | yes, a line defined in its config file[^at-man] |
| Group the processes of one program | partly: totals in the history; Android app†[^p-tui][^p-mobile] | no[^bt-keys] | no[^ht-man] | yes[^bm-proc] | yes[^gl-ps] | yes, by category[^nd-proc] | no[^bz-readme] | yes[^at-man] |
| Disk use of each process | yes[^p-tui] | partly: of the selected process[^bt-draw] | yes[^ht-man] | yes[^bm-proc] | yes[^gl-ps] | yes[^nd-proc] | no[^bz-readme] | yes[^at-man] |
| End a process | yes: ask or force[^p-tui] | yes[^bt-keys] | yes[^ht-man] | yes[^bm-proc] | yes, not in client mode or the web page[^gl-ps][^gl-routes] | no[^nd-proc] | no[^bz-act] | yes[^at-man] |
| Send any signal | partly†: a choice of eight, in the terminal; not on Windows[^p-act][^p-tui] | yes[^bt-keys] | yes[^ht-man] | yes, not on Windows[^bm-proc] | no[^gl-cmds] | no[^nd-proc] | no[^bz-act] | yes[^at-kill] |
| Change priority (nice) | no[^p-cmd] | yes[^bt-keys] | yes[^ht-man] | no[^bm-proc] | yes[^gl-cmds] | no[^nd-proc] | no[^bz-act] | no[^at-man] |
| Change CPU affinity or I/O priority | no[^p-cmd] | no[^bt-keys] | yes[^ht-man] | no[^bm-proc] | no, shows them[^gl-ps] | no[^nd-proc] | no[^bz-act] | no[^at-man] |
| View of single threads | no, count only[^p-det] | no, count only[^bt-keys] | yes[^ht-man] | yes, Linux, option[^bm-opts] | no, count only[^gl-ps] | no, count only[^nd-proc] | no[^bz-readme] | yes[^at-man] |
| Environment variables of a process | no[^p-det] | no[^bt-src] | yes[^ht-man] | no[^bm-proc] | no[^gl-ps] | no[^nd-proc] | no[^bz-readme] | no[^at-man] |
| Open files of a process | yes, not on Windows[^p-det] | no[^bt-src] | partly: through lsof[^ht-man] | no[^bm-proc] | no, count only[^gl-ps] | no, count only[^nd-proc] | no[^bz-readme] | no[^at-man] |
| Connections of a process | yes[^p-det] | no[^bt-src] | partly: through lsof[^ht-man] | no[^bm-proc] | no, count only[^gl-ps] | yes, needs Netdata Cloud sign-in[^nd-conn][^nd-limits] | no[^bz-readme] | no[^at-man] |
| Trace system calls (strace) | no[^p-cmd] | no[^bt-keys] | yes, needs strace[^ht-man] | no[^bm-proc] | no[^gl-cmds] | no[^nd-proc] | no[^bz-act] | no[^at-man] |
| Control group of a process | yes†, Linux[^p-det] | no[^bt-src] | yes[^ht-man] | partly: container column[^bm-proc] | no[^gl-ps] | unknown | no[^bz-readme] | yes[^at-man] |
| Mark several processes at once | no[^p-cmd] | no[^bt-keys] | yes[^ht-man] | no[^bm-proc] | no[^gl-cmds] | no[^nd-proc] | no[^bz-readme] | no[^at-man] |
| Keep hold of one process while the list re-sorts | yes, the selection stays on it[^p-app] | yes[^bt-keys] | yes[^ht-man] | unknown | partly: pin it to see details[^gl-ps] | no[^nd-proc] | no[^bz-readme] | no[^at-man] |
| Pause the list | yes†[^p-tui] | yes[^bt-keys] | yes[^ht-man] | yes[^bm-gen] | no[^gl-cmds] | partly: charts can be paused[^nd-charts] | no[^bz-readme] | yes[^at-man] |

### Services, containers, virtual machines and logs

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| List of system services | yes: Linux, Windows[^p-tui] | no[^bt-src] | partly: a summary meter[^ht-sysd] | no[^bm-src] | partly: needs an AMP set up[^gl-amps] | yes[^nd-limits] | yes, systemd[^bz-systemd] | no[^at-man] |
| Restart a service | yes[^p-tui] | no[^bt-keys] | no[^ht-man] | no[^bm-readme] | no[^gl-cmds] | no[^nd-proc] | no[^bz-act] | no[^at-man] |
| Containers and their load | yes: Docker, Podman; load on Linux[^p-tui] | no[^bt-src] | partly: a column per process[^ht-man] | partly: a column per process[^bm-proc] | yes: Docker, Podman, LXD[^gl-cont] | yes[^nd-cg] | yes: Docker, Podman[^bz-readme] | yes, per container[^at-man] |
| Container logs | no[^p-tui] | no[^bt-src] | no[^ht-man] | no[^bm-readme] | no[^gl-cont] | no view of their own[^nd-limits] | yes[^bz-api] | no[^at-man] |
| Virtual machines | no[^p-src] | no[^bt-src] | no[^ht-man] | no[^bm-readme] | yes, off by default[^gl-vms] | yes[^nd-readme] | no[^bz-readme] | no[^at-man] |
| System logs | yes: Linux, Windows[^p-tui] | no[^bt-src] | no[^ht-man] | no[^bm-readme] | no[^gl-src] | yes, needs Netdata Cloud sign-in[^nd-limits] | partly: of one service or container[^bz-api] | no[^at-man] |

### History

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| Graphs over time | yes[^p-tui] | yes, since it started[^bt-readme] | partly: a graph mode for meters[^ht-man] | yes, since it started[^bm-readme] | yes, web page, from memory[^gl-conf] | yes[^nd-readme] | yes[^bz-readme] | partly: steps through samples[^at-man] |
| History kept after a restart | yes[^p-hist] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no, only through an export[^gl-conf] | yes[^nd-db] | yes[^bz-ret] | yes[^at-man] |
| How far back by default | 1 year: 10 s for 2 days, 1 min for 14 days, 15 min after; at most 500 MB[^p-hist] | while it runs[^bt-src] | while it runs[^ht-src] | while it runs; length is an option[^bm-opts] | 1200 points, in memory[^gl-conf] | 1 s for 14 days, 1 min for 3 months, 1 h for 2 years; 1 GiB each[^nd-db] | 30 days: 1 min for 1 hour, up to 8 h for 30 days[^bz-ret] | 28 days of 10-minute samples, with its service[^at-svc] |
| History of single processes | yes, 14 days[^p-hist] | no[^bt-src] | no[^ht-src] | no[^bm-src] | partly: chosen processes can be exported[^gl-ps] | partly: by group of processes[^nd-proc] | no[^bz-sys] | yes[^at-man] |
| What ran at a chosen moment in the past | yes[^p-tui] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no[^gl-src] | partly: by group of processes[^nd-proc] | no[^bz-sys] | yes[^at-man] |
| Totals over a chosen period by program, user, service or container | yes[^p-store][^p-tui] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no[^gl-src] | partly: charts by group, user and service[^nd-proc][^nd-cg] | no[^bz-sys] | partly: per sample, not over a period[^at-man] |
| Log of events (service failed, port opened and so on) | yes[^p-hist] | no[^bt-src] | no[^ht-src] | no[^bm-src] | partly: alerts, in memory[^gl-events] | partly: alert log[^nd-health] | partly: alert history[^bz-ahist] | no[^at-man] |

### Alerts

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| Alerts | yes[^p-alerts] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes[^gl-events] | yes, many ready-made[^nd-readme] | yes[^bz-alerts] | no[^at-man] |
| Sends the messages itself | yes: ntfy, Gotify, Telegram, Discord, Slack, email, webhook[^p-alerts] | no[^bt-src] | no[^ht-src] | no[^bm-src] | partly: runs a command you write[^gl-act] | yes, 30+ services[^nd-notif] | yes: email and many services[^bz-notif] | no[^at-man] |
| Quiet hours | yes, critical alerts still go out[^p-alerts] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no[^gl-src] | partly: silencing rules in Netdata Cloud[^nd-silence] | yes[^bz-notif] | no[^at-man] |
| Message when the problem is over | yes[^p-alerts] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no, commands run on warning and critical[^gl-act] | yes[^nd-notif] | yes[^bz-recov] | no[^at-man] |
| Notice when the machine itself goes silent | yes, heartbeat to an outside service[^p-alerts] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no[^gl-src] | partly: Netdata Cloud reports unreachable machines[^nd-unreach] | yes[^bz-alerts][^bz-hb] | no[^at-man] |
| Alerts about one program or service | yes[^p-alerts] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no, colours only[^gl-ps] | partly: by group of processes[^nd-proc][^nd-health] | partly: failed services, unhealthy containers[^bz-alerts] | no[^at-man] |
| Anomaly detection | no[^p-src] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no[^gl-src] | yes[^nd-readme] | no[^bz-alerts] | no[^at-man] |

### Remote access and phone

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| Watch from another device | yes, Android app[^p-android] | no, use SSH[^bt-src] | partly: pcp-htop, with Performance Co-Pilot[^ht-readme] | no, use SSH[^bm-src] | yes: web page, terminal client, API[^gl-cmds] | yes, web page[^nd-readme] | yes, web page[^bz-readme] | no, use SSH[^at-man] |
| Web interface | no[^p-src] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes[^gl-cmds] | yes[^nd-readme] | yes[^bz-readme] | no[^at-src] |
| Official phone app | yes, Android[^p-android] | no[^bt-readme] | no[^ht-readme] | no[^bm-readme] | no[^gl-readme] | yes, Android and iOS, needs a paid Netdata Cloud plan[^nd-app][^nd-cloud] | no, web page with an app manifest[^bz-readme][^bz-manifest] | no[^at-readme] |
| Several machines in one place | partly: in the Android app[^p-android] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes, a server list[^gl-cmds] | yes; 5 machines on the free plans[^nd-limits] | yes[^bz-readme] | no[^at-man] |
| End a process or restart a service from the remote interface | yes, with the optional helper, if the device is permitted[^p-sec] | no[^bt-src] | no[^ht-src] | no[^bm-src] | no[^gl-routes] | no[^nd-proc] | no[^bz-act] | no[^at-man] |
| How a viewer proves who it is | paired device key, QR code, rights per device[^p-sec] | n/a | n/a | n/a | optional password; listens locally by default[^gl-cmds][^gl-v5] | charts open to anyone who reaches them; processes, logs and connections need Netdata Cloud[^nd-limits] | accounts, OAuth/OIDC[^bz-readme] | n/a |
| Needs a server or an account besides the machine | no on the same network; away from it, Tailscale[^p-android] | no[^bt-readme] | no[^ht-readme] | no[^bm-readme] | no[^gl-cmds] | partly: account for processes, logs and the phone app[^nd-limits][^nd-app] | yes, a hub that you run[^bz-readme] | no[^at-readme] |

### Export and scripting

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| Readings as JSON | yes†, `pocketop api`[^p-api] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes[^gl-cmds] | yes[^nd-api] | yes[^bz-readme] | yes[^at-man] |
| CSV | no[^p-src] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes[^gl-cmds] | yes[^nd-api] | unknown | partly: space-separated text[^at-man] |
| Prometheus | partly†: text for its textfile collector, no endpoint[^p-metrics] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes[^gl-exp] | yes[^nd-exp] | no[^bz-src] | no[^at-man] |
| Sends to databases (InfluxDB and others) | no[^p-src] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes[^gl-exp] | yes[^nd-exp] | no[^bz-src] | no[^at-man] |
| HTTP API | no[^p-src] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes[^gl-api] | yes[^nd-api] | yes[^bz-readme] | no[^at-man] |
| MCP server for AI assistants | no[^p-src] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes, option[^gl-mcp] | yes[^nd-limits] | no[^bz-src] | no[^at-src] |
| Build your own interface on it | yes†, JSON lines; ten ready-made ones[^p-front] | no[^bt-src] | no[^ht-src] | no[^bm-src] | yes, REST[^gl-api] | yes, REST[^nd-api] | yes, API[^bz-readme] | partly: JSON output[^at-man] |

### Interface

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| Mouse | yes[^p-tui] | yes[^bt-keys] | yes[^ht-man] | yes[^bm-opts] | partly: web page only[^gl-src] | yes, web page[^nd-charts] | yes, web page[^bz-readme] | no[^at-man] |
| Vim-style movement keys | partly: j and k[^p-tui] | yes, option[^bt-cfg] | yes, with Alt[^ht-man] | yes[^bm-proc] | no[^gl-cmds] | n/a | n/a | no[^at-man] |
| Colour themes | yes, several and your own[^p-tui] | yes[^bt-readme] | yes[^ht-man] | yes[^bm-theme] | partly: dark, light[^gl-conf] | partly: dark, light[^nd-theme] | partly: dark, light[^bz-theme] | partly: colours can be changed[^at-man] |
| Choose what is on the main screen | yes[^p-tui] | yes[^bt-keys] | yes[^ht-man] | yes[^bm-opts] | yes, show and hide[^gl-cmds] | partly: one custom dashboard on the free plans[^nd-limits] | unknown | partly: bar or text view[^at-man] |
| Narrow or basic mode for small terminals | yes, narrow layout[^p-over] | yes, TTY mode[^bt-readme] | partly: meters can be removed[^ht-man] | yes, basic mode[^bm-basic] | yes, columns hide[^gl-ps] | n/a | n/a | unknown |
| Zoom a graph in time | yes[^p-tui] | no[^bt-keys] | no[^ht-man] | yes[^bm-gen] | no[^gl-cmds] | yes[^nd-charts] | yes, choice of ranges[^bz-range] | no[^at-man] |
| Works with no background service | yes, without history, alerts and network use per process[^p-service] | yes[^bt-readme] | yes[^ht-readme] | yes[^bm-readme] | yes[^gl-cmds] | no[^nd-readme] | no[^bz-readme] | yes[^at-man] |

### Platforms, packaging, licence and data

| Feature | Pocketop | btop | htop | bottom | Glances | Netdata | Beszel | atop |
|---|---|---|---|---|---|---|---|---|
| Linux | yes[^p-install] | yes[^bt-readme] | yes[^ht-readme] | yes[^bm-readme] | yes[^gl-readme] | yes[^nd-readme] | yes[^bz-rel] | yes[^at-readme] |
| Windows | yes[^p-install] | partly: separate project, btop4win[^bt-readme] | no[^ht-readme] | yes[^bm-readme] | yes[^gl-readme] | yes[^nd-readme] | yes[^bz-rel] | no[^at-readme] |
| macOS | partly: best effort; no services, ports, battery, logs[^p-readme][^p-install] | yes[^bt-readme] | yes[^ht-readme] | yes[^bm-readme] | yes[^gl-readme] | yes[^nd-readme] | yes[^bz-rel] | no[^at-readme] |
| FreeBSD | no[^p-install] | yes[^bt-readme] | yes[^ht-readme] | partly: not officially supported[^bm-readme] | yes[^gl-readme] | yes[^nd-readme] | yes[^bz-rel] | no[^at-readme] |
| ARM | yes, 64-bit[^p-install] | yes[^bt-rel] | yes, at least macOS[^ht-log] | yes[^bm-rel] | yes, 64-bit images[^gl-docker] | yes[^nd-plat] | yes[^bz-rel] | unknown |
| A single program file | yes[^p-how] | yes[^bt-readme] | yes[^ht-readme] | yes[^bm-readme] | no, Python[^gl-readme] | no[^nd-src] | partly: one for the hub, one for the agent[^bz-readme] | no, several programs[^at-src] |
| Rights | installing the service needs an administrator; the interface runs as you[^p-install][^p-sec] | runs as you; some readings need more[^bt-readme] | runs as you; some features need more[^ht-man] | runs as you; some readings need more[^bm-gpu] | runs as you; SMART needs root[^gl-smart] | a service under its own user, with privileged helpers[^nd-user] | a service under its own user[^bz-install] | runs as you; full data per process needs root[^at-man] |
| Available from package managers | no, download deb, rpm or archive[^p-pack] | yes[^bt-readme] | yes[^ht-dl] | yes[^bm-readme] | yes, pip[^gl-install] | yes[^nd-plat] | yes, for example Homebrew[^bz-install] | yes[^at-dl] |
| Licence | GPL-3.0[^p-lic] | Apache-2.0[^bt-lic] | GPL-2.0 or later[^ht-lic] | MIT[^bm-lic] | LGPL-3.0[^gl-lic] | agent GPL-3.0 or later; web interface closed source, free to use[^nd-readme][^nd-lic] | MIT[^bz-lic] | GPL-2.0 or later[^at-lic] |
| Sends usage data to its makers | no (none found); being changed for the launch, check again[^p-deps] | no (none found)[^bt-src] | no (none found)[^ht-src] | no (none found)[^bm-src] | no (none found)[^gl-v5] | yes, anonymous, on by default, can be turned off[^nd-readme] | no (none found); update check is opt-in[^bz-api] | no (none found)[^at-src] |
| Written in | Rust; app in TypeScript and Kotlin[^p-code] | C++[^bt-readme] | C[^ht-src] | Rust[^bm-src] | Python[^gl-lic] | mostly C; some Go and Rust[^nd-src] | Go; web page in TypeScript[^bz-src] | C[^at-src] |
| Figures the project publishes about its own use | at most 0.5% of one core and 20 MB while nobody watches[^p-service] | none found[^bt-readme] | none found[^ht-readme] | none found[^bm-readme] | 46 MB and 1.4% CPU in the terminal, own measurement[^gl-v5] | 1 to 5% of one core, 100 to 200 MB, on an empty VM[^nd-impact] | none found[^bz-readme] | none found[^at-readme] |

## Closed for the launch

These were gaps when this comparison began, and are built since: the rate of each interface, fan
speeds, the control group and GPU memory per program in the terminal; cache and free memory, with the
cache of ZFS apart from used memory; busy time and inodes of disks; clock speed, disk wait and steal;
IP addresses; a key that pauses the display; a choice of signals; and Prometheus text for a textfile
collector.

## Gaps

What at least one alternative has and Pocketop lacks. "Missed" is how much a normal user of a
monitor would miss it. Sizes are estimates from reading the code; nothing was built.
**Small**: under about 150 lines, with no new dependency, no new permission and no change to the
database format. A new field on a reading also means regenerating `packages/protocol`, which the
line count leaves out. Paths are under `apps/agent/crates/`.

### Small, in order of value for the effort

| # | Missing | Who has it | Missed | Size | Where |
|---|---|---|---|---|---|
| 1 | Change the priority of a process | btop, htop, Glances | Low-medium | Small | `core/src/actions.rs`, `tui/src/commands.rs`, `tui/src/app.rs` |
| 2 | "Or" and "not" in the filter | btop, htop, bottom, Glances, atop (most as regular expressions) | Low: all-words and fuzzy matching cover most | Small for `\|` and `!`; full regular expressions need a new dependency (medium) | `tui/src/table.rs` (`arrange`) |
| 3 | Run your own command when an alert fires | Glances | Low-medium: the webhook covers many cases | Small; config file only, never set from a remote device | `alerts/src/receivers.rs`, `config/src/alerts.rs` |
| 4 | Pressure stall information | htop, Netdata, atop | Low-medium | Small, Linux only | `core/src/collector.rs`, `tui/src/ui/overview.rs` |
| 5 | Packet and error counts | htop, bottom, Glances, Netdata, atop | Low | Small | `core/src/collector.rs` (`networks`), `tui/src/ui/overview.rs` |
| 6 | Wi-Fi signal | Glances, Netdata, Beszel | Low, laptops | Small on Linux | `core/src/collector.rs` |
| 7 | zram and zswap | htop, bottom, Netdata, atop (zswap) | Low | Small, Linux only | `core/src/collector.rs` (`memory`) |
| 8 | Environment variables of a process | htop | Low | Small, but they hold secrets: terminal only, never sent to a device | `core/src/details.rs`, `tui/src/ui/details.rs` |
| 9 | CSV export of the history | Glances, Netdata, atop (text) | Low: `docs/examples.md` shows a way with `jq` | Small | `cli/src/client.rs` |
| 10 | Start `strace` on a process | htop | Low | Small | `tui/src/app.rs` |
| 11 | Voltages | Netdata | Low | Small, Linux only | sensor reading in `core/src/` |

### Medium

| Missing | Who has it | Missed | Where |
|---|---|---|---|
| Intel GPU on Linux | btop, bottom, Glances, Netdata, Beszel | Medium-high: Intel graphics are very common in laptops | `core/src/gpu.rs` |
| SMART disk health | Glances, Netdata, Beszel | Medium-high on servers: a dying disk is the alert people most want. Needs raw disk rights or `smartctl`, so a new permission or dependency | `core/`, the service's capabilities, `alerts/` |
| Group processes by program in the live list | bottom, Glances, Netdata, atop | Medium: browsers with many processes | `tui/src/table.rs`, `tui/src/processes.rs` |
| Container logs | Beszel | Medium for Docker users | `core/src/containers.rs`, `tui/src/logs.rs`, protocol, app |
| Install from package managers | all seven | High for first use, but it is packaging work, not monitor code | `packaging/` (manifests are made, but not published) |
| Health of RAID and ZFS pools | Glances (RAID), Netdata, Beszel | Medium on a NAS | `core/`, `alerts/`; `/proc/mdstat` alone would be small |
| One thread per line | htop, bottom, atop | Low | `core/src/processes/linux.rs`, `tui/src/processes.rs` |
| Mark several processes and act on all | htop | Low | `tui/src/table.rs`, `tui/src/app.rs` |
| Virtual machines | Glances, Netdata | Low | a new collector in `core/` |
| Checks of other hosts | Glances, Netdata, Beszel | Low for a monitor of this machine | `daemon/`, `alerts/` |
| Change CPU affinity or I/O priority | htop | Low | `core/src/actions.rs`, `tui/` |
| More notification services | Netdata, Beszel | Low: each one is small | `alerts/src/receivers.rs` |
| MCP server for AI assistants | Glances, Netdata | Low | `cli/`, on top of `pocketop api` |

### Large

| Missing | Who has it | Missed | Note |
|---|---|---|---|
| Web interface | Glances, Netdata, Beszel | High for server owners and anyone without Android | New HTTP server and sign-in; changes the security model |
| iPhone app | Netdata (paid plan) | High for iPhone owners | The app is React Native, but background reading and widgets are Android code |
| See other machines from the desktop | Glances, Netdata, Beszel | Medium for several servers; SSH covers part | A client for the remote protocol in Rust, and a way to switch machines |
| HTTP API, Prometheus endpoint, sending to databases | Glances, Netdata, Beszel (API) | Medium for home labs | A new listening port with sign-in; `pocketop metrics` covers part of it |
| FreeBSD | btop, htop, bottom, Glances, Netdata, Beszel | Low-medium | A new platform in most of `core/` |
| Anomaly detection | Netdata | Low | |
| User accounts | Netdata, Beszel | Low: Pocketop pairs devices instead | |
| Hundreds of collectors for databases, web servers and so on | Netdata | Low for this audience | |

Not gaps: no control to start, stop or restart containers or system services was found in any of
the seven.

## Only Pocketop

Among these eight tools, at the versions above. Each rests on a "no" for the other seven, so read
the footnotes of the matching rows before using one in public.

1. **It records which remote addresses each program exchanged data with, and how much.** atop with
   netatop records bytes and packets per process, but no addresses.[^at-man] Netdata shows the
   connections that are open now;[^nd-conn] it can also analyse flow data from network devices, on
   a paid plan, which is a different thing.[^nd-limits]
2. **A phone app that connects straight to your machine, with no account and no server in
   between.**[^p-android] The phone has to be on the same network, or both on Tailscale, which has its
   own account.[^p-android] Netdata's app needs Netdata Cloud on a paid plan.[^nd-app][^nd-cloud]
   Beszel and Glances offer web pages.[^bz-readme][^gl-cmds]
3. **Ending a process and restarting a service from the remote interface, allowed per
   device.**[^p-sec] Glances' web page and client mode cannot kill,[^gl-routes][^gl-ps] and
   Netdata and Beszel only read.[^nd-proc][^bz-act] (The terminal tools can be used over SSH.)
4. **Restarting a service from the terminal monitor itself.**[^p-tui] No key for it in
   btop,[^bt-keys] htop,[^ht-man] bottom,[^bm-readme] Glances[^gl-cmds] or atop.[^at-man]
5. **A history of which ports started or stopped listening.**[^p-hist] Netdata shows the ports
   that are open now.[^nd-conn]

Not only Pocketop, although it might look so: showing what ran at a past moment (atop does
too[^at-man]), a long history (Netdata keeps longer[^nd-db]), and alerts to phone services
(Netdata and Beszel send more kinds[^nd-notif][^bz-notif]).

## Sources

[^p-act]: `apps/agent/crates/core/src/actions.rs`
[^p-alerts]: `docs/alerts.md`
[^p-android]: `docs/android.md`
[^p-api]: `docs/api.md` and `apps/agent/crates/cli/src/main.rs`
[^p-app]: `apps/agent/crates/tui/src/app.rs`
[^p-calc]: `docs/calculations.md`
[^p-cmd]: `apps/agent/crates/tui/src/commands.rs`
[^p-code]: `apps/agent/Cargo.toml`, `apps/mobile/src/`
[^p-deps]: `apps/agent/Cargo.toml`, `apps/mobile/package.json`; the Rust and app sources were searched
[^p-det]: `apps/agent/crates/core/src/details.rs` and `apps/agent/crates/tui/src/ui/details.rs`
[^p-disks]: `apps/agent/crates/core/src/disks.rs`
[^p-front]: `docs/faces.md`
[^p-gpu]: `apps/agent/crates/core/src/gpu.rs`
[^p-hist]: `docs/history.md`
[^p-how]: `docs/how-it-works.md`
[^p-install]: `docs/install.md`
[^p-lic]: `LICENSE`
[^p-metric]: `apps/agent/crates/core/src/metric.rs`
[^p-metrics]: `apps/agent/crates/cli/src/metrics.rs` and `docs/examples.md`
[^p-mobile]: `apps/mobile/src/app/machine/[id]/`
[^p-over]: `apps/agent/crates/tui/src/ui/overview.rs`
[^p-pack]: `packaging/README.md`
[^p-power]: `apps/agent/crates/core/src/power.rs`
[^p-readme]: `README.md`, "What each system reports"
[^p-sec]: `docs/security.md`
[^p-service]: `docs/service.md`
[^p-src]: `apps/agent/crates/` (searched)
[^p-store]: `apps/agent/crates/store/src/query.rs`
[^p-table]: `apps/agent/crates/tui/src/table.rs`
[^p-tui]: `docs/tui.md`
[^p-types]: `apps/agent/crates/core/src/types.rs`
[^bt-cfg]: https://github.com/aristocratos/btop/blob/v1.4.8/src/btop_config.cpp
[^bt-col]: https://github.com/aristocratos/btop/blob/v1.4.8/src/linux/btop_collect.cpp
[^bt-draw]: https://github.com/aristocratos/btop/blob/v1.4.8/src/btop_draw.cpp
[^bt-keys]: https://github.com/aristocratos/btop/blob/v1.4.8/src/btop_menu.cpp
[^bt-lic]: https://github.com/aristocratos/btop/blob/v1.4.8/LICENSE
[^bt-readme]: https://github.com/aristocratos/btop/blob/v1.4.8/README.md
[^bt-rel]: https://github.com/aristocratos/btop/releases/tag/v1.4.8
[^bt-src]: https://github.com/aristocratos/btop/tree/v1.4.8/src
[^ht-bat]: https://github.com/htop-dev/htop/blob/3.5.3/BatteryMeter.c
[^ht-disk]: https://github.com/htop-dev/htop/blob/3.5.3/DiskIOMeter.c
[^ht-dl]: https://htop.dev/downloads.html
[^ht-gpu]: https://github.com/htop-dev/htop/blob/3.5.3/linux/GPU.c
[^ht-lic]: https://github.com/htop-dev/htop/blob/3.5.3/COPYING
[^ht-lin]: https://github.com/htop-dev/htop/blob/3.5.3/linux/LinuxMachine.c
[^ht-log]: https://github.com/htop-dev/htop/blob/3.5.3/ChangeLog
[^ht-man]: https://github.com/htop-dev/htop/blob/3.5.3/htop.1.in
[^ht-net]: https://github.com/htop-dev/htop/blob/3.5.3/NetworkIOMeter.c
[^ht-opt]: https://github.com/htop-dev/htop/blob/3.5.3/DisplayOptionsPanel.c
[^ht-plat]: https://github.com/htop-dev/htop/blob/3.5.3/linux/Platform.c
[^ht-readme]: https://github.com/htop-dev/htop/blob/3.5.3/README.md
[^ht-src]: https://github.com/htop-dev/htop/tree/3.5.3
[^ht-sysd]: https://github.com/htop-dev/htop/blob/3.5.3/linux/SystemdMeter.c
[^bm-basic]: https://github.com/ClementTsang/bottom/blob/0.16.1/docs/content/usage/basic-mode.md
[^bm-bat]: https://github.com/ClementTsang/bottom/blob/0.16.1/docs/content/usage/widgets/battery.md
[^bm-cpu]: https://github.com/ClementTsang/bottom/blob/0.16.1/src/canvas/widgets/cpu_graph.rs
[^bm-disk]: https://github.com/ClementTsang/bottom/blob/0.16.1/docs/content/usage/widgets/disk.md
[^bm-gen]: https://github.com/ClementTsang/bottom/blob/0.16.1/docs/content/usage/general-usage.md
[^bm-gpu]: https://github.com/ClementTsang/bottom/blob/0.16.1/docs/content/usage/widgets/gpu-graph.md
[^bm-lic]: https://github.com/ClementTsang/bottom/blob/0.16.1/LICENSE
[^bm-mem]: https://github.com/ClementTsang/bottom/blob/0.16.1/docs/content/usage/widgets/memory-graph.md
[^bm-net]: https://github.com/ClementTsang/bottom/blob/0.16.1/src/collection/network/sysinfo.rs
[^bm-opts]: https://github.com/ClementTsang/bottom/blob/0.16.1/docs/content/configuration/command-line-options.md
[^bm-proc]: https://github.com/ClementTsang/bottom/blob/0.16.1/docs/content/usage/widgets/processes.md
[^bm-readme]: https://github.com/ClementTsang/bottom/blob/0.16.1/README.md
[^bm-rel]: https://github.com/ClementTsang/bottom/releases/tag/0.16.1
[^bm-src]: https://github.com/ClementTsang/bottom/tree/0.16.1/src
[^bm-stat]: https://github.com/ClementTsang/bottom/blob/0.16.1/src/collection/processes/linux/mod.rs
[^bm-temp]: https://github.com/ClementTsang/bottom/blob/0.16.1/docs/content/usage/widgets/temperature-table.md
[^bm-theme]: https://github.com/ClementTsang/bottom/blob/0.16.1/src/options/config/style.rs
[^gl-act]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/actions.rst
[^gl-amps]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/amps.rst
[^gl-api]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/api/restful.rst
[^gl-cmds]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/cmds.rst
[^gl-conf]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/config.rst
[^gl-conn]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/connections.rst
[^gl-cont]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/containers.rst
[^gl-cpu]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/cpu.rst
[^gl-disk]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/diskio.rst
[^gl-docker]: https://github.com/nicolargo/glances/blob/v5.0.1/.github/workflows/build_docker.yml
[^gl-events]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/events.rst
[^gl-exp]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/gw/index.rst
[^gl-fs]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/fs.rst
[^gl-gpu]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/gpu.rst
[^gl-install]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/install.rst
[^gl-ip]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/ip.rst
[^gl-lic]: https://github.com/nicolargo/glances/blob/v5.0.1/pyproject.toml
[^gl-load]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/load.rst
[^gl-mcp]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/api/mcp.rst
[^gl-mem]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/memory.rst
[^gl-net]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/network.rst
[^gl-ports]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/ports.rst
[^gl-ps]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/ps.rst
[^gl-quick]: https://github.com/nicolargo/glances/blob/v5.0.1/glances/plugins/quicklook/model.py
[^gl-raid]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/raid.rst
[^gl-readme]: https://github.com/nicolargo/glances/blob/v5.0.1/README.rst
[^gl-routes]: https://github.com/nicolargo/glances/blob/v5.0.1/glances/routes.py
[^gl-sens]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/sensors.rst
[^gl-smart]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/smart.rst
[^gl-src]: https://github.com/nicolargo/glances/tree/v5.0.1/glances
[^gl-v5]: https://github.com/nicolargo/glances/blob/v5.0.1/glances-v4-vs-v5.md
[^gl-vms]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/vms.rst
[^gl-wifi]: https://github.com/nicolargo/glances/blob/v5.0.1/docs/aoa/wifi.rst
[^nd-amd]: https://github.com/netdata/netdata/blob/v2.13.1/src/collectors/proc.plugin/integrations/amd_gpu.md
[^nd-api]: https://github.com/netdata/netdata/blob/v2.13.1/src/web/api/netdata-swagger.yaml
[^nd-app]: https://github.com/netdata/netdata/blob/v2.13.1/integrations/cloud-notifications/integrations/netdata_mobile_app.md
[^nd-cg]: https://github.com/netdata/netdata/blob/v2.13.1/src/collectors/cgroups.plugin/metadata.yaml
[^nd-charts]: https://github.com/netdata/netdata/blob/v2.13.1/docs/dashboards-and-charts/netdata-charts.md
[^nd-cloud]: https://github.com/netdata/netdata/blob/v2.13.1/docs/netdata-cloud/README.md
[^nd-conn]: https://github.com/netdata/netdata/blob/v2.13.1/src/collectors/network-viewer.plugin/integrations/network_connections.md
[^nd-db]: https://github.com/netdata/netdata/blob/v2.13.1/src/database/CONFIGURATION.md
[^nd-ebpf]: https://github.com/netdata/netdata/blob/v2.13.1/src/collectors/ebpf.plugin/README.md
[^nd-exp]: https://github.com/netdata/netdata/blob/v2.13.1/docs/exporting-metrics/README.md
[^nd-health]: https://github.com/netdata/netdata/tree/v2.13.1/src/health
[^nd-impact]: https://github.com/netdata/netdata/blob/v2.13.1/docs/impact-on-resources.md
[^nd-intel]: https://github.com/netdata/netdata/tree/v2.13.1/src/go/plugin/go.d/collector/intelgpu
[^nd-lic]: https://github.com/netdata/netdata/blob/v2.13.1/LICENSE
[^nd-limits]: https://github.com/netdata/netdata/blob/v2.13.1/docs/netdata-oss-limitations.md
[^nd-notif]: https://github.com/netdata/netdata/tree/v2.13.1/src/health/notifications
[^nd-nvidia]: https://github.com/netdata/netdata/tree/v2.13.1/src/go/plugin/go.d/collector/nvidia_smi
[^nd-plat]: https://github.com/netdata/netdata/blob/v2.13.1/packaging/PLATFORM_SUPPORT.md
[^nd-proc]: https://github.com/netdata/netdata/blob/v2.13.1/docs/functions/processes.md
[^nd-procp]: https://github.com/netdata/netdata/blob/v2.13.1/src/collectors/proc.plugin/plugin_proc.c
[^nd-rapl]: https://github.com/netdata/netdata/blob/v2.13.1/src/collectors/debugfs.plugin/integrations/power_capping.md
[^nd-readme]: https://github.com/netdata/netdata/blob/v2.13.1/README.md
[^nd-sens]: https://github.com/netdata/netdata/blob/v2.13.1/src/collectors/debugfs.plugin/integrations/linux_hardware_sensors_libsensors.md
[^nd-silence]: https://github.com/netdata/netdata/blob/v2.13.1/docs/alerts-and-notifications/notifications/centralized-cloud-notifications/manage-alert-notification-silencing-rules.md
[^nd-smart]: https://github.com/netdata/netdata/tree/v2.13.1/src/go/plugin/go.d/collector/smartctl
[^nd-space]: https://github.com/netdata/netdata/blob/v2.13.1/src/collectors/diskspace.plugin/plugin_diskspace.c
[^nd-src]: https://github.com/netdata/netdata/tree/v2.13.1/src
[^nd-stat]: https://github.com/netdata/netdata/blob/v2.13.1/src/collectors/proc.plugin/proc_stat.c
[^nd-theme]: https://github.com/netdata/netdata/blob/v2.13.1/docs/dashboards-and-charts/themes.md
[^nd-unreach]: https://github.com/netdata/netdata/blob/v2.13.1/docs/alerts-and-notifications/notifications/centralized-cloud-notifications/manage-notification-methods.md
[^nd-user]: https://github.com/netdata/netdata/blob/v2.13.1/docs/security-and-privacy-design/netdata-kubernetes.md
[^nd-zfspool]: https://github.com/netdata/netdata/tree/v2.13.1/src/go/plugin/go.d/collector/zfspool
[^bz-act]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/common/common-ws.go
[^bz-ahist]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/alerts/alerts_history.go
[^bz-alerts]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/site/src/lib/alerts.ts
[^bz-api]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/hub/api.go
[^bz-hb]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/hub/heartbeat/heartbeat.go
[^bz-install]: https://github.com/henrygd/beszel/blob/v0.21.2/supplemental/scripts/install-agent.sh
[^bz-lic]: https://github.com/henrygd/beszel/blob/v0.21.2/LICENSE
[^bz-manifest]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/site/index.html
[^bz-mem]: https://github.com/henrygd/beszel/blob/v0.21.2/agent/memory.go
[^bz-notif]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/alerts/alerts.go
[^bz-range]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/site/src/components/charts/chart-time-select.tsx
[^bz-readme]: https://github.com/henrygd/beszel/blob/v0.21.2/readme.md
[^bz-recov]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/alerts/alerts_system.go
[^bz-rel]: https://github.com/henrygd/beszel/releases/tag/v0.21.2
[^bz-ret]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/records/records_deletion.go
[^bz-src]: https://github.com/henrygd/beszel/tree/v0.21.2
[^bz-sys]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/entities/system/system.go
[^bz-systemd]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/entities/systemd/systemd.go
[^bz-theme]: https://github.com/henrygd/beszel/blob/v0.21.2/internal/site/src/components/mode-toggle.tsx
[^at-dl]: https://www.atoptool.nl/downloadatop.php
[^at-kill]: https://github.com/Atoptool/atop/blob/v2.13.0/showgeneric.c
[^at-lic]: https://github.com/Atoptool/atop/blob/v2.13.0/atop.c
[^at-man]: https://github.com/Atoptool/atop/blob/v2.13.0/man/atop.1
[^at-readme]: https://github.com/Atoptool/atop/blob/v2.13.0/README.md
[^at-src]: https://github.com/Atoptool/atop/tree/v2.13.0
[^at-svc]: https://github.com/Atoptool/atop/blob/v2.13.0/atop.service
