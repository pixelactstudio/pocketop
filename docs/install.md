---
title: Install
description: What gets installed on Linux, Windows and macOS, how to upgrade, and how to remove it
---

## With one command

```sh
# Linux and macOS
curl -fsSL https://pocketop.damnlabs.com/install.sh | sh
```

```powershell
# Windows, in PowerShell as administrator
irm https://pocketop.damnlabs.com/install.ps1 | iex
```

This downloads the latest release, compares its checksum and runs `pocketop install`, which the
sections below describe. Run it again to upgrade.

| | Linux and macOS | Windows |
|---|---|---|
| Nightly build | `sh -s -- --nightly` instead of `sh` | see below |
| Only the program, without the agent | `sh -s -- --cli` | see below |

Without the agent there is no history and there are no alerts. The program then goes to
`~/.local/bin`, or `%LOCALAPPDATA%\Programs\pocketop` on Windows, and needs no administrator. If
that is not in your search path, the script says how to start it.

```powershell
# Options on Windows: -Nightly and -Cli
& ([scriptblock]::Create((irm https://pocketop.damnlabs.com/install.ps1))) -Cli
```

## Tell your AI agent

If you use an AI agent in the terminal, let it know that this machine now has a memory. This line is for
Claude Code:

```sh
mkdir -p ~/.claude && curl -fsSL https://pocketop.damnlabs.com/agents.md >> ~/.claude/CLAUDE.md
```

Then ask it "Why was this computer slow around 15:30?", and it looks that up. [AI coding agents](ai-agents.md)
has the text that this adds, the lines for Codex and others, and what to know before.

## The first start

However you installed it, `pocketop` asks a few questions when you open it for the first time while the agent
runs. Enter skips one, and Esc skips the rest:

