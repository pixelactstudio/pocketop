import { animate, AnimatePresence, motion, useReducedMotion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Chips } from "#/components/Chips";
import { Plate } from "#/components/Icon";
import { EASE } from "#/components/motion";
import { clock, hour, LAST, type Metric, METRICS, MOMENTS, ran, trace } from "#/lib/day";

const NAMES = Object.keys(METRICS) as Metric[];

/** The program, then what it uses. Small screens only have room for the chosen metric. */
const COLUMNS =
  "grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-6 md:grid-cols-[minmax(0,2.2fr)_repeat(4,minmax(0,1fr))]";

/** A day to look through. The question, the numbers and the list show the same moment. */
export function Day() {
  const [at, setAt] = useState(0);
  const [metric, setMetric] = useState(MOMENTS[0]!.metric);
  const { label, value } = METRICS[metric];
  const time = clock(at);
  const still = useReducedMotion();
  const run = useRef<{ stop: () => void }>(undefined);

  /** Moves there, so that one sees where the moment is. */
  function go(from: number, to: number, duration: number) {
    run.current?.stop();
    if (still) setAt(to);
    else run.current = animate(from, to, { duration, ease: EASE, onUpdate: (at) => setAt(Math.round(at)) });
  }
  useEffect(() => {
    go(0, MOMENTS[0]!.at, 2.6);
    return () => run.current?.stop();
    // Only once, at the start.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <section aria-label="A day to look through">
      <div className="wrap mt-12 md:mt-14">
        <div className="flex flex-wrap items-end justify-between gap-x-8 gap-y-2">
          <h2 className="text-2xl font-semibold tracking-tight text-balance md:text-[2.5rem] md:leading-tight">
            What was your computer doing at <span className="text-accent tabular-nums">{time}</span>?
          </h2>
          <p className="text-2xl font-semibold tracking-tight tabular-nums md:text-3xl">{value(at)}</p>
        </div>
        <Chips
          label="What the graph shows"
          options={NAMES.map((name) => [name, METRICS[name].label] as const)}
          value={metric}
          onChange={setMetric}
          className="mt-4 -ml-1"
        />
      </div>

      <Graph
        metric={metric}
        at={at}
        onChange={(at) => {
          run.current?.stop();
          setAt(at);
        }}
        label={`${time}, ${label} ${value(at)}`}
      />

      <div className="relative rounded-t-[1.75rem] bg-sheet">
        <div className="wrap py-10 md:py-14">
          <div role="group" aria-label="Moments to look at" className="grid gap-3 md:grid-cols-3">
            {MOMENTS.map((moment) => (
              <button
                key={moment.at}
                type="button"
                aria-pressed={at === moment.at && metric === moment.metric}
                onClick={() => {
                  setMetric(moment.metric);
                  go(at, moment.at, 1.1);
                }}
                className="flex cursor-pointer items-baseline gap-4 rounded-2xl border border-line px-5 py-4 text-left text-quiet duration-300 hover:bg-raised/60 hover:text-text aria-pressed:border-transparent aria-pressed:bg-raised aria-pressed:text-text"
              >
                <span className="text-xl font-semibold text-text tabular-nums">{clock(moment.at)}</span>
                <span className="font-medium text-pretty">{moment.question}</span>
              </button>
            ))}
          </div>

          <div className={`${COLUMNS} mt-12 border-b border-line pb-4`}>
            <h3 className="text-2xl font-semibold tracking-tight">
              What ran at <span className="tabular-nums">{time}</span>
            </h3>
            {NAMES.map((name) => (
              <span
                key={name}
                className={`text-right duration-300 ${name === metric ? "font-medium text-accent" : "text-quiet max-md:hidden"}`}
              >
                {METRICS[name].label}
              </span>
            ))}
          </div>
          <ul className="relative h-90">
            <AnimatePresence initial={false} mode="popLayout">
              {ran(at, metric).map((use) => (
                <motion.li
                  key={use.name}
                  layout="position"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.45, ease: EASE }}
                  className={`${COLUMNS} h-18 w-full`}
                >
                  <span className="flex min-w-0 items-center gap-4">
                    <Plate name={use.name === "dockerd" ? "docker" : use.name} />
                    <span className="min-w-0">
                      <span className="block truncate text-lg font-medium">{use.name}</span>
                      <span className="block truncate text-sm text-quiet">{use.of}</span>
                    </span>
                  </span>
                  {NAMES.map((name) => (
                    <span
                      key={name}
                      className={`text-right tabular-nums duration-300 ${name === metric ? "text-lg font-semibold" : "text-quiet max-md:hidden"}`}
                    >
                      {METRICS[name].of(use)}
                    </span>
                  ))}
                </motion.li>
              ))}
            </AnimatePresence>
          </ul>
          <p className="mt-6 text-pretty text-quiet">
            This is an invented home server. On yours, Pocketop looks at every process every 30 seconds and keeps
            a year of history.
          </p>
        </div>
      </div>
    </section>
  );
}

