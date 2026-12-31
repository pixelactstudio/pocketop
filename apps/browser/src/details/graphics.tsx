// The graphics cards: use, heat and power now, the memory by program, and what was recorded. With
// several cards, one of them is chosen.
import { clean } from '@pocketop/client/check.ts';
import { gaps } from '@pocketop/client/events.ts';
import { heat, partOf, plural, power, share, size } from '@pocketop/client/format.ts';
import { curve, percent } from '@pocketop/client/live.ts';
import { holes } from '@pocketop/client/measures.ts';
import { summary } from '@pocketop/client/range.ts';
import { niceTop } from '@pocketop/client/series.ts';
import type { Gpu, Metric } from '@pocketop/protocol';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { LiveGraph } from '../live-graph.tsx';
import { ProgramMark, Icon } from '../parts.tsx';
import { Chips } from '../parts/controls.tsx';
import { type Line, RecordedGraph } from '../parts/graph.tsx';
import { GpuHead } from '../parts/heads.tsx';
import { Section } from '../parts/page.tsx';
import { Fold, LinkItem } from '../parts/rows.tsx';
import { Nothing, NotYet, useCame } from '../parts/states.tsx';
import { type Scale, useScale } from '../prefs.ts';
import { useWatch } from '../use.ts';
import { Detail, Recorded } from './shared.tsx';

const NEEDS = { gpus: true, temperatures: true };
/** Sensors that are about a graphics card, to know its limit. */
const SENSOR = /graphics|gpu|radeon|nvidia|nouveau|junction/i;

const SHOWN = { use: 'Use', heat: 'Temperature', power: 'Power' };
type Shown = keyof typeof SHOWN;
const READ: Record<Shown, (gpu: Gpu) => number | null> = {
  use: (gpu) => gpu.usage,
  heat: (gpu) => gpu.celsius,
  power: (gpu) => gpu.watts,
};

