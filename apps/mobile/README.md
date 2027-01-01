# Pocketop for Android

Shows the machines that run Pocketop, and connects to them directly. There is no server in between.
While the app is closed, it reads them from time to time for its notifications and widgets, when there
are any. Only [usage data and crash reports](#usage-data-and-crash-reports) go anywhere else.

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

## Version

The release process sets `version` in `app.json`, and nightly builds pass theirs to the **Mobile**
workflow. `plugins/with-version-code.js` makes the `versionCode` of Android from it. A release build
looks for newer releases, and a nightly build for newer nightly builds. To try an update,
build with a lower version. A build with the debug key can download the release, but Android refuses to
install it over itself.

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
| `modules/pocketop-phone` | What needs Android itself: reading in the background, messages, the lock, widgets, clipboard, installing an update, whether Tailscale is on, where the fold of a foldable phone is |
| `src/lib` | What needs no React, so Node tests it directly. Here: notifications, widgets, settings and the rest of what is about the phone |
| [`packages/client`](../../packages/client/src) | The connection, live data and formatting, which other clients can share |
| `src/machines.ts` | The paired machines: saved, and connected while the app is open |
| `src/phone.ts` | Tells Android what to show in messages and widgets, and reads for them in the background |
| `src/telemetry.ts`, `src/machine-telemetry.ts` | Usage data and crash reports of this app, and the switches of the machines |
| `src/update.ts` | Asks GitHub for the latest release each time the app is opened. `Updater.kt` downloads and installs it, and keeps what came of it until the next start |
| `src/lock.tsx`, `src/open.ts` | The lock with the fingerprint. What opens by itself, such as the page of a link, goes through `open.ts` and waits there while the app is locked |
| `src/lib/news.ts`, `src/ui/news` | What is new, and its pictures, which are deleted after the next release: see [AGENTS.md](../../AGENTS.md) |
| `src/app`, `src/ui` | Screens and what they share |

The protocol is in [docs/protocol.md](../../docs/protocol.md).

## Foldable phones and tablets

A window whose smaller side is under 600 dp looks like a phone. A larger one has two pages, one on
each side of the fold, or of the middle when there is none: the graph on the left and the list on the
right. From 840 dp wide the tabs stand at the left. Half folded with the fold across, the graph is
above it. `src/lib/form.ts` decides which of these it is, `Fold.kt` says where Android reports the fold,
and `src/ui/panes.ts` hands the two pages to the parts that pages are made of (`Page`, `Stage`,
`Sheet`). Something that needs to know its own width asks `useRoom`, not the window.

- A page where one thing is chosen from a list (processes, services, containers, alerts, rules,
  settings) has the list on the left and the page of the chosen row on the right: `src/ui/list-page.tsx`.
- A sheet, a question or a toast covers only the page it came from.
- A page without a graph is one column in the middle.
- Folding keeps the page, the chip, the chosen row and what was typed. Where the two screens have
  different densities, Android starts the activity anew, and `KeptPages` in `src/app/_layout.tsx` puts
  the pages back.

## Usage data and crash reports

[collected.json](../../packages/telemetry/collected.json) lists all that may be sent. The question in
the app, the page **Usage data** in the settings and the website show it, and `before_send` drops
everything else (`src/lib/telemetry.ts`).

- `posthog-react-native` sends it to `https://pocketop.damnlabs.com/ingest`. It needs no native module
  and no permission. It always loads its remote config, so the client lets only events leave the phone.
- The task in the background never makes a client, and development builds send nothing.
- Errors of JavaScript are reported. Crashes of the Kotlin code are not: the SDK sends those from
  native code, past the place where private things are taken out.
- The **Mobile** workflow uploads the source maps of a release, so that a report shows where in the
  code it happened. That needs the secret `POSTHOG_PERSONAL_API_KEY` and the variable
  `POSTHOG_PROJECT_ID`, and `POSTHOG_HOST` when the project is not in the US.

## While the app is closed

With notifications on, `ReadingWorker.kt` asks for the alerts every 15 minutes, which is short. With a
widget, it reads all values as often as the settings say. When both are due, one turn does both
(`Turns.kt`). It only runs when the phone has a network. It starts the task in `src/background.ts` in the
JavaScript of the app, without a screen, and ends it after a minute at the latest. While the app is on
the screen, it does nothing.

Android can hold that work back, so there are more ways to a reading. Only one runs at a time, and none
when the values are new enough:

| | |
|---|---|
| The work that repeats | Its next turn is counted from the last reading, also from when the app left the screen |
| The widgets | Android wakes them every half hour. When the values are due, they ask for a reading that also runs while the battery saver is on, since Android 12 |
| A tap on the time of a widget | At once, whatever the settings say. Only that widget says "Reading" until it is over. When nothing comes of it, that ends after a little more than a minute |

So many turns a day are the most that the phone wakes up for:

| Widgets are read | With notifications | Without |
|---|---|---|
| Every 15 minutes | 96, all with the values | 96 |
| Every 30 minutes | 96, 48 of them with the values | 48 |
| Every hour | 96, 24 of them with the values | 24 |
| Every 3 hours | 96, 8 of them with the values | 8 |
| Only when the app is opened, or without a widget | 96, only for the alerts | 0 |

Taps come on top, and so do the 48 times a day that Android wakes the widgets. Those use no network
unless something is due.

`Held.kt` finds out what holds the app back, as far as an app can know it. That a reading comes later
than chosen is a guess: three in a row that took more than twice as long, by day and without the
battery saver.

To keep a reading small, it asks for the curves of a day only once an hour, a machine that did not
answer three times gets longer pauses, and only widgets that show something else are drawn.

Some widgets need more than that. A machine is asked for it only while such a widget shows it
(`src/lib/widget-setup.ts`), over the same connection:

| Widget | Asked for besides the usual |
|---|---|
| Programs, and one graph with the memory | `busiest`. An older agent sends all processes instead |
| Services | `services` and `containers`, each only when one is picked. For containers, the machine reads all processes |
| One number with the temperature, one machine from 384 dp high | `temperatures` |
| One graph with the temperature | `temperatures`, and once an hour the curves of all sensors |
| One graph with the power | `gpus`, and once an hour the curves of the watts |

While the app is open, it reads what the widgets show every 40 seconds, so that they have it when the
app leaves the screen. It does not do that with programs, services and containers, or while a page
lists processes. A machine then gets its next reading when it is due, or right after the app has left.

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
| `widgets/WidgetSettings.kt` | Which machine, value and services each widget shows. The page for that is `src/app/widget.tsx`, and `src/lib/widget-setup.ts` knows what it can offer |

The marks of programs and services are in the file as paths (`src/lib/marks.ts`). After an update of the
app, the file of the version before is there until the next reading, so a new field has to be allowed to
be missing in `WidgetData.kt`.

`src/test/resources/widgets.json` is a sample of the file. Both the tests in TypeScript and those in
Kotlin use it, so change it together with the form.
