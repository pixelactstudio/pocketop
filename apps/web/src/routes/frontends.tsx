import { createFileRoute, Link } from "@tanstack/react-router";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import { MotionConfig } from "motion/react";
import { useState } from "react";
import { ASSISTANTS } from "#/components/Assistants";
import { Chips } from "#/components/Chips";
import { Copy } from "#/components/Copy";
import { Icon } from "#/components/Icon";
import { Footer } from "#/components/Footer";
import { Reveal } from "#/components/motion";
import { Screen } from "#/components/Screen";
import { FRONTENDS } from "#/lib/frontends";
import { baseOptions } from "#/lib/layout";
import { useSystem } from "#/lib/platform";
import { find, useRelease } from "#/lib/release";
import { FRONTENDS_ARCHIVE, frontendsCommand, SITE, type System } from "#/lib/site";

export const Route = createFileRoute("/frontends")({
  component: Frontends,
  head: () => ({
    meta: [
      { title: "Frontends · Pocketop" },
      {
        name: "description",
        content: "Ten ready-made interfaces for Pocketop in the terminal, and how to make your own in any language.",
      },
    ],
  }),
});

function Frontends() {
  return (
    <HomeLayout {...baseOptions()}>
      <noscript>
        <style>{"[data-reveal]{opacity:1!important;transform:none!important}"}</style>
      </noscript>
      <MotionConfig reducedMotion="user">
        <div className="wrap pt-12 md:pt-20">
          <h1 className="enter max-w-[16ch] text-5xl leading-none font-semibold tracking-[-0.045em] text-balance md:text-7xl">
            Ten ways to see your machine
          </h1>
          <p className="enter lead mt-6 [animation-delay:60ms]">
            Taste differs, so Pocketop can open any interface you like. We call it a frontend. These ten are
            ready-made: they look very different, and they show the same data.
          </p>
          <Use />
        </div>

        <div className="wrap space-y-20 py-20 md:space-y-28 md:py-32">
          {FRONTENDS.map((frontend) => (
            <Frontend key={frontend.name} {...frontend} />
          ))}
        </div>

        <div className="bg-sheet">
          <section id="make" className="wrap scroll-mt-14 py-20 md:py-32">
            <Make />
          </section>
        </div>
      </MotionConfig>
      <Footer />
    </HomeLayout>
  );
}

const SYSTEMS: [System, string][] = [
  ["linux", "Linux"],
  ["macos", "macOS"],
  ["windows", "Windows"],
];

/** From the download to the config file. */
function Use() {
  const [system, setSystem] = useSystem();
  const stable = useRelease("stable");
  const nightly = useRelease("nightly");
  const isInStable = !find(stable, FRONTENDS_ARCHIVE).missing;
  const isInNightly = Boolean(find(nightly, FRONTENDS_ARCHIVE).asset);

  const version = stable ? `Pocketop ${stable.name}` : "The latest release";

  return (
    <section aria-label="How to use one" className="enter mt-10 grid gap-4 [animation-delay:120ms] lg:grid-cols-2">
      <div className={`${PANEL} grid gap-x-16 gap-y-4 lg:col-span-2 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]`}>
        <Step number={1} title="Download all ten, once" />
        <div className="min-w-0">
          {isInStable || isInNightly ? (
            <>
              <p className="mb-5 text-pretty text-quiet">
                {isInStable ? (
                  "It unpacks them into your folder for frontends. Nothing changes until you choose one."
                ) : (
                  <>
                    {version} cannot open frontends yet, but the nightly build can.{" "}
                    <Link to="/download" hash="nightly" className="link">
                      Install that first
                    </Link>
                    , then run this.
                  </>
                )}
              </p>
              <Chips label="System" options={SYSTEMS} value={system} onChange={setSystem} className="-ml-1 flex-wrap" />
              <div className="mt-3">
                <Copy
                  text={frontendsCommand(system, isInStable ? "stable" : "nightly")}
                  label="Copy the command that downloads all frontends"
                />
              </div>
              {system === "windows" && <p className="swap mt-3 text-sm text-quiet">Run it in PowerShell.</p>}
            </>
          ) : (
            <p className="max-w-[60ch] text-lg text-pretty text-quiet">
              Not released yet. {version} only opens the built-in interface. The command appears here with the
              first build that has them, and from then on you can also make your own.
            </p>
          )}
        </div>
      </div>
      <div className={PANEL}>
        <Step number={2} title="Try one" />
        <p className="mt-4 mb-5 text-pretty text-quiet">This opens it once and changes nothing.</p>
        <Copy text="pocketop --frontend panels" label="Copy the command that opens panels once" />
      </div>
      <div className={PANEL}>
        <Step number={3} title="Keep it" />
        <p className="mt-4 mb-5 text-pretty text-quiet">
          Write its name in{" "}
          <code className="font-mono text-[0.875em] wrap-anywhere text-text">
            {system === "windows" ? "%APPDATA%\\pocketop\\config.toml" : "~/.config/pocketop/config.toml"}
          </code>
          . From then on, <code className="font-mono text-[0.875em] text-text">pocketop</code> opens it.
        </p>
        <Copy text={'[ui]\nfrontend = "panels"'} label="Copy the lines for the config file" />
        <p className="mt-3 text-sm text-quiet">
          If the file has a part <code className="font-mono">[ui]</code> already, add only the second line there.
        </p>
      </div>
    </section>
  );
}

