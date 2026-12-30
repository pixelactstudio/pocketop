// Recorded values from edge to edge, over any length of time: lines, layers or bars, with a time
// line that the pointer, a finger or the arrow keys move. Graphs in one `GraphGroup` share the time
// axis and the time line.
import { clean } from '@pocketop/client/check.ts';
import { gapAt, type Gap } from '@pocketop/client/events.ts';
import { gapSentence, gapWords } from '@pocketop/client/measures.ts';
import { summary } from '@pocketop/client/range.ts';
import { niceTop, stack, usualStep } from '@pocketop/client/series.ts';
import type { Point } from '@pocketop/protocol';
import {
  createContext,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
  useContext,
  useId,
  useState,
} from 'react';

import { axisOf, axisWords, broken, marksAt, nearest, paths, timeWords } from '../graph.ts';
import { Icon } from '../parts.tsx';
import { useWidth } from '../use.ts';

export type TimeSpan = { from: number; to: number };

export type Line = {
  /** `average` is drawn, `peak` is said. */
  points: readonly Point[];
  /** Such as "Down". Needed with more than one line. */
  name?: string;
  /** For lines that take turns, such as on battery and charging: each is only said where it has a value. */
  tone?: 'accent' | 'charging';
};

export type Limit = {
  value: number;
  label?: string;
  /** The values below it are the bad ones, such as free space. */
  below?: boolean;
  severity?: 'warning' | 'critical';
  /** With this, the line can be moved. */
  onChange?: (value: number) => void;
  /** By how much one press of a key moves it. A hundredth of the graph unless given. */
  step?: number;
};

/** More than this at one moment is only counted: what stands beside the pointer has to fit into the graph. */
const MOST_SAID = 3;

export type Mark = { time: number; severity: 'info' | 'warning' | 'critical'; text: string };

type Group = {
  range: TimeSpan;
  /** Where the time line stands, or null. */
  time: number | null;
  hold: (time: number | null) => void;
  pick?: (time: number) => void;
};

const GroupContext = createContext<Group | null>(null);

/** Graphs below each other that share one time axis and one time line. */
export function GraphGroup({
  range,
  moment = null,
  onPick,
  children,
}: {
  range: TimeSpan;
  /** Where the time line stands while nothing points at it, such as a moment from the address. */
  moment?: number | null;
  /** A click, a tap or Enter on a moment. */
  onPick?: (time: number) => void;
  children: ReactNode;
}) {
  const [held, hold] = useState<number | null>(null);
  const time = held ?? moment;
  return (
    <GroupContext value={{ range, time: time !== null && time >= range.from && time <= range.to ? time : null, hold, pick: onPick }}>
      <div className="graphs">
        {children}
        <Axis range={range} time={time} />
      </div>
    </GroupContext>
  );
}

/** The times below a graph, and the moment of the time line in a pill. */
function Axis({ range, time }: { range: TimeSpan; time: number | null }) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const span = range.to - range.from;
  const share = time === null ? null : (time - range.from) / span;
  const isNow = Date.now() - range.to < 5 * 60_000;
  // A time that the pill would cover, even in part, steps aside.
  const near = (at: number) => share !== null && Math.abs(at - share) * width < 80;
  return (
    <div className="graph-axis" ref={ref} aria-hidden="true">
      {/* The last time keeps clear of "Now", which stands in from the edge. */}
      {axisOf(range.from, range.to, width)
        .filter((tick) => (1 - tick.share) * width >= 96)
        .map((tick) => (
          <span key={tick.time} style={{ left: `${tick.share * 100}%`, visibility: near(tick.share) ? 'hidden' : undefined }}>
            {axisWords(tick.time, span)}
          </span>
        ))}
      <span className="end" style={{ visibility: near(1) ? 'hidden' : undefined }}>
        {isNow ? 'Now' : axisWords(range.to, span)}
      </span>
      {time !== null && share !== null && share >= 0 && share <= 1 ? (
        <b className="pill" style={{ left: `clamp(48px, ${share * 100}%, 100% - 48px)` }}>
          {timeWords(time, span)}
        </b>
      ) : null}
    </div>
  );
}

