# The website

The landing page, the downloads, and the docs at `/docs`. TanStack Start and
[Fumadocs](https://fumadocs.dev), built to static files in `dist/client`. The only server code is a
small worker for `/ingest`.

```sh
pnpm dev      # http://localhost:3000
pnpm build
pnpm test     # builds, then checks pages and links
```

- **Docs** are the Markdown files in [`docs`](../../docs) at the top of the repository, which also
  read well on GitHub. Each starts with a `title` and a `description`, and `meta.json` has their
  order. Link to another page as `alerts.md#rules`. Code blocks with the language `mermaid` become
  diagrams.
- **Language models** can read each page of the docs as Markdown, such as `/docs/alerts.md`. `/llms.txt`
  lists them, and `/llms-full.txt` has all in one. `src/lib/markdown.ts` makes them from the same files,
  with whole addresses in all links.
- **Search engines** get `/sitemap.xml`, and from `src/lib/head.ts` the title, the description and the one
  address of each page. A page that is not in the docs also goes into `src/routes/sitemap[.]xml.ts`.
- **`/.well-known/security.txt`** says where to report a vulnerability, as [`SECURITY.md`](../../SECURITY.md) does.
- **AI agents** get `public/agents.md` into their memory, with a command on the download page. The same text and
  commands are in `docs/ai-agents.md`, and a test compares them.
- **The logo** is in `src/lib/layout.tsx`, `public/icon.svg` (drawn for 16 pixels),
  `public/favicon.ico` (the same in 16, 32 and 48 pixels), and `public/apple-touch-icon.png`. `public/preview.png` is the picture that a shared link shows.
- **Install scripts** are `public/install.sh` and `public/install.ps1`. CI runs both.
- **Pictures** are placeholders until the look of the app is final. To change one, replace the file
  and keep its name: the phones are `src/images/phone-*.png`, 412 by 917 or a multiple of it. The
  terminal is in `docs/images`, which the README and the docs use too, 1584 by 988 or a multiple of it.
- **The day** in the first graph is invented, and so is the use of the network. Their numbers are in
  `src/lib/day.json` and `src/lib/usage.ts`.
- **What Pocketop costs** is measured. The processor and memory numbers in `src/routes/index.tsx` are
  limits that held on a Linux desktop in use. Those for Windows in the text below them are what
  `scripts/measure-idle.mjs` prints in CI. Change them when they change.
- **The comparison** has its numbers in `src/lib/compare.ts`. A test compares them, and the picture in
  `docs/performance.md`, with the raw results in `scripts/compare`.
- **Faces** come from `apps/faces`: each folder with a `face.toml` is on `/faces` and on
  the home page, with its `description` and two pictures, `docs/images/faces/<name>.png` and
  `<name>-history.png`. When there are more or less than ten, a test says so, because the texts do too.
- **Marks** of systems and programs are `src/images/icons/<name>.svg`, from Simple Icons (CC0).
- **Usage data and crash reports** of the website, the program and the app. What is collected is in
  [`packages/telemetry/collected.json`](../../packages/telemetry/collected.json), from which the banner,
  the switches and `/privacy` take their texts. `src/worker.ts` says where people are asked first, and
  passes everything on to PostHog without addresses. `src/lib/consent.ts` says what the website may send,
  and `src/lib/telemetry.ts` loads posthog-js once something is allowed. The source maps are public, so that PostHog can fetch them for a crash.
- **Downloads** are the files of the GitHub releases, listed in `src/lib/site.ts`. The page asks
  GitHub which of them the current release has.

## Deploy

The Cloudflare Pages project `pocketop` builds this repository. Each push to `main` updates
<https://pocketop.damnlabs.com>, and each pull request gets a preview.

The build also puts `_worker.js` into the output (Pages advanced mode), and `public/_routes.json` runs
it for `/ingest/*` only, so the pages stay static files and `public/_headers` applies. Only on
`pocketop.damnlabs.com` does it send anything on. To try it, build and run
`pnpm dlx wrangler pages dev dist/client`.

| Setting | Value |
|---|---|
| Build command | `pnpm install --frozen-lockfile --filter @pocketop/web && pnpm --filter @pocketop/web build` |
| Output directory | `apps/web/dist/client` |
| Variables | `SKIP_DEPENDENCY_INSTALL=1`, `NODE_VERSION=24`, `PNPM_VERSION=12.28.0` |

Another address has to change in the Pages project, `src/lib/site.ts`, both install scripts, the
README and `docs/install.md`. A test finds the files that were forgotten.
