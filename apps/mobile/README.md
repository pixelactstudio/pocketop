# Pocketop for Android

Shows the machines that run Pocketop, and connects to them directly while the app is open. There is no
server in between.

## Run a development build

Needs Node 24, pnpm, JDK 17 and the Android SDK, with a phone or an emulator connected.

```sh
pnpm install
cd apps/mobile
pnpm android   # builds, installs and starts the app
pnpm start     # later, when only TypeScript has changed
```

Expo Go does not work, because the app has its own native module. `android/` is generated: change
`app.json` instead, then run `pnpm exec expo prebuild`.

Without the Android SDK, take the APK from the **Mobile** workflow on GitHub. It is signed with a public
debug key, so it is only good for testing.

## Check

```sh
pnpm lint
pnpm test
cd android && ./gradlew :pocketop-link:testDebugUnitTest   # after a prebuild
```

## Where things are

| | |
|---|---|
| `modules/pocketop-link` | TLS with the pinned certificate, the key in the Keystore, the handshake |
| `src/lib` | Protocol, live data, formatting. No React, so Node tests it directly |
| `src/machines.ts` | The paired machines: saved, and connected while the app is open |
| `src/app`, `src/ui` | Screens and what they share |

The protocol is in [docs/protocol.md](../../docs/protocol.md).