export type GraphProps = {
  /** What the graph shows, for screen readers, such as "CPU". */
  name: string;
  /** A head above the graph with this, and the value of the time line or the average and peak. */
  title?: ReactNode;
  /**
   * One line has an area below it. A second line is darker. With `layers` they are parts of a whole,
   * the largest first; with `bars` they stand beside each other.
   */
  lines: Line[];
  kind?: 'lines' | 'layers' | 'bars';
  format: (value: number) => string;
  /** The value at the upper line. A round one above the highest average unless given. */
  top?: number;
  bottom?: number;
  /** Of `top` when it is not given: 1024 for bytes. */
  base?: 10 | 1024;
  /** When nothing was recorded, from `gaps(events, points)`. */
  gaps?: Gap[];
  limit?: Limit;
  /** Events, as signs at the foot. */
  marks?: Mark[];
  height?: number;
  /** For bars: how long one stands for. From the times unless given, which needs two bars. */
  lasting?: number;
  /** Without a group around it. */
  range?: TimeSpan;
  moment?: number | null;
  onPick?: (time: number) => void;
};

/** Room above the upper line for the word of the scale. */
const TOP = 22;
const LAYER_COLORS = ['var(--layer1)', 'var(--layer2)', 'var(--layer3)', 'var(--layer4)', 'var(--layer5)'];

export function RecordedGraph({ range, moment, onPick, ...graph }: GraphProps) {
  if (useContext(GroupContext) && !range) return <Plot {...graph} />;
  return (
    <GraphGroup range={range!} moment={moment} onPick={onPick}>
      <Plot {...graph} />
    </GraphGroup>
  );
}

