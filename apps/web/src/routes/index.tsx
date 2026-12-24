import { createFileRoute, Link } from "@tanstack/react-router";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import { useState } from "react";
import history from "../../../../docs/images/history.png";
import overview from "../../../../docs/images/overview.png";
import processes from "../../../../docs/images/processes.png";
import { Command } from "#/components/Command";
import { Day } from "#/components/Day";
import { Footer } from "#/components/Footer";
import { Phone } from "#/components/Phone";
import phoneAlert from "#/images/phone-alert.png";
import phoneHistory from "#/images/phone-history.png";
import phoneOverview from "#/images/phone-overview.png";
import { baseOptions } from "#/lib/layout";
import { GITHUB } from "#/lib/site";

export const Route = createFileRoute("/")({ component: Home });

const TABS = [
  {
    name: "Overview",
    src: overview,
    alt: "Overview in the terminal: cores, memory, network, disks, graphics card and temperatures",
    text: "Processor, memory, disks, network, graphics card, temperatures and battery, live on one screen.",
  },
  {
    name: "Processes",
    src: processes,
    alt: "Processes in the terminal, with their use of processor, memory, disk and network",
    text: "Every process with its disk and network use, not only processor and memory. Filter, sort, end one.",
  },
  {
    name: "History",
    src: history,
    alt: "A day of history in the terminal, with the cursor on a peak and the processes of that moment below",
    text: "Move the cursor to a peak. The table below shows what ran at that moment, and what it used.",
  },
];

/** Some of `presets.toml` in the alerts crate. */
const RULES = [
  ["Disk almost full", "above 90%", "and under 10 GB free"],
  ["Memory almost full", "above 95%", "for 10 min"],
  ["Overheating", "above 97 °C", "for 15 min"],
  ["Service failed", "any service", "for 5 min"],
  ["Process keeps cores busy", "above 3 cores", "for 4 h"],
];

const COSTS = [
  { value: "0.5%", text: "of one core at most, while nobody is looking" },
  { value: "20 MB", text: "of memory at most. Every change is tested against both" },
  { value: "500 MB", text: "on disk at most, for a year of history" },
];

