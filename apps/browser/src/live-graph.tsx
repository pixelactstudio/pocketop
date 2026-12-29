// The last minute, moving. A new value comes in from the right: the drawing starts one second to the
// right and slides into place, so it is drawn once a second and not for every frame.
import { clockExactly } from '@pocketop/client/format.ts';
import { type KeyboardEvent, type PointerEvent, useLayoutEffect, useRef, useState } from 'react';

import { paths } from './graph.ts';

const HEIGHT = 260;
const TOP = 26;
const MINUTE = 60_000;
/** A value arrives each second, so the drawing is a 60th of its width behind when it is drawn. */
const BEHIND = 1 / 60;

export type Sample = { time: number; values: number[] };

export type GraphData = {
  /** The last minute, the oldest first. All samples have the same number of values. */
  samples: Sample[];
  top: number;
  /** The values are layers on each other, and the first one is the sum of all. */
  layers?: string[];
  words: (values: number[]) => string[];
  scale: [upper: string, middle: string];
};

const y = (value: number, top: number) => HEIGHT - 1 - Math.min(1, Math.max(0, value / top)) * (HEIGHT - 1 - TOP);

export function LiveGraph({ name, data }: { name: string; data: GraphData }) {
  const plot = useRef<SVGSVGElement>(null);
  const slide = useRef<Animation>(null);
  /** Where the pointer is, and what the graph showed when it came: it stands still under it. */
  const [held, setHeld] = useState<{ cursor: number; data: GraphData; offset: number } | null>(null);
  const { samples, top, layers, words, scale } = held?.data ?? data;
  const end = samples.at(-1)?.time ?? 0;

  useLayoutEffect(() => {
    if (held || !plot.current?.animate || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    slide.current = plot.current.animate(
      [{ transform: `translateX(${BEHIND * 100}%)` }, { transform: 'translateX(0)' }],
      { duration: 1000, easing: 'linear', fill: 'forwards' },
    );
  }, [end, held === null]);

  const x = (time: number) => 1000 * (1 - (end - time) / MINUTE);
  const count = samples.at(-1)?.values.length ?? 0;
  const drawn = Array.from({ length: count }, (_, i) =>
    paths(
      samples.map((sample) => [x(sample.time), y(layers ? sum(sample.values.slice(i)) : sample.values[i]!, top)]),
      HEIGHT,
    ),
  );

  /** The sample nearest to the pointer, and where it stands as a share of the width. */
  const nearestTo = (cursor: number, offset: number) => {
    const time = end - (1 + offset - cursor) * MINUTE;
    let best: Sample | undefined;
    for (const sample of samples) if (!best || Math.abs(sample.time - time) < Math.abs(best.time - time)) best = sample;
    return best && { sample: best, share: Math.min(1, Math.max(0, x(best.time) / 1000 + offset)) };
  };
  const at = held ? nearestTo(held.cursor, held.offset) : undefined;

  function hold(cursor: number) {
    if (held) return setHeld({ ...held, cursor: Math.min(1, Math.max(0, cursor)) });
    const animation = slide.current;
    animation?.pause();
    const progress = Math.min(1, Number(animation?.currentTime ?? 1000) / 1000);
    setHeld({ cursor: Math.min(1, Math.max(0, cursor)), data, offset: (1 - progress) * BEHIND });
  }

  const follow = (event: PointerEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    hold((event.clientX - box.left) / box.width);
  };

  function key(event: KeyboardEvent) {
    if (event.key === 'Escape') return setHeld(null);
    const by = { ArrowLeft: -BEHIND, ArrowRight: BEHIND, Home: -1, End: 1 }[event.key];
    if (by === undefined) return;
    event.preventDefault();
    hold((held?.cursor ?? 1) + by);
  }

  const latest = samples.at(-1);
  const said = at ? `${words(at.sample.values).join(', ')} at ${clockExactly(at.sample.time)}` : undefined;

  return (
    <>
      <div
        className="live"
        tabIndex={0}
        role="slider"
        aria-label={`${name} over the last minute${latest ? `, now ${words(latest.values).join(', ')}` : ''}. Arrow keys read single values.`}
        aria-valuemin={0}
        aria-valuemax={60}
        aria-valuenow={Math.round((held?.cursor ?? 1) * 60)}
        aria-valuetext={said}
        onPointerMove={follow}
        onPointerDown={follow}
        onPointerLeave={() => setHeld(null)}
        onPointerCancel={() => setHeld(null)}
        onBlur={() => setHeld(null)}
        onKeyDown={key}
      >
        <svg className="live-plot" viewBox={`0 0 1000 ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true">
          <path className="across" d={`M0 ${TOP}H1000M0 ${(HEIGHT + TOP) / 2}H1000M0 ${HEIGHT - 0.5}H1000`} />
        </svg>
        <svg className="live-plot moving" ref={plot} viewBox={`0 0 1000 ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true">
          {layers ? (
            <>
              {drawn.map((path, i) => (
                <path key={i} d={path.area} style={{ fill: layers[i] }} />
              ))}
              {drawn.slice(1).map((path, i) => (
                <path key={i} className="between" d={path.line} />
              ))}
            </>
          ) : (
            <>
              {drawn[0] ? <path className="area" d={drawn[0].area} /> : null}
              {drawn.map((path, i) => (
                <path key={i} className={`line ${i ? 'second' : ''}`} d={path.line} />
              ))}
            </>
          )}
        </svg>
        <span className="scale upper">{scale[0]}</span>
        {/* Tiny values round alike. */}
        <span className="scale middle">{scale[1] === scale[0] ? '' : scale[1]}</span>
        {held && at ? (
          <span
            className={`hold ${at.share > 0.72 ? 'flip' : ''}`}
            style={{ '--x': `${at.share * 100}%` } as React.CSSProperties}
          >
            <i className="rule" />
            <span className="dots">
              {(layers ? [sum(at.sample.values)] : at.sample.values).map((value, i) => (
                <i key={i} className={i ? 'second' : ''} style={{ top: `${(y(value, top) / HEIGHT) * 100}%` }} />
              ))}
            </span>
            <span className="tip">
              {words(at.sample.values).map((word, i) => (
                <b key={i}>{word}</b>
              ))}
              <span>{clockExactly(at.sample.time)}</span>
            </span>
          </span>
        ) : null}
      </div>
      <div className="times" aria-hidden="true">
        <span>1 min ago</span>
        <span>30 s ago</span>
        <span>Now</span>
      </div>
    </>
  );
}

const sum = (values: number[]) => values.reduce((total, value) => total + value, 0);