function Plot({
  name,
  title,
  lines,
  kind = 'lines',
  format,
  top: given,
  bottom = 0,
  base = 10,
  gaps = [],
  limit,
  marks = [],
  height = 200,
  lasting,
}: Omit<GraphProps, 'range' | 'moment' | 'onPick'>) {
  const { range, time, hold, pick } = useContext(GroupContext)!;
  const [ref, width] = useWidth<HTMLDivElement>();
  const clip = useId();
  const span = range.to - range.from;

  // For layers, every line has a value at every time of any of them: 0 where it has none.
  const times =
    kind === 'layers' || lines.some((line) => line.tone)
      ? [...new Set(lines.flatMap((line) => line.points.map((point) => point.time)))].sort((a, b) => a - b)
      : (lines[0]?.points.map((point) => point.time) ?? []);
  const step = lasting ?? (usualStep(times) || span / 240);
  const valuesOf = (line: Line) => {
    if (kind !== 'layers') return line.points.map(({ time, average }) => ({ time, value: average }));
    const at = new Map(line.points.map((point) => [point.time, point.average]));
    return times.map((time) => ({ time, value: at.get(time) ?? 0 }));
  };
  const series = lines.map(valuesOf);
  const tops = kind === 'layers' ? stack(series.map((values) => values.map(({ value }) => value))) : null;
  const drawnValues = tops
    ? tops.map((values) => values.map((value, i) => ({ time: times[i]!, value: value! })))
    : series;
  const highest = Math.max(0, ...drawnValues.flatMap((values) => values.map(({ value }) => value)));
  const top = given ?? niceTop(Math.max(highest, limit?.value ?? 0, base === 1024 ? 1024 : 1), base);
  const isEmpty = times.length === 0;

  const x = (at: number) => ((at - range.from) / span) * 1000;
  const y = (value: number) => height - 1 - Math.min(1, Math.max(0, (value - bottom) / (top - bottom || 1))) * (height - 1 - TOP);
  const drawn = drawnValues.map((values) =>
    paths(
      broken(values, step).map(({ time, value }) => [x(time), value === null ? null : y(value)] as const),
      height,
    ),
  );

  /** The point of each line at a moment. */
  const at = time === null ? null : series.map((values) => nearest(values, time, step));
  const hasAt = at?.some(Boolean) ?? false;
  const inGap = time === null ? null : gapAt(gaps, time);
  const peaks = kind === 'lines' ? lines.map((line) => summary([...line.points])) : [];

  // A value is named once: not again where the limit stands, nor on both lines where they round alike.
  const limitText = limit ? (limit.label ?? format(limit.value)) : '';
  const upper = isEmpty || format(top) === limitText ? '' : format(top);
  const half = isEmpty ? '' : format((top + bottom) / 2);
  const middle = half === limitText || half === format(top) ? '' : half;

  /** The value at the time line, in words; null where nothing was recorded. */
  const words = (): string[] => {
    if (inGap) return [gapSentence(inGap)];
    if (!at || !hasAt) return time === null ? [] : ['Nothing recorded then'];
    if (kind === 'layers') {
      const total = at.reduce((sum, point) => sum + (point?.value ?? 0), 0);
      return [format(total)];
    }
    return at.flatMap((point, i) => {
      const line = lines[i]!;
      if (!point && line.tone) return [];
      const peak = line.points.find((one) => one.time === point?.time)?.peak;
      const text = point ? format(point.value) : '–';
      const high = point && peak !== undefined && format(peak) !== text ? `, peak ${format(peak)}` : '';
      return `${line.name ? `${line.name} ` : ''}${text}${high}`;
    });
  };
  const said = words();
  const about =
    kind === 'lines'
      ? peaks.flatMap((found, i) =>
          found
            ? [
                `${lines[i]!.name ? `${lines[i]!.name}: average` : 'Average'} ${format(found.average)}, peak ${format(found.peak)} at ${timeWords(found.at, span)}`,
              ]
            : [],
        )
      : [];

  /** The time of the value nearest to the pointer, or the pointer's own where there is none. */
  const snapped = (share: number) => {
    const wanted = range.from + Math.min(1, Math.max(0, share)) * span;
    return nearest(times.map((time) => ({ time })), wanted, step)?.time ?? wanted;
  };
  const shareOf = (event: { clientX: number; currentTarget: Element }) => {
    const box = event.currentTarget.getBoundingClientRect();
    return (event.clientX - box.left) / box.width;
  };
  /** A bar stands from its time on, so the pointer in its right half must not take the next one. */
  const pointed = (event: { clientX: number; currentTarget: Element }) =>
    snapped(shareOf(event) - (kind === 'bars' ? step / span / 2 : 0));
  const follow = (event: PointerEvent<HTMLDivElement>) => hold(pointed(event));

  function key(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      if (time === null) return;
      event.preventDefault();
      return hold(null);
    }
    if ((event.key === 'Enter' || event.key === ' ') && pick && time !== null) {
      event.preventDefault();
      return pick(time);
    }
    const by = step * (event.shiftKey ? 10 : 1);
    const to = {
      ArrowLeft: (time ?? range.to) - by,
      ArrowRight: (time ?? range.to - by) + by,
      Home: range.from,
      End: range.to,
    }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    hold(snapped((to - range.from) / span));
  }

  const share = time === null ? null : (time - range.from) / span;
  const slot = (step / span) * 1000;
  const gapsShown = gaps.filter((gap) => ((Math.min(range.to, gap.to) - Math.max(range.from, gap.from)) / span) * width > 110);
  const markAt = time === null ? [] : marksAt(marks, time, step);
  const tip = (
    <>
      {markAt.slice(0, MOST_SAID).map((mark, i) => (
        <span key={i}>{clean(mark.text)}</span>
      ))}
      {markAt.length > MOST_SAID ? <span>and {markAt.length - MOST_SAID} more</span> : null}
    </>
  );

  return (
    <div className="recorded">
      {title ? (
        <div className="recorded-head">
          <h3>{title}</h3>
          {/* The hidden words keep their room, so that no graph moves below the pointer. */}
          <span className="recorded-says">
            <span className={time === null ? 'quiet' : 'gone'}>{about.join(' · ')}</span>
            {time === null ? null : <span>{said.join(' · ')}</span>}
          </span>
        </div>
      ) : null}
      <div
        ref={ref}
        className="recorded-plot"
        style={{ height }}
        tabIndex={0}
        role="slider"
        aria-label={`${name}. ${isEmpty ? 'Nothing recorded.' : `${about.join('. ')}. Arrow keys read single values.`}`}
        aria-valuemin={range.from}
        aria-valuemax={range.to}
        aria-valuenow={time ?? range.to}
        aria-valuetext={time === null ? undefined : `${said.join(', ')} at ${timeWords(time, span)}`}
        onPointerMove={follow}
        onPointerDown={follow}
        // A finger leaves when it is lifted, and what it chose stays.
        onPointerLeave={(event) => event.pointerType === 'mouse' && hold(null)}
        onBlur={() => hold(null)}
        onClick={(event) => pick?.(pointed(event))}
        onKeyDown={key}
      >
        <svg viewBox={`0 0 1000 ${height}`} preserveAspectRatio="none" aria-hidden="true">
          <path className="across" d={`M0 ${TOP}H1000M0 ${(height + TOP) / 2}H1000M0 ${height - 0.5}H1000`} />
          {kind === 'bars'
            ? series.map((values, i) =>
                values.map(({ time: start, value }) => {
                  const room = slot - 2000 / (width || 1000);
                  const wide = Math.max(1000 / (width || 1000), room / series.length);
                  return (
                    <rect
                      key={`${i} ${start}`}
                      className={i ? 'bar second' : 'bar'}
                      x={x(start) + i * wide}
                      y={y(value)}
                      width={wide}
                      height={Math.max(0, height - y(value))}
                    />
                  );
                }),
              )
            : kind === 'layers'
              ? drawn.map((path, i) => (
                  <g key={i}>
                    <path className="layer" d={path.area} style={{ fill: i === drawn.length - 1 ? 'var(--layer-rest)' : LAYER_COLORS[i] }} />
                    {i ? <path className="between" d={path.line} /> : null}
                  </g>
                ))
              : drawn.map((path, i) => (
                  <g key={i}>
                    {i === 0 || lines[i]!.tone ? <path className={`area ${lines[i]!.tone ?? ''}`} d={path.area} /> : null}
                    <path className={`line ${lines[i]!.tone ?? (i ? 'second' : '')}`} d={path.line} />
                  </g>
                ))}
          {limit ? (
            <g className={`limit ${limit.severity ?? 'warning'}`}>
              {kind === 'lines' && drawn[0] ? (
                <>
                  <clipPath id={clip}>
                    <rect x={0} width={1000} y={limit.below ? y(limit.value) : 0} height={limit.below ? height - y(limit.value) : y(limit.value)} />
                  </clipPath>
                  <path className="over" d={drawn[0].line} clipPath={`url(#${clip})`} />
                </>
              ) : null}
              <path className="at" d={`M0 ${y(limit.value)}H1000`} />
            </g>
          ) : null}
        </svg>
        <span className="scale upper">{upper}</span>
        <span className="scale" style={{ top: (height + TOP) / 2 - 18 }}>
          {middle}
        </span>
        {isEmpty ? <span className="recorded-empty quiet">Nothing was recorded in this time.</span> : null}
        {gapsShown.map((gap) => (
          <span
            key={gap.from}
            className="gap"
            style={{ left: `${((x(Math.max(range.from, gap.from)) + x(Math.min(range.to, gap.to))) / 2) / 10}%` }}
          >
            <Icon name={gap.why === 'asleep' ? 'asleep' : 'offline'} size={14} />
            {gapWords(gap, Date.now()).label}
          </span>
        ))}
        {marks
          .filter((mark) => mark.time >= range.from && mark.time <= range.to)
          .map((mark, i) => (
            <i key={i} className={`event ${mark.severity}`} style={{ left: `clamp(3px, ${x(mark.time) / 10}%, 100% - 4px)` }} />
          ))}
        {limit ? <Grip limit={limit} at={y(limit.value)} top={top} bottom={bottom} height={height} format={format} /> : null}
        {share !== null ? (
          <span className={`hold ${share > 0.65 ? 'flip' : ''}`} style={{ '--x': `${share * 100}%` } as React.CSSProperties}>
            <i className="rule" />
            {hasAt && kind !== 'bars' ? (
              <span className="dots">
                {(kind === 'layers' ? [{ value: at!.reduce((sum, one) => sum + (one?.value ?? 0), 0) }] : at!).map((point, i) =>
                  point ? <i key={i} className={lines[i]!.tone ?? (i ? 'second' : '')} style={{ top: y(point.value) }} /> : null,
                )}
              </span>
            ) : null}
            {title ? (
              markAt.length > 0 ? (
                <span className="tip">
                  <b>{timeWords(time!, span)}</b>
                  {tip}
                </span>
              ) : null
            ) : (
              <span className="tip">
                {said.map((word, i) => (
                  <b key={i}>{word}</b>
                ))}
                {tip}
                <span>{timeWords(time!, span)}</span>
              </span>
            )}
          </span>
        ) : null}
      </div>
    </div>
  );
}

