# Changelog

## 0.1.0 (2026-12-24)

The first release of Pocketop, a system monitor for Linux and Windows, written in Rust.

### What it does

* **Interface in the terminal:** processor, memory, disks, network, GPU, temperatures, battery, processes, services, containers, open ports and logs
* **Agent:** a small background service that records what the machine does, so you can look back at a moment and see what was running
* **Alerts:** rules for common problems are there from the start, with messages through ntfy, Gotify, Telegram, Discord, Slack, mail or a webhook
* **Private:** no accounts and no cloud. Nothing is sent anywhere unless you set it up

### Install

```sh
# Linux and macOS
curl -fsSL https://pocketop.damnlabs.com/install.sh | sh
```

```powershell
# Windows, in PowerShell as administrator
irm https://pocketop.damnlabs.com/install.ps1 | iex
```

Packages for Debian, Ubuntu, Fedora and openSUSE are on the [download page](https://pocketop.damnlabs.com/download), and everything else is in the [docs](https://pocketop.damnlabs.com/docs).

### Good to know

* This is early software. Settings and commands can still change before 1.0
* macOS gets best-effort support: it has no services, open ports, battery or network use per process
* The Windows program is not signed yet, so Windows warns about it
* The Android app is in this release as `pocketop-android.apk`
