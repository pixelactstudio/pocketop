---
title: Device protocol
description: How a paired device connects to the agent and proves who it is
---

The Android app talks to the agent over a WebSocket inside TLS, and so does `pocketop web` for the
machines that it reaches this way. For a machine [over SSH](web.md#over-ssh), it runs
[`pocketop api`](api.md) there instead. After a device has proven who it is, both sides exchange the
messages from `apps/agent/crates/core/src/protocol.rs`. Their TypeScript types are generated into
`packages/protocol`.

Bytes are written as base64url without padding.

## Connection

- Address: `wss://<host>:<port>/v1`. The default port is 7677.
- The agent has its own certificate: self-signed, ECDSA P-256, created on first use. The app does
  not check the name, the issuer or the dates. It accepts exactly one certificate: the one whose
  SHA-256 fingerprint (over the DER bytes) it got when pairing.
- Each WebSocket text message is one JSON object. There are no binary messages.
- The request must not have an `Origin` header. Browsers always send one, and web pages have no
  business here. The WebSocket of React Native adds one as well, unless it is told not to.

## Pairing link

```text
pocketop://pair?v=1&h=100.64.0.7:7677&f=<fingerprint>&c=<code>&n=<machine name>
```

| Part | Meaning |
|---|---|
| `v` | Version of the link, `1` |
| `h` | Host and port, percent-encoded. Can appear more than once. The app tries them in order |
| `f` | SHA-256 fingerprint of the certificate, 32 bytes |
| `c` | Pairing code, 16 random bytes. Works once and expires after 5 minutes |
| `n` | Name of the machine, percent-encoded |

Only letters, digits, `-`, `.`, `_`, `~` and the `:` in `h` are not percent-encoded, so an IPv6
address looks like this: `h=%5Bfd7a:115c:a1e0::7%5D:7677`. The QR code shows the same text.

One link can have several machines, with one `m` for each:

```text
pocketop://pair?v=2&m=<fingerprint>,<code>,<host>;<host>,<name>&m=…
```

Each `m` is percent-encoded as a whole, as by `encodeURIComponent`, except that `:`, `,` and `;` stay
as they are. So a name with a space looks like this: `m=<fingerprint>,<code>,100.64.0.7:7677,my%20box`.
The first three commas end the fingerprint, the code and the addresses, so only the name can have more.
A link has at most 64 machines, each with at most 8 addresses. The app and the page of `pocketop web`
make such a link for [several machines](web.md#show-on-another-device), and both read both versions.
A link for one machine is always `v=1`.

## Proving who you are

Each device has its own ECDSA P-256 key. On Android it lives in the Keystore and cannot be
exported. `pocketop web` has one key for each machine, in a file that only its user can read. The
agent sends nothing about the machine until the device has signed a challenge.

1. The agent sends a random challenge of 32 bytes:

   ```json
   { "type": "challenge", "version": 1, "nonce": "…" }
   ```

2. The device answers within 10 seconds. To pair:

   ```json
   { "type": "pair", "code": "…", "publicKey": "…", "name": "Pixel 9", "signature": "…" }
   ```

   Every time after that:

   ```json
   { "type": "hello", "device": "…", "signature": "…" }
   ```

   Or without pairing, because of whose device it is:

   ```json
   { "type": "join", "publicKey": "…", "name": "workstation, browser", "signature": "…" }
   ```

   `name` has 1 to 64 characters, at least one letter or digit, and no characters that control the
   output or the direction of text. `publicKey` is the uncompressed point: 65 bytes, starting with
   `0x04`. `signature` is ECDSA with SHA-256, DER encoded, over these bytes in this order:

   | Bytes | Content |
   |---|---|
   | `pocketop-v1` | Fixed text |
   | 1 byte | Zero |
   | `pair`, `hello` or `join` | The type of the message |
   | 1 byte | Zero |
   | 32 bytes | The nonce |
   | 32 bytes | The fingerprint of the certificate |

   The nonce ties the signature to this connection, and the fingerprint to this machine, so
   nobody can use it again or pass it on.

3. The agent answers:

   ```json
   {
     "type": "welcome",
     "device": "…",
     "permissions": {
       "kill": false,
       "services": false,
       "alerts": false,
       "logs": false,
       "settings": false,
       "invite": false
     },
     "hostName": "workstation",
     "level": 9,
     "hosts": ["100.64.0.7:7677", "192.168.1.5:7677"]
   }
   ```

   or `{ "type": "denied", "reason": "…" }`, and closes the connection. Reasons are `code` (wrong,
   used or expired), `unknown` (not paired or revoked), `signature`, `limit` (too many attempts),
   `stranger` (`join` from nobody who may) and `version` (the agent does not understand the message,
   or it breaks a rule of this page).

`hosts` are the addresses where the device can reach the machine now, in the networks that it uses, at
most 8. The app and `pocketop web` keep them for the next connection, so they also find the machine
after an address has changed.

The agent lets a `join` in when the connection comes in through the interface of Tailscale, and
Tailscale says that the device belongs to somebody in [`[people]`](configuration.md#people) of the
config file. It gets the rights that are there. The agent adds nothing to its list of paired devices:
the device sends `join` every time, and gets the same ID. A key that is paired gets in with the rights
of its pairing instead. An agent below level 9 does not know `join`, and answers `version`.

The device sends nothing else until it has the answer. After `welcome`, it sends `Call` and the
agent sends `Message`.

A device that pairs again with the same key keeps its ID and gets the new name and permissions.
So when the connection breaks before `welcome` arrives, pair again with a new link and the same
key.

[protocol-vectors.json](https://github.com/pixelactstudio/pocketop/blob/main/docs/protocol-vectors.json) has a certificate, a key, the bytes that `pair`,
`hello` and `join` sign, signatures for the first two, and a link with its parts. The tests of the
agent check against it, and those of the app should too.

## Levels

The agent hangs up when it gets a request that it does not know. So `welcome` says with `level` what
it understands, and the device asks for nothing newer. An agent without `level` has level 1. A right
that is missing in `permissions` is one that this agent does not know, and counts as `false`.

| Level | Adds |
|---|---|
| 1 | Everything that is not listed below |
| 2 | The requests `usageOver`, `runs`, `processDetails`, `logs`, `logActivity`, `names`, `recording` and `setRecording`. `fans`, `busiest` and the names of `services` in `watch`. The metrics `cpu.watts` and `fan.rpm` |
| 3 | The requests `telemetry`, `setTelemetry` and `telemetryReport` |
| 4 | The metrics `disk.busy_percent` and `disk.inodes_used_percent` |
| 5 | The request `why` |
| 6 | The request `whyAt` |
| 7 | The metrics `battery.health_percent` and `battery.cycles` |
| 8 | The metrics `disk.failing` and `disk.wear_percent` |
| 9 | The message `join`, and `hosts` in `welcome`. The right `invite`, with the requests `devices`, `revoke` and `pair`. `networks` of `pair`. `fingerprint` in `status` |

A field that is missing in an answer is one that this agent does not know. So an agent without
`utcOffset` in `status` does not say how far its local time is ahead of UTC, and nobody can say when
its quiet hours are on another clock.

## Limits

- Messages before `welcome` are at most 4 KB, after that 64 KB from the device. The agent closes
  the connection when a message is larger, or is no `Call`.
- A wrong code does not use up the right one. Otherwise anyone in the network could keep others
  from pairing, while nobody can guess 16 random bytes.
- An address is blocked for a minute after 10 failed attempts within a minute. During that time it
  cannot pair or join, but a paired device that says `hello` with a valid signature still gets in,
  because it may share the address with whoever failed.
- The agent remembers the last 64 devices that came without pairing, to list them.
- At most 8 connections can be waiting to prove who they are. One more pushes out the oldest one
  of the address that has the most.
- A device can have 4 connections. One more pushes out its oldest one.
- The agent sends a ping every 20 seconds, and gives up on a device that is silent for 60. It also
  gives up on a device that takes more than 30 seconds to receive a message.

- `history` and `usageOver` have at most 500 points per series, and `usageOver` at most 10 names.
  `other` is no name there. `runs` has at most 200 entries.
- `logs` has at most 1000 lines and about 1 MB, and cuts a message after 2000 bytes. It gets 8
  seconds. When that is not enough, the answer has the newest lines that were found until then, or
  it fails when there were none. `logActivity` covers at most 24 hours, and fails when it takes
  longer than 8 seconds. A device has one of the two at a time, and the next one waits.
- `processDetails` needs `started`. It lists at most 1000 files, 1000 ports and 1000 connections, and
  cuts the command line after 64 KB. `fileCount` and `connectionCount` say how many there are. A
  device has one at a time, and the next one waits.
- `names` takes at most 50 addresses and 2 seconds. An address that got no answer until then has no
  name, but asking again later can bring it. The agent remembers an answer for 10 minutes, also that
  there is no name. It looks up at most 8 addresses at a time for one device.
- `names` only answers for addresses that the agent has given out before, in `processDetails` or in
  `usage` by remote address. All others have no name, and so has text that is no address, such as `other`.

## Changing what is recorded

`setRecording` carries all values twice: `from` as the device got them with `recording`, and `values`
as they should be. When `from` is not what counts now, somebody else was faster, and the request fails
without a change. Then ask for `recording` again, and show the new values before anything is sent.
Otherwise an old screen could undo a longer time, which deletes history.

## Live data

`watch` says what the current screen shows. The agent then sends `update` messages with only what
changed. The first one after each `watch` has everything the screen needs. `watch` with nothing
in it stops them.

`watch` can also name up to 50 `services`. The updates then have only those, and a change of another one
does not send them. A named one that is not there is missing. An older agent ignores the names and sends all.

`busiest` is for a screen that does not list all processes: the six programs that use the most CPU,
memory, disk and network, each of them once. While nobody watches `processes`, it is read at most
every 3 seconds.

Permissions apply per device. A new device may only look, unless an administrator of the machine
chose more when pairing. A request that is not permitted gets `denied`, and is recorded.

| Right | Needed for |
|---|---|
| `kill` | `kill` |
| `services` | `restartService` |
| `alerts` | `setRule`, `removeRule`, `switchRule`, `setReceiver`, `removeReceiver`, `testReceiver`, and `setRecording` when it changes `quietHours` |
| `logs` | `logs`, `logActivity` |
| `settings` | `setRecording` when it changes anything else, and `setTelemetry` when it turns something on. Turning it off needs no right |
| `invite` | `devices`, `revoke` and `pair` |

A `setRecording` that changes both needs both rights.

A device with `invite` gets a link with `pair`, which gives at most the rights that it has itself, in
the networks that it uses itself, whatever `route` and `networks` say. `revoke` only removes a device
that may do no more than it. No device can change rights. See
[Security](security.md#letting-other-devices-in).

`processDetails` and `names` need no right. The first shows what belongs to a process that the device
sees anyway, and the second only names addresses that it could already see. Programs on the machine
cannot send `processDetails`, `logs` and `logActivity`: the agent sees more than its user may. For them,
[`pocketop api`](api.md#look-closer) answers these itself, with the rights of the user.

When someone changes the permissions of a device on the machine, the agent closes its connections.
The app connects again and gets the new permissions with `welcome`.
