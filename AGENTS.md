# Working on Pocketop

[CONTRIBUTING.md](CONTRIBUTING.md) says how to build, test and open a pull request. The
[website](apps/web/README.md) and the [Android app](apps/mobile/README.md) have a README of their own.

## The docs say what is true now

With every change, check whether `docs` and the README still say the truth, and update them in the same pull
request. Search for the names of what you changed, not only the page that comes to mind: most facts are in several
places.

- What one system can measure: `docs/platforms.md`, the table in the README, `docs/how-it-works.md` and
  `docs/calculations.md`.
- A setting: `docs/configuration.md` with **What changed**, and `apps/agent/crates/config/src/template.toml`.
- A command or a key: `docs/commands.md`, `docs/tui.md`.
- What clients get: `docs/api.md` and `docs/protocol.md`.
- What leaves the machine, or a new right: `docs/security.md`, `docs/permissions.md`, `docs/network.md`.

When nothing in them has to change, that is fine. Say nothing that was not tried or measured.

## The Android app says what is new

After an update, the app opens **What is new** by itself: up to three slides with a moving picture and
one sentence each. It comes from `apps/mobile/src/lib/news.ts`. Whoever adds something to the app adds
it there, in the same pull request.

**What belongs there:** what people can now do or see, in their words. Not what we changed. Fixes, speed
and work on the code do not belong there. If a `feat` that touches the app has nothing to tell, write
`No news: ` and the reason on a line of its own in the text of the pull request.

**How to add it:**

1. Look at `after` of the newest entry in `NEWS`. If it is the version in `apps/mobile/app.json`, add to
   that entry and set its `day` to today. Everything until the next release is one entry.
2. If it is an older version, that entry was released. Begin a new one at the top, with `after` set to the
   version in `app.json`. Take `picture` out of the old entry and delete its files in
   `apps/mobile/src/ui/news/`, with their lines in `index.ts`. Its words stay in the list.
3. Write a title of up to 40 letters and one sentence of up to 60, both without a full stop.
4. Give it a picture if it is one of the three things that matter most. When there are three already,
   the least of them loses its picture and stays as a line.

**How to make a picture:** one file in `apps/mobile/src/ui/news/`, named as in `NEWS`, and one line in
`index.ts`.

- Build it from the real parts in `src/ui`, with made-up values: never a screenshot, a video or a copy of
  a part. So it follows the theme, and changes when the part does.
- Move it with `useClip`, for 3 to 6 seconds. Show the one thing that is new and nothing else. `rest` is
  the moment that explains it without moving, for people who turned motion off.
- No names, addresses or values of real people and machines.
- Nothing outside of this folder uses it, because it is deleted after the next release.
- The slides are always `src/ui/carousel.tsx`. Another kind of slide is designed in Figma first.

**What checks it:** the workflow **PR title** (`apps/mobile/scripts/check-news.mjs`) fails without news,
and `src/lib/news.test.ts` checks the limits and that no picture is left over. Whether a slide is worth
showing is decided in the review.
