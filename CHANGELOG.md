# Changelog

## [0.2.0](https://github.com/pixelactstudio/pocketop/compare/v0.1.0...v0.2.0) (2026-12-25)


### Features

* add ten ready-made frontends ([#13](https://github.com/pixelactstudio/pocketop/issues/13)) ([9152953](https://github.com/pixelactstudio/pocketop/commit/91529532eb51d56c52f81775ddde20d6d63032eb))
* improve the Android app after the first test on a phone ([#18](https://github.com/pixelactstudio/pocketop/issues/18)) ([9423f05](https://github.com/pixelactstudio/pocketop/commit/9423f0571746f418a59f1fb76e7b6938581af3ae))
* let any program take the place of the terminal interface ([#12](https://github.com/pixelactstudio/pocketop/issues/12)) ([792cc79](https://github.com/pixelactstudio/pocketop/commit/792cc79b5d58ace619a3b25d81b00b48edc79abd))
* rebuild the Android app, with background reading, notifications and widgets ([#16](https://github.com/pixelactstudio/pocketop/issues/16)) ([8eb774d](https://github.com/pixelactstudio/pocketop/commit/8eb774d7e31f4ed61bac88c39dcbe7ed12271601))
* redesign the website and add the Android download ([#10](https://github.com/pixelactstudio/pocketop/issues/10)) ([a60dce2](https://github.com/pixelactstudio/pocketop/commit/a60dce2bbe4ed9818ec8be670110ed3bd99cd518))
* show the ready-made frontends on the website ([#14](https://github.com/pixelactstudio/pocketop/issues/14)) ([6a249c5](https://github.com/pixelactstudio/pocketop/commit/6a249c5ba16ff8f29836b346542943a4a0e117d6))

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
* The Android app is not part of this release yet
