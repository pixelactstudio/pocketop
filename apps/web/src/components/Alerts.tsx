import { motion, useInView } from "motion/react";
import { useRef, useState } from "react";
import { Icon } from "#/components/Icon";
import { EASE, Reveal } from "#/components/motion";

/** From 0 to 100 along the graph. The alert fires at `from`. */
interface Story {
  name: string;
  rule: string;
  message: string;
  severity: "warning" | "critical";
  time: string;
  line: [number, number][];
  limit?: { at: number; text: string };
  from: number;
}

/** The messages have the words that the agent sends. */
const STORIES: Story[] = [
  {
    name: "The disk fills up",
    rule: "over 90% for 10 minutes",
    message: "Disk /srv/media: 91% used",
    severity: "warning",
    time: "05:20",
    line: [[0, 30], [8, 33], [16, 32], [24, 39], [33, 42], [42, 41], [50, 49], [58, 55], [66, 58], [74, 66], [82, 71], [90, 77], [100, 84]],
    limit: { at: 70, text: "Limit, 90%" },
    from: 80.4,
  },
  {
    name: "A service dies at night",
    rule: "failed for 5 minutes",
    message: "Service nginx: failed",
    severity: "critical",
    time: "06:52",
    line: [[0, 78], [58, 78], [58.4, 12], [100, 12]],
    from: 58.2,
  },
  {
    name: "The processor runs too hot",
    rule: "over 97 °C for 15 minutes",
    message: "Sensor k10temp Tctl: 98 °C",
    severity: "warning",
    time: "17:04",
    line: [[0, 28], [7, 31], [14, 26], [22, 30], [30, 27], [38, 34], [46, 52], [52, 66], [58, 72], [65, 79], [72, 76], [79, 81], [86, 78], [93, 82], [100, 80]],
    limit: { at: 74, text: "Limit, 97 °C" },
    from: 59.7,
  },
  {
    name: "Something eats the memory",
    rule: "over 95% for 10 minutes",
    message: "Memory: 96% used",
    severity: "warning",
    time: "11:02",
    line: [[0, 42], [10, 44], [20, 43], [28, 50], [34, 49], [42, 58], [50, 63], [58, 72], [64, 78], [70, 84], [78, 87], [86, 86], [94, 88], [100, 87]],
    limit: { at: 82, text: "Limit, 95%" },
    from: 68,
  },
];

const RECEIVERS = [
  ["ntfy", "ntfy"],
  ["telegram", "Telegram"],
  ["discord", "Discord"],
  ["slack", "Slack"],
  ["gotify", "Gotify"],
  ["mail", "Email"],
  ["webhook", "Any webhook"],
] as const;

/** Conditions that work as they are, see `docs/alerts.md`. */
const RULES = [
  ['process["postgres"] stopped', "The database is gone"],
  ["network.down_rate > 50MB", "Somebody downloads a lot"],
  ['disk.used_percent["/home"] > 80', "One disk, with a limit of its own"],
] as const;

export function Alerts() {
  const [story, setStory] = useState(STORIES[0]!);
  return (
    <>
      <Reveal className="grid items-end gap-x-24 gap-y-6 lg:grid-cols-2">
        <h2 className="title">Hears it first. Tells you once.</h2>
        <p className="lead">
          Ten rules are on from the first minute, with limits that a healthy machine never reaches. You get
          one message when something is wrong and one when it is over. No noise in between.
        </p>
      </Reveal>

      <Reveal className="mt-14 grid overflow-hidden rounded-[1.75rem] bg-sheet lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <div role="group" aria-label="What goes wrong" className="flex flex-col p-3 md:p-5">
          {STORIES.map((each) => (
            <button
              key={each.name}
              type="button"
              aria-pressed={each === story}
              onClick={() => setStory(each)}
              className="relative isolate flex-1 cursor-pointer rounded-2xl px-5 py-4 text-left duration-300 hover:bg-raised/50"
            >
              {each === story && (
                <motion.span
                  layoutId="story"
                  transition={{ duration: 0.45, ease: EASE }}
                  className="absolute inset-0 -z-10 rounded-2xl bg-raised"
                />
              )}
              <span className="block text-lg font-semibold tracking-tight">{each.name}</span>
              <span className="mt-0.5 block text-quiet">{each.rule}</span>
            </button>
          ))}
        </div>
        <Scene key={story.name} story={story} />
      </Reveal>

      <div className="mt-20 grid gap-x-24 gap-y-14 lg:grid-cols-2">
        <Reveal>
          <h3 className="text-2xl font-semibold tracking-tight">It goes where you already are</h3>
          <ul className="mt-6 grid grid-cols-2 gap-x-6 gap-y-3 sm:grid-cols-3">
            {RECEIVERS.map(([icon, name]) => (
              <li key={name} className="flex h-12 items-center gap-3 text-lg font-medium">
                <span className="grid w-6 place-items-center">
                  <Icon name={icon} className="size-6" />
                </span>
                {name}
              </li>
            ))}
          </ul>
        </Reveal>
        <Reveal delay={0.1}>
          <h3 className="text-2xl font-semibold tracking-tight">A rule of your own is one line</h3>
          <ul className="mt-6 divide-y divide-line">
            {RULES.map(([rule, meaning]) => (
              <li key={rule} className="flex min-h-12 flex-wrap items-center justify-between gap-x-6 gap-y-1 py-3">
                <code className="font-mono text-[0.9375rem] wrap-anywhere">{rule}</code>
                <span className="text-quiet">{meaning}</span>
              </li>
            ))}
          </ul>
        </Reveal>
      </div>
    </>
  );
}

