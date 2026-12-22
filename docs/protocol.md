# Protocol for paired devices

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

## Pairing link

```
pocketop://pair?v=1&h=100.64.0.7:7677&f=<fingerprint>&c=<code>&n=<machine name>
```

| Part | Meaning |
|---|---|
| `v` | Version of the link, `1` |
| `h` | Host and port. Can appear more than once. The app tries them in order |
| `f` | SHA-256 fingerprint of the certificate, 32 bytes |
| `c` | Pairing code, 16 random bytes. Works once and expires after 5 minutes |
| `n` | Name of the machine, percent-encoded |

The QR code shows the same text.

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

   `publicKey` is the uncompressed point: 65 bytes, starting with `0x04`. `signature` is ECDSA
   with SHA-256, DER encoded, over these bytes in this order:

   | Bytes | Content |
   |---|---|
   | `pocketop-v1` | Fixed text |
   | 1 byte | Zero |
   | `pair` or `hello` | The type of the message |
   | 1 byte | Zero |
   | 32 bytes | The nonce |
   | 32 bytes | The fingerprint of the certificate |

   The fingerprint ties the signature to this connection, so nobody in between can pass it on.

3. The agent answers:

   ```json
   {
     "type": "welcome",
     "device": "…",
     "permissions": { "kill": false, "services": false },
     "hostName": "workstation"
   }
   ```

   or `{ "type": "denied", "reason": "…" }`, and closes the connection. Reasons are `code` (wrong,
   used or expired), `unknown` (not paired or revoked), `signature`, `limit` (too many attempts)
   and `version`.

After `welcome`, the device sends `Call` and the agent sends `Message`.

## Limits

- Messages before `welcome` are at most 4 KB, after that 64 KB from the device.
- A pairing code is gone after 5 wrong attempts.
- An address is blocked for a minute after 10 failed attempts within a minute.
- At most 8 connections can be waiting to prove who they are.
- The agent sends a ping every 20 seconds, and gives up on a device that is silent for 60.

## Live data

`watch` says what the current screen shows. The agent then sends `update` messages with only what
changed. The first one after each `watch` has everything the screen needs. `watch` with nothing
in it stops them.

Permissions apply per device. A request that is not permitted gets `denied`, and is recorded.
