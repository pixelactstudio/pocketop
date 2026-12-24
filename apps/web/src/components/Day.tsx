import { type ReactNode, useState } from "react";
import docker from "#/images/apps/docker.svg";
import ffmpeg from "#/images/apps/ffmpeg.svg";
import jellyfin from "#/images/apps/jellyfin.svg";
import node from "#/images/apps/nodedotjs.svg";
import ollama from "#/images/apps/ollama.svg";
import java from "#/images/apps/openjdk.svg";
import postgres from "#/images/apps/postgresql.svg";
import { clock, hour, LAST, type Metric, METRICS, MOMENTS, ran } from "#/lib/day";

const ICONS: Record<string, string> = { dockerd: docker, ffmpeg, java, jellyfin, node, ollama, postgres };

/** The headline and a day to look through. Both show the same moment. */
export function Day({ children }: { children: ReactNode }) {
  const [at, setAt] = useState(MOMENTS[0]!.at);
  const [metric, setMetric] = useState(MOMENTS[0]!.metric);
  const { label, value, of } = METRICS[metric];
  const time = clock(at);

  return (
    <>
      <div className="wrap pt-12 md:pt-20">
        <h1 className="max-w-[17ch] text-[clamp(2.75rem,1.5rem+5.4vw,5.75rem)] leading-[0.98] font-semibold tracking-[-0.045em]">
          What was your computer doing at <span className="text-accent tabular-nums">{time}</span>?
        </h1>
        {children}
        <div className="mt-12 flex flex-wrap items-end justify-between gap-x-8 gap-y-4 md:mt-16">
          <div role="group" aria-label="What the graph shows" className="-ml-1 flex max-sm:-mr-4">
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
          <p className="text-2xl font-semibold tracking-tight tabular-nums md:text-3xl">{value(at)}</p>
        </div>
      </div>

      <Graph metric={metric} at={at} onChange={setAt} label={`${time}, ${label} ${value(at)}`} />

      <div className="relative rounded-t-[1.75rem] bg-sheet">
        <div className="wrap grid gap-x-20 gap-y-14 py-12 md:py-16 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
          <section>
            <h2 className="text-xl font-semibold tracking-tight">
              What ran at <span className="tabular-nums">{time}</span>
            </h2>
            <ul className="mt-4">
              {ran(at, metric).map((use) => (
                <li key={use.name} className="flex h-16 items-center gap-4">
                  <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-raised font-semibold">
                    {ICONS[use.name] ? (
                      <span
                        className="size-5 bg-current mask-contain mask-center mask-no-repeat"
                        style={{ maskImage: `url("${ICONS[use.name]}")` }}
                      />
                    ) : (
                      use.name[0]!.toUpperCase()
                    )}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate font-medium">{use.name}</span>
                    <span className="block truncate text-sm text-quiet">{use.of}</span>
                  </span>
                  <span className="text-right tabular-nums">
                    <span className="block font-semibold">{of(use)}</span>
                    <span className="block text-sm text-quiet">
                      {METRICS[metric === "memory" ? "cpu" : "memory"].of(use)}
                    </span>
                  </span>
                </li>
              ))}
            </ul>
          </section>
          <section>
            <h2 className="text-xl font-semibold tracking-tight">Ask the day something</h2>
            <ul className="mt-4">
              {MOMENTS.map((moment) => (
                <li key={moment.at}>
                  <button
                    type="button"
                    onClick={() => {
                      setAt(moment.at);
                      setMetric(moment.metric);
                    }}
                    className="flex min-h-16 w-full cursor-pointer items-center justify-between gap-4 text-left hover:text-accent"
                  >
                    <span className="font-medium">{moment.question}</span>
                    <span className="font-semibold tabular-nums">{clock(moment.at)}</span>
                  </button>
                </li>
              ))}
            </ul>
            <p className="mt-4 max-w-[46ch] text-sm text-pretty text-quiet">
              This is an invented home server. On yours, Pocketop records every process every 30 seconds,
              and keeps what it saw for a year.
            </p>
          </section>
        </div>
      </div>
    </>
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
      <div className="relative h-56 border-y border-line md:h-72">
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