export default function Graphics() {
  const scale = useScale();
  const { machine, connection, state, online, now } = useScreen();
  useWatch(NEEDS);
  const came = useCame('gpus');
  const [chosen, setChosen] = useState(0);
  const [shown, setShown] = useState<Shown>('use');
  const { live, recent, alerts } = state;
  const { gpus } = live;

  if (!live.time || (gpus.length === 0 && !came)) {
    return (
      <Detail title="Graphics card">
        <NotYet />
      </Detail>
    );
  }
  // Two cards of one kind need a number to be told apart.
  const names = gpus.map((gpu) => clean(gpu.name));
  const labels = names.map((name, i) => (names.indexOf(name) === names.lastIndexOf(name) ? name : `${name} ${i + 1}`));
  const index = gpus[chosen] ? chosen : 0;
  const gpu = gpus[index];
  if (!gpu) {
    return (
      <Detail title="Graphics card">
        <Nothing>This machine shows no graphics card.</Nothing>
      </Detail>
    );
  }
  const offered = (Object.keys(SHOWN) as Shown[]).filter((one) => one === 'use' || READ[one](gpu) !== null);
  const graph = offered.includes(shown) ? shown : 'use';
  const dots = curve(recent, 'gpus', (then) => (then.gpus[index] ? READ[graph](then.gpus[index]) : null));
  const limit = live.temperatures.find(({ label, critical }) => critical !== null && SENSOR.test(label))?.critical;
  const top =
    graph === 'use' ? 100 : graph === 'heat' ? (limit ?? 100) : niceTop(Math.max(1, ...dots.map(({ value }) => value)), 10);
  const words = (value: number) => (graph === 'use' ? share(value) : graph === 'heat' ? heat(value, scale) : power(value));
  const programs = gpu.programs ?? [];
  const { memoryUsed, memoryTotal } = gpu;

  return (
    <Detail
      title={gpus.length > 1 ? 'Graphics cards' : 'Graphics card'}
      second={labels[index]}
      stage={
        <>
          <div className="stage">
            <GpuHead
              live={{ ...live, gpus: [gpu] }}
              recent={recent}
              alerts={alerts}
              connection={connection}
              online={online}
              now={now}
            />
          </div>
          {gpu.asleep ? (
            <p className="details-note quiet">Reading it would wake it.</p>
          ) : (
            <>
              <LiveGraph
                key={`${index} ${graph}`}
                name={`${SHOWN[graph]} of ${labels[index]}`}
                data={{
                  samples: dots.map(({ time, value }) => ({ time, values: [value] })),
                  top,
                  words: ([value = 0]) => [words(value)],
                  scale: [words(top), words(top / 2)],
                }}
              />
              {offered.length > 1 ? (
                <Chips
                  label="What the graph shows"
                  options={Object.fromEntries(offered.map((one) => [one, SHOWN[one]])) as Record<Shown, string>}
                  value={graph}
                  onChange={setShown}
                />
              ) : null}
            </>
          )}
        </>
      }
    >
      <div className="details-two">
        {gpus.length > 1 ? (
          <Section title={plural(gpus.length, 'card')}>
            <ul className="items">
              {gpus.map((one, i) => (
                <li key={i}>
                  <button className="item details-choice" aria-pressed={i === index} onClick={() => setChosen(i)}>
                    <span className="circle">
                      <Icon name={one.asleep ? 'asleep' : 'graphics'} />
                    </span>
                    <span className="words">
                      <span className="title">{labels[i]}</span>
                      <span className="second">
                        {[
                          one.memoryUsed !== null && one.memoryTotal !== null && partOf(one.memoryUsed, one.memoryTotal),
                          one.celsius !== null && heat(one.celsius, scale),
                          one.watts !== null && power(one.watts),
                        ]
                          .filter(Boolean)
                          .join(', ')}
                      </span>
                    </span>
                    <span className="value">
                      <b>{one.asleep ? 'Asleep' : one.usage === null ? '–' : share(one.usage)}</b>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </Section>
        ) : null}
        {!gpu.asleep && memoryUsed !== null ? (
          <Section
            title="Memory of the card"
            aside={<span className="quiet">{memoryTotal === null ? size(memoryUsed) : partOf(memoryUsed, memoryTotal)}</span>}
          >
            {memoryTotal ? (
              <div className="details-full" role="img" aria-label={`${share(percent(memoryUsed, memoryTotal))} of the memory is used`}>
                <i style={{ width: `${Math.min(100, percent(memoryUsed, memoryTotal))}%` }} />
              </div>
            ) : null}
            <Fold items={programs} keyOf={(program) => program.name} label="Programs on the card">
              {(program) => (
                <LinkItem
                  to="/machines/$id/running/app/$name"
                  params={{ id: machine.id, name: program.name }}
                  mark={<ProgramMark name={program.name} inside={null} />}
                  name={clean(program.name)}
                  value={
                    <>
                      {memoryTotal ? <span className="quiet">{share(percent(program.memory, memoryTotal))}</span> : null}{' '}
                      <b>{size(program.memory)}</b>
                    </>
                  }
                />
              )}
            </Fold>
          </Section>
        ) : null}
      </div>
      <CardRecorded key={index} name={gpu.name} asleep={gpu.asleep} />
    </Detail>
  );
}

const metricsOf = (scale: Scale): { metric: Metric; name: string; format: (value: number) => string; top?: number }[] => [
  { metric: 'gpu.used_percent', name: 'Use', format: share, top: 100 },
  { metric: 'gpu.memory_used_percent', name: 'Memory', format: share, top: 100 },
  { metric: 'gpu.celsius', name: 'Temperature', format: (value) => heat(value, scale) },
  { metric: 'gpu.watts', name: 'Power', format: power },
];

function CardRecorded({ name, asleep }: { name: string; asleep: boolean }) {
  const metrics = metricsOf(useScale());
  return (
    <Recorded
      metrics={metrics.map(({ metric }) => metric)}
      by="cpu"
      draw={({ series, events, range }) => {
        const found = metrics.map((one) => ({
          ...one,
          points: series.find((each) => each.metric === one.metric && each.label === name)?.points ?? [],
        })).filter(({ points }) => points.length > 0);
        const use = found.find(({ metric }) => metric === 'gpu.used_percent')?.points ?? [];
        // Where only the card has nothing, it slept. Not at the start, where the records can begin.
        const step = (range.to - range.from) / 240;
        const slept = use.length
          ? holes(use.map(({ time }) => time), range, step).filter(({ from }) => from > range.from)
          : [];
        const off = gaps(events, use);
        const own = slept
          .filter((gap) => !off.some((one) => one.from < gap.to && one.to > gap.from))
          .map((gap) => ({ ...gap, why: 'asleep' as const }));
        const figures = summary(use);
        return {
          figures: figures
            ? [
                { name: own.length || asleep ? 'Average use while awake' : 'Average use', value: share(figures.average) },
                { name: 'Peak use', value: share(figures.peak) },
              ]
            : [],
          main: use,
          graphs: found.length ? (
            found.map(({ metric, name: title, format, top, points }) => {
              const lines: Line[] = [{ points }];
              return (
                <RecordedGraph
                  key={metric}
                  name={`${title} of the card`}
                  title={title}
                  lines={lines}
                  format={format}
                  top={top}
                  gaps={[...off, ...own]}
                  height={metric === 'gpu.used_percent' ? 200 : 120}
                />
              );
            })
          ) : (
            <RecordedGraph name="Use of the card" lines={[{ points: [] }]} format={share} top={100} />
          ),
        };
      }}
    />
  );
}
