import { createFileRoute, Link } from "@tanstack/react-router";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import { AnimatePresence, motion, MotionConfig, useScroll, useTransform } from "motion/react";
import { useRef, useState } from "react";
import history from "../../../../docs/images/history.png";
import overview from "../../../../docs/images/overview.png";
import processes from "../../../../docs/images/processes.png";
import { Alerts } from "#/components/Alerts";
import { Chips } from "#/components/Chips";
import { Day } from "#/components/Day";
import { Footer } from "#/components/Footer";
import { Count, EASE, Reveal } from "#/components/motion";
import { Screen } from "#/components/Screen";
import { Phone } from "#/components/Phone";
import { Start } from "#/components/Start";
import { Totals } from "#/components/Totals";
import phoneAlert from "#/images/phone-alert.png";
import phoneHistory from "#/images/phone-history.png";
import phoneOverview from "#/images/phone-overview.png";
import { FRONTENDS } from "#/lib/frontends";
import { baseOptions } from "#/lib/layout";
import { GITHUB } from "#/lib/site";

export const Route = createFileRoute("/")({ component: Home });

const SECTION = "py-20 md:py-32";

function Home() {
  return (
    <HomeLayout {...baseOptions()}>
      <noscript>
        <style>{"[data-reveal]{opacity:1!important;transform:none!important}"}</style>
      </noscript>
      <MotionConfig reducedMotion="user">
        <div className="wrap pt-14 md:pt-20">
          <h1 className="enter max-w-[26ch] text-[clamp(2.375rem,1.3rem+3.9vw,5rem)] leading-[0.98] font-semibold tracking-[-0.045em] text-balance">
            The featherweight system monitor with a perfect memory
          </h1>
          <div className="enter mt-7 flex flex-wrap items-end justify-between gap-x-16 gap-y-8 [animation-delay:120ms]">
            <p className="lead">
              One tiny program records everything your Linux and Windows machines do, keeps it for a year, and
              warns you before things break. In your terminal and on your phone.
            </p>
            <div className="flex flex-wrap items-center gap-x-7 gap-y-3">
              <Link to="/download" className="button min-h-14 px-8 text-lg">
                Download
              </Link>
              <a href={GITHUB} className="link py-3 text-lg">
                Source on GitHub
              </a>
            </div>
          </div>
        </div>
        <Day />

        <div className="bg-sheet">
          <section className={`wrap border-t border-line ${SECTION}`}>
            <Light />
          </section>
        </div>

        <section className={`wrap ${SECTION}`}>
          <Terminal />
          <Others />
        </section>

        <div className="bg-sheet">
          <section className={`wrap ${SECTION}`}>
            <Totals />
          </section>
        </div>

        <section className={`wrap ${SECTION}`}>
          <Alerts />
        </section>

        <Phones />

        <section className={`wrap ${SECTION}`}>
          <Trust />
        </section>

        <Start />
      </MotionConfig>
      <Footer />
    </HomeLayout>
  );
}

/** Measured by `scripts/measure-idle.mjs` in CI, on Linux with the default settings. */
const CPU = 0.05;
const COSTS = [
  { to: CPU, digits: 2, unit: "%", text: "of one processor core while it records" },
  { to: 9.6, digits: 1, unit: " MB", text: "of memory, the program itself included" },
  { to: 5, digits: 0, unit: " MB", text: "to download. One file, nothing else to install" },
  { to: 500, digits: 0, unit: " MB", text: "of disk at most, for a whole year" },
];