const DRAW = 1.5;

/** The graph draws itself up to the alert and past it. The message arrives when the limit is crossed. */
function Scene({ story: { line, limit, from, message, severity, time } }: { story: Story }) {
  const color = `var(--color-${severity})`;
  const path = `M${line.map(([x, y]) => `${x} ${100 - y}`).join("L")}`;
  const crossed = (DRAW * from) / 100;
  // Looks at the frame: the graph itself is cut away at the start, so it never counts as in view.
  const ref = useRef<HTMLDivElement>(null);
  const seen = useInView(ref, { once: true, amount: 0.4 });
  return (
    <div ref={ref} className="swap relative min-h-104 overflow-hidden border-line max-lg:border-t lg:border-l">
      <motion.div
        initial={{ clipPath: "inset(0 100% 0 0)" }}
        animate={seen ? { clipPath: "inset(0 0% 0 0)" } : undefined}
        transition={{ duration: DRAW, ease: "linear" }}
        className="absolute inset-0"
      >
        {/* The same line twice, each cut off where the other one starts. */}
        {[
          { stroke: "var(--color-accent)", clip: `inset(0 ${100 - from}% 0 0)` },
          { stroke: color, clip: `inset(0 0 0 ${from}%)` },
        ].map(({ stroke, clip }) => (
          <svg
            key={stroke}
            viewBox="0 0 100 100"
            preserveAspectRatio="none"
            className="absolute inset-x-0 bottom-0 h-3/4 w-full"
            style={{ clipPath: clip }}
            fill="none"
            aria-hidden="true"
          >
            <path d={`${path}V100H0Z`} fill={stroke} fillOpacity="0.14" />
            <path d={path} stroke={stroke} strokeWidth="3" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
          </svg>
        ))}
      </motion.div>
      {limit && (
        <div
          className="absolute inset-x-0 border-t-2 border-dashed border-warning"
          style={{ bottom: `${limit.at * 0.75}%` }}
        >
          <span className="absolute bottom-2 left-6 text-sm text-quiet">{limit.text}</span>
        </div>
      )}
      <motion.div
        initial={{ opacity: 0, y: -28, scale: 0.94 }}
        animate={seen ? { opacity: 1, y: 0, scale: 1 } : undefined}
        transition={{ type: "spring", stiffness: 260, damping: 22, delay: crossed }}
        className="absolute inset-x-4 top-4 flex items-center gap-4 rounded-3xl bg-raised p-4 shadow-xl shadow-black/15 md:inset-x-auto md:top-6 md:right-6 md:w-96"
      >
        <span className="grid size-11 shrink-0 place-items-center rounded-full text-on-chosen" style={{ background: color }}>
          <svg viewBox="0 0 24 24" className="size-5" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" aria-hidden="true">
            <path d="M12 5v9M12 19h.01" />
          </svg>
        </span>
        <span className="min-w-0 flex-1">
          <span className="flex justify-between gap-3 text-sm text-quiet">
            atlas <span className="tabular-nums">{time}</span>
          </span>
          <span className="block font-semibold">{message}</span>
        </span>
      </motion.div>
    </div>
  );
}