const PANEL = "min-w-0 rounded-[1.75rem] bg-sheet p-6 md:p-10";

function Step({ number, title }: { number: number; title: string }) {
  return (
    <h2 className="flex gap-3 text-2xl font-semibold tracking-tight md:text-3xl">
      <span className="text-accent tabular-nums">{number}</span>
      {title}
    </h2>
  );
}

function Frontend({ name, text, live, history }: (typeof FRONTENDS)[number]) {
  const [view, setView] = useState<"live" | "history">("live");
  return (
    <section id={name} className="scroll-mt-24">
      <Reveal className="grid gap-x-12 gap-y-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,3fr)]">
        <div className="flex min-w-0 flex-col">
          <h2 className="text-4xl font-semibold tracking-[-0.035em]">{name}</h2>
          <p className="mt-3 text-lg text-pretty text-quiet">{text}.</p>
          <div className="mt-6">
            <Chips
              label={`Picture of ${name}`}
              options={[
                ["live", "Live"],
                ["history", "History"],
              ]}
              value={view}
              onChange={setView}
            />
          </div>
          <div className="mt-6 space-y-4 text-sm lg:mt-auto lg:pt-6">
            <div>
              <p className="mb-2 text-quiet">Try it</p>
              <Copy text={`pocketop --frontend ${name}`} label={`Copy the command that opens ${name} once`} />
            </div>
            <div>
              <p className="mb-2 text-quiet">Keep it, below [ui] in the config file</p>
              <Copy text={`frontend = "${name}"`} label={`Copy the line for the config file that keeps ${name}`} />
            </div>
          </div>
        </div>
        <Screen {...(view === "live" ? live : history)} />
      </Reveal>
    </section>
  );
}

/** The whole frontend in Python from `docs/frontends.md`. A test compares them. */
const CODE = `import json, os, subprocess

api = subprocess.Popen(
    [os.environ.get("POCKETOP", "pocketop"), "api"],
    stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1,
)
watch = {"id": 1, "request": {"type": "watch", "needs": {"cpu": True}}}
print(json.dumps(watch), file=api.stdin)

for line in api.stdout:
    message = json.loads(line)
    if message["type"] == "update" and message["update"]["cpu"]:
        print(f"\\rCPU {message['update']['cpu']['usage']:5.1f}%", end="", flush=True)`;

const PROMPT = `Make me my own terminal interface for Pocketop, a system monitor.

Read these pages first:
${["frontends", "build-a-frontend", "api"].map((page) => `- ${SITE}/docs/${page}.md`).join("\n")}

Then ask me how it should look and what it should show.
Start from the files that "pocketop frontend new mine" writes,
and tell me how to try it.`;

function Make() {
  return (
    <>
      <div className="grid gap-x-20 gap-y-12 lg:grid-cols-2">
        <Reveal>
          <h2 className="title">Or make your own</h2>
          <p className="lead mt-6">
            One command writes a small frontend that works, in one TypeScript file with all types. Change it, open
            it again, and that is the whole cycle.
          </p>
          <div className="mt-8 max-w-xl">
            <Copy
              text={"pocketop frontend new mine\npocketop --frontend mine"}
              label="Copy the commands that make a frontend and open it"
            />
            <p className="mt-3 text-sm text-quiet">
              It needs Node.js 22.18 or newer. There is nothing to install or build.
            </p>
          </div>
          <div className="mt-8 flex flex-wrap items-center gap-x-7 gap-y-3">
            <Link to="/docs/$" params={{ _splat: "frontends" }} hash="make-your-own" className="button">
              Read the guide
            </Link>
            <Link to="/docs/$" params={{ _splat: "api" }} className="link py-3">
              All data and requests
            </Link>
          </div>
        </Reveal>
        <Reveal delay={0.1} className="min-w-0">
          <p className="mb-4 text-lg text-pretty text-quiet">
            Any other language works too. <code className="font-mono text-[0.9em] text-text">pocketop api</code> gives
            all data and takes all actions, as one JSON text per line. This is a complete frontend in Python:
          </p>
          <Copy text={CODE} label="Copy the frontend in Python" />
          <p className="mt-4 text-sm text-pretty text-quiet">
            A frontend is a program and runs with your rights. Only use one that you trust.
          </p>
        </Reveal>
      </div>
      <Reveal className="mt-16 grid gap-x-20 gap-y-8 border-t border-line pt-14 md:mt-24 md:pt-20 lg:grid-cols-2">
        <div>
          <h3 className="text-3xl font-semibold tracking-tight md:text-4xl">Or let an assistant write it</h3>
          <p className="lead mt-5">
            This text tells ChatGPT, Claude, Codex or any other what to read. Add how you want it to look.
          </p>
          <div className="mt-8 flex flex-wrap gap-3">
            {ASSISTANTS.map(({ name, icon, open }) => (
              <a key={name} href={open(PROMPT)} target="_blank" rel="noreferrer noopener" className="button gap-2.5">
                <Icon name={icon} className="size-4.5" />
                Open in {name}
              </a>
            ))}
          </div>
        </div>
        <div className="min-w-0">
          <Copy text={PROMPT} label="Copy the text for an assistant" />
        </div>
      </Reveal>
    </>
  );
}
