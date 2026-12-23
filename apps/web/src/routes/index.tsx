import { createFileRoute, Link } from "@tanstack/react-router";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import historyDark from "../../../../docs/images/history.png";
import historyLight from "../../../../docs/images/light.png";
import overview from "../../../../docs/images/overview.png";
import { Command } from "#/components/Command";
import { Footer } from "#/components/Footer";
import { baseOptions } from "#/lib/layout";

export const Route = createFileRoute("/")({ component: Home });

const QUESTIONS = [
  {
    question: "What made the fans spin at five?",
    answer:
      "Go to the peak in the history. Below the charts is every process that ran at that moment, with what it used.",
    keys: ["6", "p"],
  },
  {
    question: "Where did 700 GB of traffic go this month?",
    answer:
      "Choose 30 days and Download, then switch to totals: by app, user, service, container or remote address.",
    keys: ["6", "m", "v"],
  },
  {
    question: "Will it tell me before the disk is full?",
    answer:
      "Ten alert rules are on from the start. Messages go to ntfy, Telegram, Discord, Slack, Gotify, email or a webhook.",
    keys: ["7"],
  },
];

const COSTS = [
  { value: "0.5%", text: "of one core at most, while nobody is looking" },
  { value: "20 MB", text: "of memory at most, and every change is tested against both" },
  { value: "500 MB", text: "on disk at most, for a year of history" },
  { value: "0", text: "accounts, clouds and trackers" },
];

const IMAGE = { width: 1084, height: 646, className: "w-full rounded-lg border" };

function Home() {
  return (
    <HomeLayout {...baseOptions()}>
      <main className="mx-auto w-full max-w-(--fd-layout-width) px-4 pb-24">
        <section className="grid grid-cols-[minmax(0,1fr)] items-endgap-x-16 gap-y-10 pt-14 pb-14 md:pt-24 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.05fr)]">
          <div>
            <h1 className="text-4xl leading-[1.08] font-semibold tracking-tight text-balance md:text-5xl">
              See what your machine did while you were away
            </h1>
            <p className="mt-5 max-w-[52ch] text-lg text-pretty text-fd-muted-foreground">
              Pocketop is a system monitor for Linux and Windows. It lives in your terminal, records
              every process in the background, and tells you when something is wrong.
            </p>
          </div>
          <div>
            <Command />
            <Link
              to="/download"
              className="mt-4 inline-block text-sm font-medium text-fd-primary underline-offset-4 hover:underline"
            >
              Packages, archives and nightly builds
            </Link>
          </div>
        </section>

        <figure>
          <img
            {...IMAGE}
            src={historyLight}
            alt="A day of history in the terminal: charts of processor, memory, network, disk, graphics card and temperature, with the processes of one moment below"
            className={`${IMAGE.className} dark:hidden`}
          />
          <img
            {...IMAGE}
            src={historyDark}
            alt="A day of history in the terminal, with the cursor on a peak in the afternoon and ffmpeg and rustc at the top of the processes below"
            className={`${IMAGE.className} hidden dark:block`}
          />
          <figcaption className="mt-3 text-sm text-fd-muted-foreground">
            One day of an invented machine. The table shows what ran at the cursor.
          </figcaption>
        </figure>

        <section className="grid gap-10 pt-20 md:grid-cols-3">
          {QUESTIONS.map(({ question, answer, keys }) => (
            <div key={question}>
              <h2 className="text-xl leading-snug font-semibold text-balance">{question}</h2>
              <p className="mt-3 text-fd-muted-foreground">{answer}</p>
              <p className="mt-4 flex items-center gap-1.5 text-sm text-fd-muted-foreground">
                Press
                {keys.map((key) => (
                  <kbd
                    key={key}
                    className="rounded border bg-fd-card px-2 py-0.5 font-mono text-fd-foreground"
                  >
                    {key}
                  </kbd>
                ))}
              </p>
            </div>
          ))}
        </section>

        <section className="grid grid-cols-[minmax(0,1fr)] items-centergap-x-14 gap-y-8 pt-24 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
          <div>
            <h2 className="text-3xl leading-tight font-semibold tracking-tight text-balance">
              Live too, with nothing installed
            </h2>
            <p className="mt-4 text-fd-muted-foreground">
              The interface reads the machine on its own: processor, memory, disks, network, graphics
              card, temperatures and battery, and every process, service, container, open port and
              log. The agent adds the history and the alerts.
            </p>
            <p className="mt-4 text-fd-muted-foreground">
              An Android app can pair with the agent, over Tailscale or your own network. It may only
              look, until you permit more.
            </p>
            <Link
              to="/docs/$"
              params={{ _splat: "how-it-works" }}
              className="mt-5 inline-block font-medium text-fd-primary underline-offset-4 hover:underline"
            >
              How it works
            </Link>
          </div>
          {/* Always dark: there is no light picture of this tab. */}
          <img
            {...IMAGE}
            loading="lazy"
            src={overview}
            alt="The overview: cores, memory, network, disks, graphics card and temperatures"
          />
        </section>

        <section className="pt-24">
          <h2 className="text-3xl font-semibold tracking-tight">What it costs</h2>
          <dl className="mt-8 grid grid-cols-2 gap-x-8 gap-y-10 border-t pt-8 lg:grid-cols-4">
            {COSTS.map(({ value, text }) => (
              <div key={value} className="flex flex-col">
                <dt className="order-2 mt-1 text-fd-muted-foreground">{text}</dt>
                <dd className="text-4xl font-semibold tracking-tight tabular-nums">{value}</dd>
              </div>
            ))}
          </dl>
        </section>
      </main>
      <Footer />
    </HomeLayout>
  );
}
