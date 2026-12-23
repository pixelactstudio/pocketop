---
title: Device protocol
description: How the Android app connects to the agent and proves who it is
---

The Android app talks to the agent over a WebSocket inside TLS. After a device has proven who it
is, both sides exchange the messages from `apps/agent/crates/core/src/protocol.rs`. Their
TypeScript types are generated into `packages/protocol`.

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

## Proving who you are

Each device has its own ECDSA P-256 key. On Android it lives in the Keystore and cannot be
exported. The agent sends nothing about the machine until the device has signed a challenge.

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

   `name` has 1 to 64 characters, at least one letter or digit, and no characters that control the
   output or the direction of text. `publicKey` is the uncompressed point: 65 bytes, starting with
   `0x04`. `signature` is ECDSA with SHA-256, DER encoded, over these bytes in this order:

   | Bytes | Content |
   |---|---|
   | `pocketop-v1` | Fixed text |
   | 1 byte | Zero |
   | `pair` or `hello` | The type of the message |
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
     "permissions": { "kill": false, "services": false, "alerts": false },
     "hostName": "workstation"
   }
   ```

   or `{ "type": "denied", "reason": "…" }`, and closes the connection. Reasons are `code` (wrong,
   used or expired), `unknown` (not paired or revoked), `signature`, `limit` (too many attempts)
   and `version` (the agent does not understand the message, or it breaks a rule of this page).

The device sends nothing else until it has the answer. After `welcome`, it sends `Call` and the
agent sends `Message`.

A device that pairs again with the same key keeps its ID and gets the new name and permissions.
So when the connection breaks before `welcome` arrives, pair again with a new link and the same
key.

[protocol-vectors.json](https://github.com/pixelactstudio/pocketop/blob/main/docs/protocol-vectors.json) has a certificate, a key, both signatures with the
bytes they are for, and a link with its parts. The tests of the agent check against it, and those
of the app should too.

## Limits

- Messages before `welcome` are at most 4 KB, after that 64 KB from the device. The agent closes
  the connection when a message is larger, or is no `Call`.
- A wrong code does not use up the right one. Otherwise anyone in the network could keep others
  from pairing, while nobody can guess 16 random bytes.
- An address is blocked for a minute after 10 failed attempts within a minute. During that time it
  cannot pair, but a paired device with a valid signature still gets in, because it may share the
  address with whoever failed.
- At most 8 connections can be waiting to prove who they are. One more pushes out the oldest one
  of the address that has the most.
- A device can have 4 connections. One more pushes out its oldest one.
- The agent sends a ping every 20 seconds, and gives up on a device that is silent for 60. It also
  gives up on a device that takes more than 30 seconds to receive a message.

## Live data

`watch` says what the current screen shows. The agent then sends `update` messages with only what
changed. The first one after each `watch` has everything the screen needs. `watch` with nothing
in it stops them.

Permissions apply per device. A new device may only look, unless an administrator of the machine
chose more when pairing. A request that is not permitted gets `denied`, and is recorded.
When someone changes the permissions of a device on the machine, the agent closes its connections.
The app connects again and gets the new permissions with `welcome`.
