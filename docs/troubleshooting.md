---
title: When something is wrong
description: What to do when the agent, a number, an alert or a face does not do what it should
---

Three commands answer most questions:

```sh
pocketop status             # does the agent run, and what does it miss?
sudo pocketop config check  # is there a mistake in the config?
journalctl -u pocketop      # what did the agent say? On Windows: agent.log in its state folder
```

On Windows, leave out `sudo` and use a terminal that runs as administrator.
[Install](install.md#when-something-is-wrong) says where the log is on each system.

## The agent

| What you see | Why, and what to do |
|---|---|
| History and Alerts are empty, and the interface says that there is no agent | It is not installed or stopped. `pocketop install`, or `pocketop start` |
| You may not use the agent | Only the user who installed it and administrators may. Run `sudo pocketop install` once as the user who shall use it |
| The agent has another version and answers in another form | The program was updated, but the service still runs the old one. `sudo pocketop install` updates it |
| `status` says that the config has a mistake | The old settings are still in use. `sudo pocketop config check` shows the line |
| `status` says that the machine was not read for some minutes | A disk or a driver hangs, often a network drive that has gone |
| `status` says that the machine has the certificate of another one | It was cloned, or the system got another ID, as after restoring a backup. The message says which files to delete for each case |

## Numbers

| What you see | Why |
|---|---|
| A process uses more than 100% | It is percent of one core. Three busy cores are 300% |
| Memory is lower than in another tool | The file cache does not count as used. See [Calculations](calculations.md#memory) |
| Everything is zero for a moment | A rate needs two readings. The next one has it |
| No network use per process | `status` says why. Without the agent it cannot be measured, and Linux needs 5.11 or newer |
| A program crashed, and no event says so | Linux needs 5.11 or newer. A Mac writes its reports some seconds later, and only administrators may read those of programs of the system. A program that notices its error and ends by itself did not [crash](how-it-works.md#how-programs-end) |
| Most network use belongs to a proxy on this machine | It passes everything on for the others. Connections of the machine to itself are left out, so only the proxy is seen, which talks to the outside |
| No containers, or no names | The agent may not ask Docker until you allow it with `sudo pocketop setup --docker`. The interface uses your own rights, so your user has to be in the group `docker` |
| No fans, or no temperature of the processor, on Windows | Windows gives them only to drivers. [LibreHardwareMonitor](install.md#sensors-on-windows) has one, and Pocketop can read from it |
| `status` says that it cannot read LibreHardwareMonitor | It has to run, with **Remote Web Server** on, port 8085 and no password |
| A graphics card without values | It sleeps, and reading it would wake it and drain the battery |
| The health of a disk is not known | On Linux, UDisks2 has to run, and to be 2.10 or newer for NVMe drives. Some drives tell nothing. See [disk health](calculations.md#disk-health) |
| A gap in the history | The machine was off or asleep, or the agent did not run |

## Alerts

| What you see | Why, and what to do |
|---|---|
| No message, although an alert is firing | Without a [receiver](alerts.md#receivers) it is only on the screen. `pocketop alerts test <receiver>` tries one |
| It comes late | A rule waits for the time in `for`, so that a short peak is no alert |
| It comes only once | `cooldown` is the time until the next message about the same thing |
| Not at night | `quiet_hours`. Critical ones come anyway |

## Faces

| What you see | Why, and what to do |
|---|---|
| The built-in interface opens instead | The message on it has the reason. `pocketop face list` checks them all |
| There is no face with this name | The folder needs a `face.toml` directly inside, not one folder deeper. The archive of the ready-made ones belongs into `faces` itself |
| Cannot start the program | It is not installed, not in the search path, or may not be run. On Linux and macOS, `chmod +x` allows it |
| Someone else than root can change it | With `sudo`, only faces that nobody but root can change are opened. Use `sudo pocketop --face default` |
| It opens in a window of its own on Windows | The terminal was opened as administrator, and a face does not get these rights. In any other terminal, it opens right there |
| Made for another version of the data | Update Pocketop or the face, as the message says |
| The terminal is broken afterwards | Type `reset` and Enter, also when you do not see it. It is a mistake in the face |
| History and alerts are missing in it | They need the agent. See above |

More for those who make one: [Find mistakes](build-a-face.md#find-mistakes).

## AI agents

| What you see | Why, and what to do |
|---|---|
| Your AI agent does not think of Pocketop | It reads its memory only at the start of a session, so open a new one. Then ask it which file it reads, and look whether [the text](ai-agents.md#the-text) is in there |
| It says that it cannot reach the agent, but in your terminal it works | It runs commands [in a sandbox](ai-agents.md#what-you-should-know) or as another user |
| It takes "agent" for itself | The agent in the messages of Pocketop is the service in the background. Tell it so |

## Adding a machine

| What you see | Why, and what to do |
|---|---|
| The machine lets only paired devices in | Run `sudo pocketop devices trust` on it, or pair with `pocketop pair`. A computer with tags in Tailscale belongs to nobody there, so from such a computer, pair. When the machine to add has tags, write [`[people]`](configuration.md#people) on it yourself. An old Pocketop there needs an update |
| A machine of your Tailscale is not offered | It has to be on, and its agent has to listen on port 7677. It does that only when a device is paired or somebody is in [`[people]`](configuration.md#people): run `sudo pocketop devices trust` there |
| SSH does not let you in | Try `ssh me@server` in a terminal on the computer of the page. To log in with a key, run `ssh-copy-id me@server`, with `-p 2222` for another port. A host key that has changed is refused: find out why, then `ssh-keygen -R server` |
| `pocketop` is not found over SSH | `ssh` looks only where a command without a login looks. `ssh me@server pocketop --version` shows it. `~/.local/bin`, where the program goes without the agent, is often missing there, and so is `/usr/local/bin` on a Mac. Add the folder to `PATH` in `~/.zshenv` or `~/.bashrc` there, or [install](install.md) Pocketop for the whole machine |
| A phone paired at home does not find the machine elsewhere | Both need Tailscale. The phone learns only the addresses of the networks that it was paired for: run `pocketop pair` again, and choose **Both** |

## The page in the browser

[When it does not work](web.md#when-it-does-not-work) has the messages of the page and of `pocketop web`.

## The phone

[When it does not connect](android.md#when-it-does-not-connect) has the messages of the app.

## Still wrong?

```sh
sudo pocketop report  # on Windows without sudo, in a terminal that runs as administrator
```

This writes `pocketop-report-<number>.txt` into the current folder: version, system, status, settings and the
last lines of the log of the agent. Without administrator rights, it works too, and says what is missing.

It is made to be public. So it leaves out passwords and tokens, network addresses, command lines, and the
names of the machine, users, devices, receivers and alert rules, and it only counts lines of the log that can
name processes or services. Nothing is sent. Read it first, because no program recognizes every name, and
then paste it into an [issue](https://github.com/pixelactstudio/pocketop/issues/new/choose).
