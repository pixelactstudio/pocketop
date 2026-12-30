# How people and machines connect: review and architecture

Draft of 2026-12-30. **Steps 0 and 1 of section 6 are built**, on the same day; the docs in `docs/` say how they
work, and where the two differ, the docs are right. The other steps are not built. It covers how machines are found and
reached, who may do what, and what is written down about it, from one person with a laptop to a company
with hundreds of servers.

**How it was checked**

- *Read*: the code and docs of this repository.
- *Measured*: run on 2026-12-30.
- *Docs*: read in the documentation or source of the other product, not tried.
- *Open*: has to be tried before we build on it.

## 1. The answer in short

Today one thing, **pairing**, answers four questions at once: how to reach a machine, who is asking, what
they may do, and which machines there are. So everything has to be repeated for each pair of machine and
screen.

Take the four apart:

| Question | Name here | Who can answer it |
|---|---|---|
| How do I get to the machine? | **Path** | Local network, any VPN, SSH, a station |
| Whose device is this? | **Person** | You (when pairing), Tailscale, the system's own accounts, later a company sign-in |
| What may they do? | **Rights** | Only the machine itself, always |
| Which machines are there? | **Finder** | Your other devices, SSH config, Tailscale, a list |

Tailscale is then one provider that can answer three of them. Another product answers those that it can.
Nothing else in Pocketop knows its name.

Three rules hold everywhere:

1. **Each machine decides for itself.** No account, and no server that has to run. If everything else is
   down, each machine still knows who may do what.
2. **Each device keeps its own key, and checks the machine's certificate.** A provider can say *whose* a
   device is. It never replaces the key. When a provider does not answer, nobody gets more rights.
3. **Every right is given on purpose.** Finding a machine never lets anybody in.

## 2. What exists today

The base is good and stays: keys per device, pinned certificate, one place that decides about rights
(`Access::allows`), rights per device, refusals recorded, no open port before the first pairing.

### Gaps found

| # | Gap | Evidence | Hurts |
|---|---|---|---|
| 1 | Pairings are machines × screens | Read: each client has its own list and keys | Everybody |
| 2 | A pairing holds the addresses of one network only. Paired at home over the local network, it does not work on the road | Read: `Remote::pair` | Single user, home lab |
| 3 | Only two networks have a name: `Route` is `Tailscale` or `Lan`. WireGuard, NetBird, ZeroTier work only as the *one* interface in the config file | Read: `remote/src/lib.rs`, `interface.rs` | Home lab, company |
| 4 | A server with only a public address cannot be paired. This refusal is right, but there is no other way | Read: `interface.rs` | Single user with a rented server |
| 5 | One local user per machine, plus root | Read: `pocketop.socket` | Teams |
| 6 | Installed with Ansible, the owner is Ansible's own user (`SUDO_UID`), or root. No option changes that | Read: `install/linux.rs`, `invoking_user` | Fleets |
| 7 | Nobody can be let in ahead of time. Each pairing needs a person within five minutes | Read: `gate.rs` | Fleets |
| 8 | The log knows a device name that the device chose, not a person | Read: `agent.rs`, `who` | Teams |
| 9 | Ending a process or restarting a service on the machine itself is not recorded by Pocketop | Read: `tui/src/api.rs`, `tui/src/lib.rs` | Teams |
| 10 | At most 100,000 events are kept, of all kinds together. A machine with many containers can push out what devices did before the promised 30 days | Read: `store/src/write.rs` | Company |
| 11 | A cloned machine or image has the same certificate, and lets the same devices in | Read: `identity.rs`, nothing compares the machine | Proxmox templates, cloud images |
| 12 | The page takes 128 live connections, one per machine and tab | Read: `web/src/lib.rs`, `MAX_LIVE` | More than about 100 machines |
| 13 | When a machine dies, only an outside heartbeat service notices. The app has no such notification | Read: docs, `notifications.ts` | Everybody |
| 14 | On the largest servers the history says "other" too often, see below | Measured | Large servers |
| 15 | No build for musl or older glibc, so no RHEL 8, Ubuntu 20.04, Debian 11, Alpine or most NAS systems. No container image. No 32-bit ARM | Read: `build.yml`, `install.md` | Home lab, company |
| 16 | No iPhone app. The page works there only over Tailscale, without notifications | Read: docs | Single user |

### Large servers, measured