function Light() {
  return (
    <>
      <Reveal>
        <h2 className="title max-w-[18ch]">This bar is one core. Now find Pocketop.</h2>
      </Reveal>
      <div className="mt-14 md:mt-20">
        <div className="relative h-16 rounded-2xl bg-raised md:h-24">
          <motion.div
            initial={{ scaleY: 0 }}
            whileInView={{ scaleY: 1 }}
            viewport={{ once: true, margin: "0px 0px -20% 0px" }}
            transition={{ duration: 0.8, delay: 0.3, ease: EASE }}
            className="absolute -inset-y-3 left-6 min-w-0.5 rounded-full bg-accent"
            style={{ width: `${CPU}%` }}
          />
        </div>
        <Reveal delay={0.4}>
          <p className="mt-7 ml-6 max-w-[44ch] text-lg text-pretty text-quiet">
            <span className="font-medium text-accent">That hairline is Pocketop.</span> We had to draw it thicker
            than it is, or you would not see it.
          </p>
        </Reveal>
      </div>
      <dl className="mt-16 grid gap-x-12 gap-y-12 sm:grid-cols-2 md:mt-24 lg:grid-cols-4">
        {COSTS.map(({ to, digits, unit, text }) => (
          <div key={text} className="flex flex-col">
            <dt className="order-2 mt-3 max-w-[26ch] text-lg text-pretty text-quiet">{text}</dt>
            <dd className="text-[clamp(3rem,2.4rem+2vw,4.5rem)] leading-none font-semibold tracking-[-0.045em] whitespace-nowrap">
              <Count to={to} digits={digits} />
              {unit}
            </dd>
          </div>
        ))}
      </dl>
      <p className="mt-14 max-w-[72ch] text-pretty text-quiet">
        Measured on Linux with the default settings, on GitHub’s own machines. We measure every change again,
        on Linux and Windows, and refuse any that needs more than 0.5% of a core or 20 MB of private memory.{" "}
        <a href={`${GITHUB}/blob/main/scripts/measure-idle.mjs`} className="link">
          Measure it yourself
        </a>
      </p>
    </>
  );
}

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
    text: "Every process, with its disk and network use too. Search, sort, look inside, or end one.",
  },
  {
    name: "History",
    src: history,
    alt: "A day of history in the terminal, with the cursor on a peak and the processes of that moment below",
    text: "Move the cursor to a peak. The table below shows what ran at that moment, and what it used.",
  },
];

const ALSO = [
  ["Services", "systemd and Windows"],
  ["Containers", "Docker and Podman"],
  ["Open ports", "and who listens"],
  ["Logs", "of all, or of one service"],
  ["Search", "every command, one key"],
  ["Themes", "also your own"],
];

function Terminal() {
  const [tab, setTab] = useState(TABS[0]!);
  return (
    <>
      <Reveal className="grid items-end gap-x-24 gap-y-6 lg:grid-cols-2">
        <h2 className="title">Your whole machine in one terminal</h2>
        <p className="lead">
          This is the built-in interface: fast keys, full mouse support, and it opens over SSH like any other
          program. You can also put another one in its place.
        </p>
      </Reveal>
      <Reveal className="mt-14 rounded-[1.75rem] bg-sheet p-3 md:p-5">
        <div className="flex flex-wrap items-center justify-between gap-x-8 gap-y-2 pb-3 md:pb-5">
          <Chips
            label="Tab of the interface"
            options={TABS.map(({ name }) => [name, name])}
            value={tab.name}
            onChange={(name) => setTab(TABS.find((each) => each.name === name)!)}
            className=""
          />
          <p className="px-2 text-quiet max-md:min-h-18 md:text-right">{tab.text}</p>
        </div>
        {/* Small screens scroll sideways, because the text would be too small to read. */}
        <div className="overflow-x-auto rounded-2xl bg-[#121212]">
          <AnimatePresence initial={false} mode="popLayout">
            <motion.img
              key={tab.name}
              initial={{ opacity: 0, scale: 1.015 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.45, ease: EASE }}
              src={tab.src}
              alt={tab.alt}
              width={1084}
              height={646}
              loading="lazy"
              className="w-full min-w-[42rem]"
            />
          </AnimatePresence>
        </div>
      </Reveal>
      <dl className="mt-14 grid grid-cols-2 gap-x-10 gap-y-8 md:grid-cols-3 lg:grid-cols-6">
        {ALSO.map(([name, text], index) => (
          <Reveal key={name} delay={index * 0.05}>
            <dt className="text-lg font-semibold">{name}</dt>
            <dd className="mt-1 text-quiet">{text}</dd>
          </Reveal>
        ))}
      </dl>
    </>
  );
}

/** Ten names at a glance, and the picture of the chosen one. */
function Others() {
  const [chosen, setChosen] = useState(FRONTENDS.find(({ name }) => name === "panels")!);
  return (
    <div className="mt-24 md:mt-32">
      <Reveal className="grid items-end gap-x-24 gap-y-6 lg:grid-cols-2">
        <h2 className="title">Not your taste? Take another one.</h2>
        <p className="lead">
          There are ten more, ready-made and in one download. They look very different, and they show
          the same data. Or make your own, in any language.
        </p>
      </Reveal>
      <Reveal className="mt-12">
        <div role="group" aria-label="Frontend" className="-ml-1 flex flex-wrap gap-x-5 md:gap-x-7">
          {FRONTENDS.map((each) => (
            <button
              key={each.name}
              type="button"
              aria-pressed={chosen === each}
              onClick={() => setChosen(each)}
              className="min-h-11 cursor-pointer px-1 text-2xl font-semibold tracking-tight text-quiet duration-300 hover:text-text aria-pressed:text-accent md:text-3xl"
            >
              {each.name}
            </button>
          ))}
        </div>
        <p className="mt-3 mb-6 text-lg text-pretty text-quiet max-md:min-h-21">
          <span key={chosen.name} className="swap">
            {chosen.text}.
          </span>
        </p>
        <Screen {...chosen.live} />
      </Reveal>
      <div className="mt-8 flex flex-wrap items-center gap-x-7 gap-y-3">
        <Link to="/frontends" className="button">
          See all ten
        </Link>
        <Link to="/frontends" hash="make" className="link py-3">
          Make your own
        </Link>
      </div>
    </div>
  );
}

