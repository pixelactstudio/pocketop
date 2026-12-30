# The pictures of the README

All of them show the invented machine of `apps/agent/crates/tui/examples/demo`, never a real one.

## The terminal

```sh
scripts/readme-demo/record.sh
```

records `docs/images/demo.gif`. What it presses is in `demo.tape`. Needs Docker and ffmpeg.

## The app

1. Start an Android emulator. A Pixel 7 gives the size of the pictures here. Start it with
   `-dns-server 127.0.0.1` too, and the app can send no usage data and finds no update.
2. Install the app. The released APK holds only ARM code and does not start on an x86_64
   emulator, so build one with `-PreactNativeArchitectures=x86_64`.
3. Start the invented machine, on an interface that the emulator reaches, such as that of Docker:

   ```sh
   cd apps/agent
   DEMO_AT=1798314390 DEMO_PAIR=docker0 cargo run -p pocketop-tui --example demo
   ```

4. Open the link that it prints, on the phone, and pair:
   `adb shell "am start -a android.intent.action.VIEW -d '<link>'"`.
5. Set the phone to dark. For a plain status bar, use the demo mode of Android:

   ```sh
   adb shell settings put global sysui_demo_allowed 1
   demo() { adb shell am broadcast -a com.android.systemui.demo -e command "$@"; }
   demo clock -e hhmm "$(adb shell date +%H%M)"
   demo battery -e level 100 -e plugged false
   demo network -e wifi show -e level 4 -e fully true
   demo network -e mobile hide
   demo notifications -e visible false
   ```

6. Take `overview.png`, `history.png`, `running.png` and `alerts.png` of the four tabs, each with
   `adb exec-out screencap -p > <name>.png`. The CPU graph of the overview has its step about 90
   seconds after the first reading.
7. `scripts/readme-demo/app-images.sh <folder of the four files>` writes `docs/images/app`.