/** The limit of a rule, and where it can be moved. */
function Grip({
  limit,
  at,
  top,
  bottom,
  height,
  format,
}: {
  limit: Limit;
  at: number;
  top: number;
  bottom: number;
  height: number;
  format: (value: number) => string;
}) {
  const text = limit.label ?? format(limit.value);
  const { onChange } = limit;
  if (!onChange) {
    return (
      <span className={`limit-word ${limit.severity ?? 'warning'}`} style={{ top: at - 18 }}>
        {text}
      </span>
    );
  }
  const step = limit.step ?? (top - bottom) / 100;
  const clamp = (value: number) => Math.min(top, Math.max(bottom, Math.round(value / step) * step));
  const drag = (event: PointerEvent<HTMLButtonElement>) => {
    if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
    const box = event.currentTarget.parentElement!.getBoundingClientRect();
    const share = (height - 1 - (event.clientY - box.top)) / (height - 1 - TOP);
    onChange(clamp(bottom + share * (top - bottom)));
  };
  return (
    <button
      type="button"
      role="slider"
      className={`limit-grip ${limit.severity ?? 'warning'}`}
      style={{ top: at - 14 }}
      aria-label="Limit"
      aria-orientation="vertical"
      aria-valuemin={bottom}
      aria-valuemax={top}
      aria-valuenow={limit.value}
      aria-valuetext={text}
      onPointerDown={(event) => event.currentTarget.setPointerCapture(event.pointerId)}
      onPointerMove={(event) => {
        event.stopPropagation();
        drag(event);
      }}
      onClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => {
        const by = { ArrowUp: step, ArrowRight: step, ArrowDown: -step, ArrowLeft: -step, PageUp: 10 * step, PageDown: -10 * step }[
          event.key
        ];
        if (by === undefined) return;
        event.preventDefault();
        event.stopPropagation();
        onChange(clamp(limit.value + by));
      }}
    >
      {text}
    </button>
  );
}

