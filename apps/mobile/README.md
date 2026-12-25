# Pocketop for Android

Shows the machines that run Pocketop, and connects to them directly. There is no server in between.
While the app is closed, it reads them from time to time for its notifications and widgets, when there
are any.

## Run a development build

Needs Node 24, pnpm, JDK 17 and the Android SDK, with a phone or an emulator connected.

```sh
pnpm install
cd apps/mobile
pnpm android   # builds, installs and starts the app
pnpm start     # later, when only TypeScript has changed
```

Expo Go does not work, because the app has its own native modules. `android/` is generated: change
`app.json` instead, then run `pnpm exec expo prebuild`.

Without the Android SDK, take the APK from the **Mobile** workflow on GitHub. It is signed with a public
debug key, so it is only good for testing.

## Check

```sh
pnpm lint
pnpm test
cd android && ./gradlew :pocketop-link:testDebugUnitTest :pocketop-phone:testDebugUnitTest   # after a prebuild
```

## Where things are

| | |
|---|---|
| `modules/pocketop-link` | TLS with the pinned certificate, the key in the Keystore, the handshake |
| `modules/pocketop-phone` | What needs Android itself: reading in the background, messages, the lock, widgets, clipboard |
| `src/lib` | Protocol, live data, formatting. No React, so Node tests it directly |
| `src/machines.ts` | The paired machines: saved, and connected while the app is open |
| `src/phone.ts` | Tells Android what to show in messages and widgets, and reads for them in the background |
| `src/lock.tsx`, `src/open.ts` | The lock with the fingerprint. What opens by itself, such as the page of a link, goes through `open.ts` and waits there while the app is locked |
| `src/app`, `src/ui` | Screens and what they share |

The protocol is in [docs/protocol.md](../../docs/protocol.md).

## While the app is closed

`ReadingWorker.kt` runs as often as the settings say, 15 minutes at first, when the phone has a network
and either notifications are on or a widget exists. It starts the task in `src/background.ts` in the
JavaScript of the app, without a screen, and ends it after a minute at the latest. While the app is on
the screen, it does nothing.

Android can hold that work back, so there are more ways to a reading. Only one runs at a time, and none
when the values are new enough:

| | |
|---|---|
| The work that repeats | Its next turn is counted from the last reading, also from when the app left the screen |
| The widgets | Android wakes them every half hour. When the values are due, they ask for a reading that also runs while the battery saver is on, since Android 12 |
| A tap on the time of a widget | At once, whatever the settings say |

`Held.kt` finds out what holds the app back, for the page of the notifications.

To keep a reading small, it asks for the curves of a day only once an hour, a machine that did not
answer three times gets longer pauses, and only widgets that show something else are drawn.

To see it at once, use a release build, because a development build needs Metro and its launcher for
the JavaScript. Close the app. WorkManager refuses to run before its time has come, so on an
emulator put the clock forward first:

```sh
adb root && adb shell settings put global auto_time 0
adb shell 'date @$(( $(date +%s) + 960 ))'
adb shell dumpsys jobscheduler | grep "JOB.*app.pocketop"   # the number of the job stands after the last /
adb shell cmd jobscheduler run -f -n androidx.work.systemjobscheduler app.pocketop <number>
```

## Widgets

JavaScript writes everything that the widgets show into `widgets.json`, with the words ready
(`src/lib/widgets.ts`). Kotlin draws them from that file alone, in `modules/pocketop-phone`:

| | |
|---|---|
| `widgets/WidgetData.kt` | Reads the file |
| `widgets/Looks.kt` | Decides what each widget says, in every state. Also explains each value |
| `widgets/Layouts.kt`, `widgets/Drawing.kt`, `widgets/Pictures.kt`, `res` | Place and draw it. Nothing else has to change for another look. All text is drawn into pictures, because widgets cannot use the fonts of an app |
| `widgets/WidgetSettings.kt` | Which machine and value each widget shows. The page for that is `src/app/widget.tsx` |

`src/test/resources/widgets.json` is a sample of the file. Both the tests in TypeScript and those in
Kotlin use it, so change it together with the form.