function Home() {
  return (
    <HomeLayout {...baseOptions()}>
      <Day>
        <div className="mt-8 flex flex-wrap items-end justify-between gap-x-16 gap-y-8 md:mt-10">
          <p className="max-w-[48ch] text-lg text-pretty text-quiet md:text-xl">
            Pocketop is a system monitor that remembers. It records every process on Linux and Windows, so
            you can go back to any moment and look, in the terminal or on your phone.
          </p>
          <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
            <Link to="/download" className="button">
              Download
            </Link>
            <a href={GITHUB} className="link py-3">
              Source on GitHub
            </a>
          </div>
        </div>
      </Day>

      <div className="bg-sheet">
        <section className="wrap border-t border-line py-20 md:py-28">
          <Terminal />
        </section>
      </div>

      <section className="overflow-hidden bg-stage">
        <div className="wrap grid gap-x-16 gap-y-14 pt-20 md:pt-28 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
          <div className="lg:pb-28">
            <h2 className="title">The same machine, on your phone</h2>
            <p className="mt-6 max-w-[46ch] text-lg text-pretty text-quiet">
              Run <code className="font-mono text-base text-text">pocketop pair</code> and scan the code. The
              Android app then talks to your machine directly, over Tailscale or your own network. There is
              no server in between.
            </p>
            <p className="mt-4 max-w-[46ch] text-lg text-pretty text-quiet">
              A new phone may only look. Ending processes and restarting services is off until you permit it.
            </p>
            <div className="mt-9 flex flex-wrap items-center gap-x-6 gap-y-3">
              <Link to="/download" hash="phone" className="button">
                Get the app
              </Link>
              <Link to="/docs/$" params={{ _splat: "android" }} className="link py-3">
                How pairing works
              </Link>
            </div>
          </div>
          {/* Three in a row, up to the edge of the screen and cut off by the end of the section. Small screens scroll sideways. */}
          <div className="-mx-4 flex h-[30rem] snap-x gap-5 overflow-x-auto overflow-y-hidden px-4 pt-0.5 lg:mr-[min(-1rem,36.5rem-50vw)] lg:ml-0 lg:h-[36rem] lg:overflow-hidden lg:px-0.5">
            <Phone
              src={phoneOverview}
              alt="The app shows a machine live: processor, memory, network, disks and graphics card"
              className="h-max w-60 snap-center lg:w-[17rem]"
            />
            <Phone
              src={phoneHistory}
              alt="The app shows a day of history, with the moment 03:12 chosen in all graphs"
              className="h-max w-60 snap-center lg:mt-14 lg:w-[17rem]"
            />
            <Phone
              src={phoneAlert}
              alt="The app shows a failed service, with its last log lines"
              className="h-max w-60 snap-center lg:mt-28 lg:w-[17rem]"
            />
          </div>
        </div>
      </section>

      <div className="bg-sheet">
        <section className="wrap grid gap-x-20 gap-y-10 py-20 md:py-28 lg:grid-cols-2">
          <div>
            <h2 className="title">Quiet until something is wrong</h2>
            <p className="mt-6 max-w-[46ch] text-lg text-pretty text-quiet">
              Ten rules are on from the start, and they stay silent while you compile or play. Messages go to
              ntfy, Telegram, Discord, Slack, Gotify, email or a webhook.
            </p>
            <Link to="/docs/$" params={{ _splat: "alerts" }} className="link mt-6 inline-block py-2">
              All rules, and how to write your own
            </Link>
          </div>
          <ul className="divide-y divide-line">
            {RULES.map(([name, limit, time]) => (
              <li key={name} className="flex min-h-16 items-center justify-between gap-6 py-3">
                <span className="font-medium">{name}</span>
                <span className="text-right">
                  <span className="block font-semibold tabular-nums">{limit}</span>
                  <span className="block text-sm text-quiet tabular-nums">{time}</span>
                </span>
              </li>
            ))}
          </ul>
        </section>

        <section className="wrap border-t border-line py-20 md:py-28">
          <h2 className="title max-w-[20ch]">You will not notice it running</h2>
          <dl className="mt-12 grid gap-x-12 gap-y-10 md:grid-cols-3">
            {COSTS.map(({ value, text }) => (
              <div key={value} className="flex flex-col">
                <dt className="order-2 mt-2 max-w-[28ch] text-quiet">{text}</dt>
                <dd className="text-5xl font-semibold tracking-[-0.04em] tabular-nums md:text-6xl">{value}</dd>
              </div>
            ))}
          </dl>
          <p className="mt-12 max-w-[60ch] text-lg text-pretty text-quiet">
            All of it stays on the machine. There are no accounts and no trackers, and Pocketop sends nothing
            anywhere unless you set it up.{" "}
            <Link to="/docs/$" params={{ _splat: "security" }} className="link">
              What it may read
            </Link>
          </p>
        </section>
      </div>

      <section className="bg-stage">
        <div className="wrap grid items-end gap-x-20 gap-y-10 py-20 md:py-28 lg:grid-cols-2">
          <div>
            <h2 className="title">Start recording today</h2>
            <p className="mt-5 max-w-[46ch] text-lg text-pretty text-quiet">
              Then tomorrow has an answer. Packages, archives and nightly builds are on the{" "}
              <Link to="/download" className="link">
                download page
              </Link>
              .
            </p>
          </div>
          <div className="min-w-0">
            <Command />
          </div>
        </div>
      </section>
      <Footer />
    </HomeLayout>
  );
}

function Terminal() {
  const [tab, setTab] = useState(TABS[0]!);
  return (
    <>
      <div className="grid items-end gap-x-20 gap-y-6 lg:grid-cols-2">
        <h2 className="title">Everything the machine knows, in one terminal</h2>
        <p className="max-w-[52ch] text-lg text-pretty text-quiet">
          Services, containers, open ports and logs have tabs too. The interface also runs alone, with
          nothing installed. The agent adds history, alerts and the network use of each process.
        </p>
      </div>
      <div className="mt-12 rounded-[1.75rem] bg-raised p-3 md:p-4">
        <div className="flex flex-wrap items-center justify-between gap-x-8 gap-y-2 pb-3 md:pb-4">
          <div role="group" aria-label="Tab of the interface" className="flex">
            {TABS.map((each) => (
              <button
                key={each.name}
                type="button"
                aria-pressed={tab.name === each.name}
                onClick={() => setTab(each)}
                className="chip"
              >
                {each.name}
              </button>
            ))}
          </div>
          <p className="px-2 text-sm text-quiet max-md:min-h-15 md:text-right">{tab.text}</p>
        </div>
        {/* Small screens scroll sideways, because the text would be too small to read. */}
        <div className="overflow-x-auto rounded-2xl">
          <img
            src={tab.src}
            alt={tab.alt}
            width={1084}
            height={646}
            loading="lazy"
            className="w-full min-w-[42rem] rounded-2xl bg-[#121212]"
          />
        </div>
      </div>
    </>
  );
}