/** When something ran, such as a service in the last 30 days: a gap is a stop, red is a failure. */
export function Band({
  range,
  parts,
  label,
}: {
  range: TimeSpan;
  /** One after the other, such as `ran(…).parts`. What was not recorded is left out. */
  parts: readonly { from: number; to: number; state: 'running' | 'stopped' | 'failed' }[];
  /** What it says, such as "Ran 98% of the last 30 days, failed twice". */
  label: string;
}) {
  const span = range.to - range.from;
  const [ref, width] = useWidth<HTMLDivElement>();
  const x = (time: number) => Math.min(1, Math.max(0, (time - range.from) / span)) * width;
  return (
    <div className="graphs">
      <div className="band" ref={ref} role="img" aria-label={label}>
        <svg width="100%" height="36" aria-hidden="true">
          {parts.map(({ from, to, state }) => {
            if (state === 'stopped') return null;
            // A failure is seen however short it was.
            const wide = Math.max(state === 'failed' ? 4 : 0, x(to) - x(from));
            return (
              <rect key={from} className={state === 'failed' ? 'critical' : 'ran'} x={Math.min(x(from), width - wide)} width={wide} height="36" />
            );
          })}
        </svg>
      </div>
      <Axis range={range} time={null} />
    </div>
  );
}

const WORSE = { info: 0, warning: 1, critical: 2 };

/**
 * When alerts fired: a mark for each on a quiet line, as long as it lasted. Calm also where a rule
 * fired for days.
 */
export function Marks({
  range,
  marks,
  label,
}: {
  range: TimeSpan;
  /** `to` is null while it fires. */
  marks: readonly { from: number; to: number | null; severity: Mark['severity'] }[];
  label: string;
}) {
  const span = range.to - range.from;
  const [ref, width] = useWidth<HTMLDivElement>();
  const x = (time: number) => Math.min(1, Math.max(0, (time - range.from) / span)) * width;
  // The worst are drawn last, so that no other one hides them.
  const shown = marks
    .filter(({ from, to }) => from <= range.to && (to ?? range.to) >= range.from)
    .sort((a, b) => WORSE[a.severity] - WORSE[b.severity]);
  return (
    <div className="graphs">
      <div className="marks" ref={ref} role="img" aria-label={label}>
        <svg width="100%" height="36" aria-hidden="true">
          <path className="across" d={`M0 18H${width}`} />
          {shown.map(({ from, to, severity }, i) => {
            const at = Math.max(4, Math.min(x(from), width - 4));
            return (
              <g key={i} className={severity}>
                <rect x={at} y="16" width={Math.max(0, x(to ?? range.to) - at)} height="4" rx="2" />
                <circle cx={at} cy="18" r="4" />
              </g>
            );
          })}
        </svg>
      </div>
      <Axis range={range} time={null} />
    </div>
  );
}