The store was fed a simulated day of a machine, with all other limits as they are. `PROCESSES = 512`,
`APPS = 256` and `REMOTES = 100` in `blob.rs` are the most that one interval lists.

| Processes, of them busy | History per day | Work for the database | CPU time that ends up in "other" |
|---|---|---|---|
| 500, 250 | 38 MB | 0.002% of a core | 5% |
| 2,000, 800 | 74 MB | 0.006% | 37% |
| 5,000, 2,500 | 120 MB | 0.023% | 70% |

The work spreads unusually evenly here, so a real server does better: usually few programs do most of it.
The totals are always right, only the names of the small ones are missing.
But cost is no reason for these limits, they can be several times higher, and become a setting under
`[history]`. Not measured: reading a real
machine with that many processes, and the screens with 100 cores or more.

### What already works, and nobody knew

`ssh carbon pocketop api` gave alerts and status of the second machine in **0.15 s**, with the version of
today and no change (measured). The page already runs `pocketop api` as a child process for its own
computer. So another machine over SSH is nearly the same code with another command.

This closes gap 4, and most of 5, 7 and 9 for everybody who has SSH: no VPN, no open port, the company's
own accounts, keys and jump hosts, and the person's own rights on that machine.

## 3. The architecture

```mermaid
flowchart LR
  subgraph screens [Your screens]
    phone[Phone]
    page[Page in the browser]
    terminal[Terminal]
  end
  subgraph ways [Paths]
    lan[Local network]
    vpn[Any VPN]
    ssh[SSH]
    station[Station, optional]
  end
  subgraph machine [Each machine]
    gate[Gate: which device?] --> person[Person: whose is it?] --> rights[Rights: what may they do?] --> log[Trail: who did what]
  end
  screens --> ways --> gate
  providers[Providers: Tailscale, system accounts,<br/>company sign-in, others] -.-> person
```

### 3.1 Paths

A machine is **one entry with several paths**, tried from best to worst. It is recognised by its
certificate, never by its address, so the same machine at home and on the road is one.

| Path | How it gets there | Can say who it is |
|---|---|---|
| Any private network or VPN | The agent listens on that interface, as today | Only if a provider for it exists |
| SSH | The page or terminal runs `ssh <host> pocketop api`. Not in the phone app | Yes, the account on that machine |
| Station | The machine connects outwards to a station of yours | Yes, through the station |

- SSH with a password: the page asks for it and hands it to `ssh` (`SSH_ASKPASS`), keeps it in memory only,
  and never writes it down. It offers to set up a key instead. The same way shows the question about an
  unknown host key and codes of a second factor. *Open*: not tried yet.
- The agent offers **every** private interface when pairing, by its name. `interface` in the config becomes
  a list. The words `tailscale` and `lan` stay.
- After pairing, the machine tells the device its addresses in all networks where it listens.
- A public address stays refused. SSH or a VPN is the answer there, and the message says so.
- Never decide by address range which VPN it is: Tailscale, NetBird and Cloudflare Mesh use overlapping
  ranges (docs).

### 3.2 People

One section in the config file. What you do by pairing or in the app lands in a file of the agent, the same
way as alert rules today. The config file wins.

```toml
[people.maya]
is = ["tailscale:maya@example.com", "local:maya", "key:MFkwEw…"]
may = ["look", "logs", "services"]
services = ["nginx", "php*"]        # only these
until = "2027-03-31"                # for a guest or contractor

[people.dashboard]
is = ["key:MFkwEw…"]
may = ["numbers"]
```

- `is` says how to recognise somebody. Whichever way Maya comes, she is Maya, in the rights and in the log.
- `key:` is for machines that nobody visits: it works like `authorized_keys` of SSH, so Ansible can write it
  before anybody has connected.
- `local:` is an account of the system, or a group as `local:@ops`. The system vouches for it.
- **For one person none of this shows up.** You are the only entry, with all rights, made by `install`.

| Right | New? | |
|---|---|---|
| `numbers` | new | Graphs only: no processes, command lines or addresses. For a wall display, family, or where watching colleagues is a legal question |
| `look` | | As today |
| `kill`, `services`, `alerts`, `logs`, `settings` | | As today. `services` can be limited to names |
| `invite` | new | Let further devices in and remove them, with at most one's own rights |

The app and page show three choices: **Only look**, **Everything**, **Choose**. No roles, no approvals.

### 3.3 Add once, see everywhere

Four ways, all with the same result: this device has a key at each machine.