const SCREENS = [
  { src: phoneOverview, alt: "The app shows a machine live: processor, memory, network, disks and graphics card" },
  { src: phoneHistory, alt: "The app shows a day of history, with the moment 03:12 chosen in all graphs" },
  { src: phoneAlert, alt: "The app shows a failed service, with its last log lines" },
];

function Phones() {
  const ref = useRef<HTMLElement>(null);
  const { scrollYProgress } = useScroll({ target: ref, offset: ["start end", "end end"] });
  // The further to the right, the longer the way up.
  const first = useTransform(scrollYProgress, [0, 1], [80, 0]);
  const second = useTransform(scrollYProgress, [0, 1], [220, 48]);
  const third = useTransform(scrollYProgress, [0, 1], [360, 96]);
  const ways = [first, second, third];

  return (
    <section ref={ref} className="overflow-hidden bg-sheet">
      <div className="wrap grid gap-x-20 gap-y-14 pt-20 md:pt-32 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <Reveal className="lg:pb-32">
          <h2 className="title">And in your pocket, from anywhere</h2>
          <p className="lead mt-6">
            Run <code className="font-mono text-[0.9em] text-text">pocketop pair</code>, scan the code, done. The
            Android app talks straight to your machine, over Tailscale or your own network. No account, and no
            server in between.
          </p>
          <p className="lead mt-4">
            A new phone may only look. You decide which one may end processes or restart services.
          </p>
          <div className="mt-10 flex flex-wrap items-center gap-x-7 gap-y-3">
            <Link to="/download" hash="phone" className="button">
              Get the app
            </Link>
            <Link to="/docs/$" params={{ _splat: "android" }} className="link py-3">
              How pairing works
            </Link>
          </div>
        </Reveal>
        {/* Three in a row, up to the edge of the screen and cut off by the end of the section. */}
        <div className="-mx-4 flex h-[32rem] snap-x gap-5 overflow-x-auto overflow-y-hidden px-4 pt-0.5 lg:mr-[min(-1rem,42rem-50vw)] lg:ml-0 lg:h-[42rem] lg:self-end lg:overflow-hidden lg:px-0.5">
          {SCREENS.map((screen, index) => (
            <motion.div key={screen.src} style={{ y: ways[index] }} className="shrink-0 snap-center">
              <Phone {...screen} className="w-64 lg:w-[19rem]" />
            </motion.div>
          ))}
        </div>
      </div>
    </section>
  );
}

const TRUST = [
  {
    title: "It stays on your machine",
    text: "No accounts, no cloud, no trackers. Nothing leaves unless you set it up, not even a check for updates.",
  },
  {
    title: "It can look, not touch",
    text: "The agent does not run as root or as administrator. It reads a lot, and it changes nothing.",
  },
  {
    title: "It hides your secrets",
    text: "Passwords and tokens in command lines are taken out before anything is stored.",
  },
  {
    title: "It is yours to read",
    text: "Free software under the GPL-3.0, written in Rust. For each download, you can prove that it was built from the public source.",
  },
];

function Trust() {
  return (
    <>
      <Reveal>
        <h2 className="title max-w-[16ch]">It knows everything. It tells nobody.</h2>
      </Reveal>
      <div className="mt-14 grid gap-x-24 md:mt-20 md:grid-cols-2">
        {TRUST.map(({ title, text }, index) => (
          <Reveal key={title} delay={(index % 2) * 0.1} className="border-t border-line py-9">
            <h3 className="text-2xl font-semibold tracking-tight">{title}</h3>
            <p className="mt-3 max-w-[46ch] text-lg text-pretty text-quiet">{text}</p>
          </Reveal>
        ))}
      </div>
      <Link to="/docs/$" params={{ _splat: "security" }} className="link mt-4 inline-block py-2 text-lg">
        Read how it is secured
      </Link>
    </>
  );
}