1. **Docker:** may the agent have [access to it](#linux)? Only on Linux, and only when Docker is there.
2. **Look:** the built-in interface, or one of the [ready-made faces](faces.md#ready-made-ones)?
3. **Alerts:** should they go to ntfy, Discord or Slack as well?
4. **Your other computers:** may your devices in Tailscale look at this one
   [without pairing](configuration.md#people)? Only when Tailscale is connected.
5. **Phone:** pair one now?

Each question comes once, and only when it is not settled yet. After Ctrl-C, the next start goes on
where you stopped. `pocketop setup` asks them again. After an
update from version 0.2 or older, only the ones about Docker and your other computers come. Because nobody may ever open the interface on
a server, `pocketop pair` asks that one too. With `--face`, or without a terminal, nothing is asked.

## With a package manager

New versions then come together with those of your other programs. The [download
page](https://pocketop.damnlabs.com/download) has the commands to update and to remove it as well.

**Debian and Ubuntu**

```sh
curl -fsSL https://pocketop.damnlabs.com/packages/pocketop.asc | sudo tee /etc/apt/keyrings/pocketop.asc > /dev/null
echo "deb [signed-by=/etc/apt/keyrings/pocketop.asc] https://pocketop.damnlabs.com/packages/apt stable main" | sudo tee /etc/apt/sources.list.d/pocketop.list
sudo apt update && sudo apt install pocketop
```

**Fedora**

```sh
sudo curl -fsSL -o /etc/yum.repos.d/pocketop.repo https://pocketop.damnlabs.com/packages/rpm/pocketop.repo
sudo dnf install pocketop
```

**openSUSE.** This works on Tumbleweed. On Leap, it works from version 0.2.0 on.

```sh
sudo zypper addrepo https://pocketop.damnlabs.com/packages/rpm/pocketop.repo
sudo zypper install pocketop
```

**Arch.** `yay` and `paru` then find it too.

```sh
curl -fsSL https://pocketop.damnlabs.com/packages/pocketop.asc | sudo pacman-key --add -
sudo pacman-key --lsign-key 19A17594B3215551B4B4974167BE5A53A38CDA42
printf '\n[pocketop]\nServer = https://pocketop.damnlabs.com/packages/arch/$arch\n' | sudo tee -a /etc/pacman.conf
sudo pacman -Syu pocketop
sudo /usr/bin/pocketop install
```

**Homebrew.** Run the second line again after each `brew upgrade`, for the agent.

```sh
brew install pixelactstudio/tap/pocketop
sudo "$(brew --prefix)/bin/pocketop" install
```

**Scoop**

```powershell
scoop install git
scoop bucket add pixelactstudio https://github.com/pixelactstudio/scoop-bucket
scoop install pocketop
```

For the agent, run this in PowerShell as administrator, and again after each `scoop update pocketop`.
Before you remove it, run the same with `uninstall`.

```powershell
& "$(scoop prefix pocketop)\pocketop.exe" install
```

The repositories for Linux are signed with the key `19A1 7594 B321 5551 B4B4 9741 67BE 5A53 A38C DA42`.

If you used the install script before, the agent moves to the package, with its config, history and
paired devices. The program of the script stays until version 0.2.0 and hides the new one, so delete it:
`sudo rm /usr/local/bin/pocketop`.

## The short name

`pkt` does the same as `pocketop`, with all its commands: `pkt status`, `sudo pkt update`. `install` makes it,
as a link to the program. If another program is called `pkt`, that one stays, `install` says so and only
`pocketop` works. `uninstall` removes the link again.

On Linux with a package, the link comes with the agent. Homebrew and Scoop make it themselves. On Windows
there is none with `-Cli`, because links need an administrator there.

## Files

All files are on the [download page](https://pocketop.damnlabs.com/download), with their checksums
in `SHA256SUMS`. `gh attestation verify <file> --repo pixelactstudio/pocketop` shows that a file
was built from this repository.

## Linux

Needs systemd for the agent, Linux 5.8 and glibc 2.34. Debian 12, Ubuntu 22.04, Fedora, Arch and
newer ones have that.

**Debian and Ubuntu:** `sudo apt install ./pocketop-amd64.deb`

**Fedora:** `sudo dnf install ./pocketop-amd64.rpm`

**openSUSE:** `sudo zypper install --allow-unsigned-rpm ./pocketop-amd64.rpm`

To hear when a disk is failing, the machine needs UDisks2, which most desktops have and many servers do
not: see [disk health](calculations.md#disk-health).

On ARM, the files are called `pocketop-arm64`. The packages start the agent. If `pocketop` says that
you may not use it, the package was installed without sudo. Then run `sudo pocketop install` once.

**Others:** unpack the archive and run `sudo ./pocketop install`.

This is what `install` does:

| | |
|---|---|
| `/usr/local/bin/pocketop` | The program. Packages use `/usr/bin` |
| `/usr/local/bin/pkt` | A link to the program, the [short name](#the-short-name) |
| `/etc/pocketop/config.toml` | The config, readable for root and the agent. An existing file stays |
| `/var/lib/pocketop` | History, certificate and paired devices, only for the agent |
| `/etc/systemd/system/pocketop.service` | The agent |
| `/etc/systemd/system/pocketop.socket` | `/run/pocketop/pocketop.sock`, only for the user who ran `sudo` |
| User `pocketop` | The account of the agent. Nobody can log in with it |

In a root shell, or with a tool such as Ansible, say who may use the agent, by name or number:

```sh
pocketop install --owner maya
```

A later `install` or update keeps that user. Only `root`, which can use it anyway, is not kept: the next
`install` through `sudo` gives the agent to that user.

To change a unit, use `sudo systemctl edit pocketop.service`. Changes in the files themselves are
lost with the next upgrade.

**Containers:** to see them while the agent runs, give it access to Docker. This amounts to full
control of the machine, so nothing does it without asking you. The [first start](#the-first-start) asks, and
this does the same:

```sh
sudo pocketop setup --docker
```

It adds the user `pocketop` to the group `docker` and restarts the agent. To take the access away again:

```sh
sudo gpasswd -d pocketop docker
sudo systemctl restart pocketop
```

An [alert rule about a container](alerts.md#conditions) needs this access too. With it, the agent also
records when they start and stop, unless `containers` is `false` under
[`[collectors]`](configuration.md#collectors).

Podman has no such group: its socket `/run/podman/podman.sock` belongs to root unless you change that.
The interface and the page run as you. As long as the agent sees no containers, they look for some
themselves, also in the Docker or Podman that runs without root under your own account.

**Without systemd:** let your service manager run `pocketop agent`. The variables
`POCKETOP_CONFIG`, `POCKETOP_STATE` and `POCKETOP_SOCKET` say where its files are. Set
`POCKETOP_SOCKET` for the interface too.

## Windows

Needs Windows 10 or newer. Unpack the archive, open a terminal as administrator and run
`.\pocketop.exe install`.

| | |
|---|---|
| `C:\Program Files\pocketop` | The program |
| `C:\ProgramData\pocketop\config.toml` | The config, only for administrators and the agent |
| `C:\ProgramData\pocketop\state` | History, certificate, paired devices and `agent.log` |
| Service `pocketop` | The agent, with the account `NT SERVICE\pocketop` |

The user who runs `install` can use the agent, and so can administrators. If you enter the
password of another account to become administrator, that account counts as the user.

`install` adds the program to the search path, so open a new terminal and run `pocketop`.

**Containers:** Windows lets only administrators and the group `docker-users` talk to Docker, and the account of
the agent is in neither. So containers are in the interface and on the page while you look, but not in the history
or on a paired phone.

### Sensors on Windows

Windows gives the sensors inside the processor, fans and the power of the processor only to drivers, and
Pocketop has none. [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) has
one. It is a free program of others, and Pocketop can read what it finds:

1. Download it, start it as administrator, and let it install its driver, PawnIO.
2. Under **Options**, turn on **Run On Windows Startup** and **Remote Web Server**, **Run**. Leave its port at
   8085, and **Authentication** off.
3. Write this into `C:\ProgramData\pocketop\config.toml`:

   ```toml
   [sensors]
   libre_hardware_monitor = true
   ```

They appear within a minute, with their history, and alert rules can use them. `pocketop status` says so when
Pocketop cannot reach it. It has to keep running.

Which sensors there are depends on LibreHardwareMonitor and on your machine. When it does not show the fans of
a laptop itself, Pocketop cannot either.

**Before you do this:** a driver for hardware has deep access to Windows, so this is a program to trust. Its web
server asks for no password, listens in all networks of the machine, and can also change the speed of fans. The
firewall of Windows keeps others out as long as you do not open port 8085 there. Pocketop only reads, and only
on the same machine.

## macOS

Best effort. Unpack the archive and run `sudo ./pocketop install` from your own account. The
agent runs as you, or as the user that `--owner` names, so it only sees details of that user's
processes. Config and history are in `/usr/local/etc/pocketop` and `/usr/local/var/pocketop`. There is
no helper, so paired devices cannot end processes there.

## The page in the browser

There is nothing more to install: [`pocketop web`](web.md) shows this computer and your other machines
on a page in the browser.

## Paired devices

[Android app](android.md) explains the same from the side of the phone, and
[In the browser](web.md#add-a-machine) from the side of the page.

```sh
pocketop pair
```

It asks two things, and then shows the code to scan with the app:

1. **How does the device connect?** Through [Tailscale](https://tailscale.com), from anywhere, in the
   local network, or both, which is the first choice. Another private network, such as WireGuard, is in the
   list too. It only asks when there is more than one.
2. **What may the device do?** Look, and whatever you choose here.

The agent opens its port only in the networks you chose. To let your own computers look without pairing,
run `sudo pocketop devices trust`. To keep all devices out, set `enabled = false` under
[`[remote]`](configuration.md#remote) in the config.

If the device cannot connect, a firewall may block TCP port 7677. Open it only for the network you
chose. Here that is Tailscale on Ubuntu, and the zone `home` on Fedora:

```sh
# Ubuntu
sudo ufw allow in on tailscale0 to any port 7677 proto tcp

# Fedora. `firewall-cmd --get-active-zones` shows the zone of your network
sudo firewall-cmd --permanent --zone=home --add-port=7677/tcp
sudo firewall-cmd --reload
```

```powershell
New-NetFirewallRule -DisplayName Pocketop -Direction Inbound -Protocol TCP -LocalPort 7677 -Profile Private -Action Allow
```

To see your devices and change what one may do later:

```sh
pocketop devices
```

Pick a device with the arrow keys, then change what it may do or remove it. For scripts, there are commands that
ask nothing:

```sh
pocketop devices list
pocketop devices allow "Pixel 9" --alerts
pocketop devices deny "Pixel 9" --alerts
pocketop devices revoke "Pixel 9"             # it cannot connect any more
```

| Right | Lets the device |
|---|---|
| `--kill` | End processes. Needs the helper |
| `--services` | Restart services. Needs the helper |
| `--alerts` | Change [alert rules, receivers](alerts.md) and quiet hours |
| `--logs` | Read the log of the system, which can hold passwords |
| `--settings` | Change [what is recorded](configuration.md#from-the-app) |
| `--invite` | [Let other devices in](security.md#letting-other-devices-in), and remove them |

Giving rights takes an administrator, because otherwise any program you run could give itself these
rights. On Linux and macOS, the commands start `sudo` for that. On Windows, use a PowerShell that runs as
administrator. To let a device only look again, or to revoke it, needs none.

Ending processes and restarting services also needs the helper. When you give one of these rights in a
terminal and the helper is missing, Pocketop asks whether to install it. A script is not asked, so
install it there once:

```sh
sudo pocketop install --helper
```

The [helper](security.md#the-helper) is a second service with full rights that only listens to the
agent. It refuses to touch what the system needs to run.

## Upgrade

[What changed in the config](configuration.md#what-changed) lists the new settings of each version, and the
defaults that are different. An update never changes your config file.

The agent looks once a day whether there is a newer release, or for a nightly build a newer nightly
build. Then `pocketop status` and the bottom line of the interface say so. You can [turn that off](configuration.md#updates).

```sh
pocketop update   # on Windows, in PowerShell as administrator
```

This gets the newest release, compares its checksum and installs it. A nightly build gets the newest
nightly build. If Pocketop came from a package manager, it only prints the command to use instead.
Version 0.1.0 does not have it yet. There, run the install script again.

You can also run the install script again, install the new package, or run `install` of the new
version. Config, history, paired devices and the helper always stay. So does the user who can use the
agent. To change that user, run `sudo pocketop install --owner <user>`. On Windows, run `uninstall` and
then `install` as the other user.

An older version does not read a history that a newer one has changed. It runs, but records nothing and says
that the history was written by a newer version of Pocketop. The history stays as it is, and is there again
after you upgrade.

If you stopped the agent, an update leaves everything as it is, because it would start it again.

To get every new release at night without being asked:

```sh
sudo pocketop update --automatic on   # or off
```

This makes the timer `pocketop-update.timer`, or the scheduled task `Pocketop update` on Windows. It is
not there for packages, which come with the updates of the system, and not on macOS.
[Security](security.md#what-leaves-the-machine) says what to think about before you turn it on.

## Uninstall

```sh
sudo pocketop uninstall           # keeps config and history
sudo pocketop uninstall --purge   # deletes them too, after asking
```

On openSUSE, `sudo` does not find it. Write `sudo /usr/local/bin/pocketop` there. The same goes for
`/usr/local/bin/pkt`, also with the package.

`uninstall` also turns off [`pocketop web --always on`](web.md#keep-it-on) of the user who runs it
through `sudo`, and stops [Tailscale passing it on](web.md#from-a-phone-or-another-computer). If
Tailscale needs an administrator for that, `uninstall` prints the commands and does not run them. Other
users run `pocketop web --always off` themselves, and so does whoever removes only the program. The
logins and machines of the page stay in [your own folder](security.md#what-is-kept-where), also with
`--purge`.

For packages, remove the package. `apt purge` also deletes config and history. With `dnf`,
`zypper` and `pacman`, run `sudo pocketop uninstall --purge` before that to delete them.

If you only installed the program, delete `~/.local/bin/pocketop` and `~/.local/bin/pkt`, or
`%LOCALAPPDATA%\Programs\pocketop` on Windows.

On Windows, one thing is left: the empty profile that Windows made for the account of the agent. It
holds on to it until the next restart. `uninstall` prints the command that deletes it after that.

## Secrets

Passwords and tokens in the config can come from a file or from the environment:

```toml
token = { file = "/etc/pocketop/ntfy.token" }
token = { env = "NTFY_TOKEN" }
```

On Linux, the agent gets its environment from `/etc/pocketop/environment`, with one `NAME=value`
per line. It is read when the agent starts, so run `sudo systemctl restart pocketop` after a change.
On Windows, use files in `C:\ProgramData\pocketop`. Only administrators and the agent can read them
there. On macOS, use files too.

## When something is wrong

`pocketop status` lists what the agent misses, and why. The log says more:

- Linux: `journalctl -u pocketop`
- Windows: `C:\ProgramData\pocketop\state\agent.log`, as administrator
- macOS: `/usr/local/var/pocketop/agent.log`

## What the agent may do

**Linux.** It runs as `pocketop` with four capabilities instead of as root:

| | |
|---|---|
| `CAP_DAC_READ_SEARCH`, `CAP_SYS_PTRACE` | Disk use and open sockets of processes that belong to others. The kernel asks for both |
| `CAP_DAC_READ_SEARCH` | The journal, and the power that the processor draws |
| `CAP_BPF`, `CAP_PERFMON` | Network use per process, and how programs ended |

With these, the agent can read every file and process, but it cannot change them: the system
calls for that are blocked, and it sees the file system read-only, except for its own directory.
The reasons are in `pocketop.service`. To do without the first two, run
`sudo systemctl edit pocketop.service` and add:

```ini
[Service]
AmbientCapabilities=
AmbientCapabilities=CAP_BPF CAP_PERFMON
CapabilityBoundingSet=
CapabilityBoundingSet=CAP_BPF CAP_PERFMON
```

The app then says that the agent may not read the log. To allow only that again:

```sh
sudo usermod -aG systemd-journal pocketop
sudo systemctl restart pocketop
```

The power of the processor stays unknown, because only root may read it.

**Windows.** Its account is a member of Performance Log Users and may turn on the provider
`Microsoft-Windows-Kernel-Network`, which measuring network use per process takes. It also has
`SeDebugPrivilege`, because Windows tells nothing else about processes of other accounts. That
privilege is powerful. The account cannot write anywhere but in its own directory.

Even that right does not tell who runs a process of another account. So the agent takes the name from
the environment of the process (`USERNAME` and its folders), and keeps nothing else of it. A process can give a
wrong name there, so on Windows the user is a label and no proof.