1. **Share my machines.** A device that has them picks all or some, and makes one link or QR code. Behind it, it asks each
   machine for an ordinary one-time code, which takes the right `invite`. The new device opens the link and
   pairs with all of them. Works with every network, and without any provider.
2. **Found in your network.** The page lists what a finder knows: "3 machines in Tailscale: Add all". With
   Tailscale on both sides and allowed on the machine, no code is needed.
3. **From SSH.** The page lists the hosts of `~/.ssh/config`.
4. **From a list.** `pocketop identity` prints the address and fingerprint of a machine. A page can import a
   file of them, for fleets.

The way back is as short: **remove a device everywhere** asks each machine to forget it. One that is off is
asked again when it is back, and the page says which ones are still open.

Each page has its own list, so two pages can show different machines. A page can also hide the machine that
it runs on, which is always in its list today.

Sharing is one act, not a sync. In Syncthing, where it goes on, removed devices come back (docs).

### 3.4 Providers

A provider is one file that can answer up to three questions. Each is optional.

```rust
/// Whose device is at the other end? Nothing when it cannot say.
fn person(peer: SocketAddr, local: SocketAddr) -> Option<Person>;
/// The machines it knows. A hint for a list, never a reason to trust one.
fn machines() -> Vec<Found>;
/// The interface to listen on.
fn interface(all: &[Interface]) -> Option<&Interface>;
```

`Person` has the provider, an ID that never changes, a name to show, and how sure it is: a person, or only
a machine. What only knows a machine can never match a person.

| Product | Path | Person | Finder |
|---|---|---|---|
| Tailscale, Headscale | yes | **person** | yes |
| NetBird | yes | only the machine, a person needs its management server | yes |
| Nebula 1.12 | yes | its certificate, with groups | partly |
| WireGuard, ZeroTier | yes | no | no |
| SSH | yes | **the system's account** | from its config, without online state |
| Company sign-in (OIDC: Entra, Google, Keycloak, Authentik) | no | **person, with groups** from most | no |
| Cloudflare Access, Teleport, Twingate | only through a station, their proxy hides the certificate | **person**, signed | no |
| Plain local network | yes | no | can be asked by broadcast, but anybody can answer |

All from docs. All of them fit in four shapes: *ask the local program of the network*, *a signed statement
from a front door*, *something that the client presents*, and *only a key*. So a fifth product needs no
change of the design.

**For products we never heard of**: a provider can also be any program, as a [face](../docs/faces.md) is.
The agent runs it with the address and reads a name from its output. Only the config file can set one.

Rules for each provider:

- It is believed only for connections on its own interface.
- It is asked again for each connection, and every few minutes while one is open. So whoever is removed
  there loses access here.
- It is off until an administrator allows it on that machine, with one question in `pocketop setup`.

### 3.5 The trail

Every action has: when, which **person**, how they were recognised, which device, from where, what, and
whether it worked or was refused.

- Kept apart from other events, so nothing pushes it out, at least 30 days.
- Actions on the machine itself are in it too, with the account that the system names.
- One line per entry goes to the system log, in a fixed format. Companies collect that log already, so the
  trail leaves the machine without a feature of ours.
- It is a **record, not a proof**: root can always act without Pocketop. Only a copy on another server is
  safe from root. We say so in the docs.

### 3.6 The station, optional

For most people the answer is: you do not need one. It is `pocketop web`, run as a service on any machine
that is always on, such as a Raspberry Pi. It adds what only something always on can do:

- It **notices when a machine is silent**, and sends an alert.
- Machines that may only connect **outwards** connect to it.
- One address for a team, with sign-in through Tailscale or the company.
- It passes on *who* asks, and the machine records that person. The machine gives the lower of the rights
  of both, so a stolen station is not a master key.

It stores no history and no rights of others. When it is down, all else works as before.

It is also where most of the risk is, so it comes last and is built only when people ask.

## 4. Everybody's case

