import { animate, AnimatePresence, motion, useReducedMotion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Plate } from "#/components/Icon";
import { EASE } from "#/components/motion";
import { clock, hour, LAST, type Metric, METRICS, MOMENTS, ran } from "#/lib/day";

/** A day to look through. The question, the numbers and the list show the same moment. */
export function Day() {
  const [at, setAt] = useState(0);
  const [metric, setMetric] = useState(MOMENTS[0]!.metric);
  const { label, value, of } = METRICS[metric];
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
        <div role="group" aria-label="What the graph shows" className="mt-4 -ml-1 flex max-sm:-mr-4">
          {(Object.keys(METRICS) as Metric[]).map((name) => (
            <button
              key={name}
              type="button"
              aria-pressed={metric === name}
              onClick={() => setMetric(name)}
              className="chip"
            >
              {METRICS[name].label}
            </button>
          ))}
        </div>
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
        <div className="wrap grid gap-x-24 gap-y-14 py-14 md:py-20 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
          <div>
            <h3 className="text-2xl font-semibold tracking-tight">
              What ran at <span className="tabular-nums">{time}</span>
            </h3>
            <ul className="relative mt-5 h-90">
              <AnimatePresence initial={false} mode="popLayout">
                {ran(at, metric).map((use) => (
                  <motion.li
                    key={use.name}
                    layout="position"
                    initial={{ opacity: 0 }}
                    animate={{ opacity: 1 }}
                    exit={{ opacity: 0 }}
                    transition={{ duration: 0.35, ease: EASE }}
                    className="flex h-18 w-full items-center gap-4"
                  >
                    <Plate name={use.name === "dockerd" ? "docker" : use.name} />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-lg font-medium">{use.name}</span>
                      <span className="block truncate text-quiet">{use.of}</span>
                    </span>
                    <span className="text-right tabular-nums">
                      <span className="block text-lg font-semibold">{of(use)}</span>
                      <span className="block text-quiet">{METRICS[metric === "memory" ? "cpu" : "memory"].of(use)}</span>
                    </span>
                  </motion.li>
                ))}
              </AnimatePresence>
            </ul>
          </div>
          <div>
            <h3 className="text-2xl font-semibold tracking-tight">Ask the day something</h3>
            <ul className="mt-5">
              {MOMENTS.map((moment) => (
                <li key={moment.at}>
                  <button
                    type="button"
                    onClick={() => {
                      setMetric(moment.metric);
                      go(at, moment.at, 0.9);
                    }}
                    className="flex min-h-18 w-full cursor-pointer items-center justify-between gap-4 text-left text-lg hover:text-accent"
                  >
                    <span className="font-medium">{moment.question}</span>
                    <span className="font-semibold tabular-nums">{clock(moment.at)}</span>
                  </button>
                </li>
              ))}
            </ul>
            <p className="mt-5 max-w-[46ch] text-pretty text-quiet">
              This is an invented home server. On yours, Pocketop looks at every process every 30 seconds and
              keeps a year of history.
            </p>
          </div>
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
  const paths = lines.map((line) => `M${line.map((value, x) => `${x} ${y(value).toFixed(1)}`).join("L")}`);

  return (
    <div className="relative mt-4 overflow-x-clip pb-14">
      <div className="relative h-56 border-y border-line md:h-80">
        <span className="absolute top-2 right-4 text-xs text-quiet">{scale}</span>
        {[12, 18, 0, 6].map((time) => (
          <span
            key={time}
            className="absolute inset-y-0 border-l border-line"
            style={{ left: `${(hour(time) / LAST) * 100}%` }}
          >
            <span className="absolute top-full mt-4 -translate-x-1/2 text-xs text-quiet tabular-nums">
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
          <path d={`${paths[0]}V100H0Z`} fill="url(#area)" />
          {paths.map((path, index) => (
            <path
              key={index}
              d={path}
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
          <span
            key={index}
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