function Graph({
  metric,
  at,
  onChange,
  label,
}: {
  metric: Metric;
  at: number;
  onChange: (at: number) => void;
  label: string;
}) {
  const { lines, max, scale } = METRICS[metric];
  const left = `${(at / LAST) * 100}%`;
  const y = (value: number) => 100 - (value / max) * 100;
  const paths = lines.map((line) => trace(line, max));
  // The chosen time would cover part of a label close to it. On a small screen it is wider in comparison.
  const hides = (time: number) => {
    const apart = Math.abs(hour(time) - at) / LAST;
    return apart < 0.08 ? "opacity-0" : apart < 0.18 ? "max-md:opacity-0" : "";
  };
  const morph = { duration: 0.6, ease: EASE };

  return (
    <div className="relative mt-4 overflow-x-clip pb-14">
      <div className="relative h-56 border-y border-line md:h-80">
        <span key={scale} className="swap absolute top-2 right-4 text-xs text-quiet">
          {scale}
        </span>
        {[12, 18, 0, 6].map((time) => (
          <span
            key={time}
            className="absolute inset-y-0 border-l border-line"
            style={{ left: `${(hour(time) / LAST) * 100}%` }}
          >
            <span
              className={`absolute top-full mt-4 -translate-x-1/2 text-xs text-quiet tabular-nums duration-300 ${hides(time)}`}
            >
              {String(time).padStart(2, "0")}:00
            </span>
          </span>
        ))}
        <svg
          viewBox={`0 0 ${LAST} 100`}
          preserveAspectRatio="none"
          className="absolute inset-0 size-full"
          fill="none"
          strokeLinejoin="round"
          strokeWidth="2.5"
          aria-hidden="true"
        >
          <linearGradient id="area" x2="0" y2="1">
            <stop stopColor="var(--color-accent)" stopOpacity="0.35" />
            <stop offset="1" stopColor="var(--color-accent)" stopOpacity="0" />
          </linearGradient>
          <motion.path initial={false} animate={{ d: `${paths[0]}V100H0Z` }} transition={morph} fill="url(#area)" />
          {paths.map((path, index) => (
            <motion.path
              key={index}
              initial={index ? { d: path, opacity: 0 } : false}
              animate={{ d: path, opacity: 1 }}
              transition={morph}
              className={index ? "stroke-accent-second" : "stroke-accent"}
              vectorEffect="non-scaling-stroke"
            />
          ))}
        </svg>
        {/* What came after the moment steps back. */}
        <div className="absolute inset-y-0 right-0 bg-stage/60" style={{ left }} />
        <input
          type="range"
          min={0}
          max={LAST}
          value={at}
          onChange={(event) => onChange(Number(event.target.value))}
          aria-label="Moment of the day"
          aria-valuetext={label}
          className="scrub peer absolute inset-0 z-10 h-[calc(100%+3.5rem)] w-full"
        />
        <div className="pointer-events-none absolute inset-y-0 w-0.5 -translate-x-1/2 bg-chosen" style={{ left }} />
        {lines.map((line, index) => (
          <motion.span
            key={`${metric} ${index}`}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ delay: 0.3, duration: 0.3 }}
            className={`pointer-events-none absolute size-3.5 -translate-1/2 rounded-full border-3 border-chosen ${index ? "bg-accent-second" : "bg-accent"}`}
            style={{ left, top: `${y(line[at]!)}%` }}
          />
        ))}
        <span
          className="pointer-events-none absolute top-full mt-2 flex h-9 -translate-x-1/2 items-center gap-2 rounded-full bg-chosen px-3 text-sm font-semibold text-on-chosen tabular-nums outline-offset-4 outline-accent peer-focus-visible:outline-2"
          style={{ left: `clamp(3.25rem, ${left}, 100% - 3.25rem)` }}
        >
          <Arrow className="rotate-180" />
          {clock(at)}
          <Arrow />
        </span>
      </div>
    </div>
  );
}

function Arrow({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 8 12" className={`h-2.5 ${className ?? ""}`} fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
      <path d="m1.5 1 5 5-5 5" />
    </svg>
  );
}