| Who | Case | Today | With this |
|---|---|---|---|
| **One person** | New laptop, 4 machines | 4 pairings | One link, or Add all |
| | At home and on the road | Pair again for the other network | One machine, several paths |
| | Rented server, no VPN | Not possible | SSH |
| | No Tailscale at all | Local network only | Local network, any VPN, SSH |
| | Phone lost | Revoke on each machine | Remove everywhere, from any other device with `invite` |
| | Last device lost | Pair again on the machine | The same, or SSH |
| | iPhone | Page over Tailscale | The page over any path of a station. No app |
| **Home lab** | Raspberry Pi without a screen | Works over SSH and `pair` | Add from SSH |
| | Several networks at home | One interface | All that you choose |
| | Template or clone in Proxmox | Clones share one identity | Each gets its own, with a notice |
| | NAS, Alpine, containers | Mostly not | Static build and container image |
| | A server dies at night | Only with an outside service | Station |
| | Family may see the graphs | Sees all processes too | `numbers` |
| **Large server** | 5,000 processes | Too much in "other" | Higher limits |
| | Many admins | One user and root | Each with their own account |
| | One may restart only nginx | All services or none | `services = ["nginx"]` |
| **Company** | 200 machines by Ansible | No | People and keys in the config file |
| | Somebody joins | Pair with each machine | One entry, or a group |
| | Somebody leaves | Revoke on each machine | Gone with their account, or with the entry |
| | Who restarted the database? | A device name | A person, also for work on the machine |
| | Keep the log for a year, elsewhere | Not offered | In the system log, collected as usual |
| | Contractor for two weeks | Remember to revoke | `until` |
| | Only outgoing connections | No | Station |
| | Company sign-in | No | At the station |
| | Remote access forbidden | `enabled = false` | The same, and `pair = "never"` keeps only what is in the file |
| | No internet at all | Works, updates by hand | The same |

## 5. What stays out, on purpose

- An account with us, or a relay of ours.
- Roles, approval steps, a central place that holds everybody's rights.
- A remote terminal, configuration of servers, or anything else that makes a control panel of it.
- Machines that control each other.
- Tamper-proof logs. That takes another server, and those exist.
- Monitoring of Kubernetes clusters, web addresses or databases.

Other tools are better at these, and each would weaken the promise of being small and safe.

## 6. The order

Each step is useful alone, and none has to be undone for the next one.

| Step | What | Closes |
|---|---|---|
| **0. Repairs** | Own identity for clones, a trail that nothing pushes out, `install --owner`, higher limits in the history, more than 128 connections | 6, 10, 11, 12, 14 |
| **1. Your machines** | Several paths per machine, all private networks, SSH, the link for all machines, Tailscale as finder and person, remove everywhere | 1, 2, 3, 4 |
| **2. People** | `[people]`, names in the log, local accounts and local actions, `numbers`, limits for `services`, `until` | 5, 8, 9 |
| **3. Fleets** | `key:` entries, `pocketop identity` and import, tags on the page | 7 |
| **4. Station** | Silent machines, outgoing connections, company sign-in, providers as programs | 13 and parts of 16 |

**Builds** run beside these steps and depend on none of them (gap 15): a build against an older glibc for
RHEL 8, Debian 11 and Ubuntu 20.04, a static one for Alpine and NAS systems, 32-bit ARM, a container image,
and a page in the docs on building from source for each system. The static one cannot load the library of
NVIDIA, so it does not replace the normal build. Older kernels have no network use per process.

The shape of `people` is fixed in step 1 already, because devices that come through Tailscale need it.

## 7. Risks and what has to be tried first

| Risk | What to do |
|---|---|
| Tailscale on Windows may refuse the account of the agent while a user is connected (docs) | Try it before step 1. If so, Windows falls back to the link for all machines |
| Tailscale from the Mac App Store does not answer another account (docs) | The same |
| Asking Tailscale from the agent's own account on Linux | Its socket is open to all accounts (docs, and seen here), but it was not tried with that account |
| Tailscale says that its output can change | Read only four fields, and treat anything odd as "nobody" |
| A provider names the owner of a **device**, not who sits at it, nor which program | Say it where one allows it. Look only, until an administrator gives more |
| `invite` lets a stolen phone let others in | Never more rights than it has, always in the trail, off by default for all but the owner |
| Over SSH, `pocketop api` does not say which version of the protocol it speaks | Add it to its first message |
| Going back to an older version | It must still read `devices.json`: only add fields, and no new values in `route` |
| Newer Android versions ask for a permission to use the local network (docs) | Plan it with the next target version |

## 8. Decisions

The answer to all three was yes on 2026-12-30.

1. Is this the direction: each machine decides, providers only vouch, no account and no relay?
2. May a Tailscale account be enough to **look** at a machine, once its administrator has allowed that there?
3. Is the station last, and only on demand?
