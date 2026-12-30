// Battery: how full it is and until when it lasts, what goes in or out, and what was recorded.
import { batteryEnd, batterySince, batteryTimes } from '@pocketop/client/battery.ts';
import { gaps } from '@pocketop/client/events.ts';
import { clock, cores, count, power, share, span } from '@pocketop/client/format.ts';
import { samplesOf } from '@pocketop/client/measures.ts';
import { byUse } from '@pocketop/client/programs.ts';
import { niceTop } from '@pocketop/client/series.ts';
import type { Battery as Cell, Point } from '@pocketop/protocol';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { stepOf } from '../graph.ts';
import { LiveGraph } from '../live-graph.tsx';
import { Icon } from '../parts.tsx';
import { RecordedGraph } from '../parts/graph.tsx';
import { programsOf } from '../parts/live-data.ts';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Beside, Figure, Head } from '../parts/stage.tsx';
import { Nothing, NotYet, useCame } from '../parts/states.tsx';
import { useAsk, useWatch } from '../use.ts';
import { Detail, Recorded, Using } from './shared.tsx';

const NEEDS = { batteries: true, processes: true };
const DAY = 86_400_000;
const DOING = { charging: 'Charging', discharging: 'On battery', full: 'Full', idle: 'Not charging' };

const iconOf = (battery: Cell) => (battery.state === 'charging' ? 'charging' : 'battery');

export default function Battery() {
  const { connection, state } = useScreen();
  useWatch(NEEDS);
  const came = useCame('batteries');
  const { live, recent } = state;
  const [chosen, setChosen] = useState(0);
  const at = chosen < live.batteries.length ? chosen : 0;
  const battery = live.batteries[at];
  // A battery is recorded under its number.
  const label = String(at);
  const isDischarging = battery?.state === 'discharging';
  const since = useAsk(
    `battery since ${label} ${battery?.state}`,
    async () => {
      const range = { from: Date.now() - DAY, to: Date.now() };
      const series = await connection.history({ range, points: 500, metrics: ['battery.discharging'] });
      return batterySince(series.find((one) => one.label === label)?.points ?? [], isDischarging);
    },
    { every: 5 * 60_000 },
  ).data;

  if (!live.time || (live.batteries.length === 0 && !came)) {
    return (
      <Detail title="Battery">
        <NotYet />
      </Detail>
    );
  }
  if (!battery) {
    return (
      <Detail title="Battery">
        <Nothing>This machine shows no battery.</Nothing>
      </Detail>
    );
  }
  const many = live.batteries.length > 1;
  const name = (i: number) => (many ? `Battery ${i + 1}` : 'Battery');
  const isCharging = battery.state === 'charging';
  const moves = isCharging || isDischarging;
  const end = batteryEnd(battery, live.time);
  const samples = samplesOf(recent, 'batteries', (then) => {
    const watts = then.batteries[at]?.watts;
    return typeof watts === 'number' ? [Math.abs(watts)] : null;
  }) as { time: number; values: number[] }[];
  const top = niceTop(Math.max(1, ...samples.map(({ values }) => values[0]!)), 10);
  const busy = byUse(programsOf(live.processes), 'cpu').filter((one) => one.cpu > 0);
  const going = isCharging ? 'Going in' : 'Going out';

  return (
    <Detail
      title={name(at)}
      stage={
        <>
          <div className="stage">
            <Head
              name="Charge"
              beside={
                end === null ? null : (
                  <Beside
                    name={isCharging ? 'Until full' : 'Time left'}
                    figure={span(end - live.time)}
                    after={`${isCharging ? 'full' : 'empty'} at ${clock(end)}`}
                  />
                )
              }
            >
              <Figure number={String(Math.round(battery.percent))} unit="%" />
              <div className="below">
                <span>
                  {DOING[battery.state]}
                  {moves && since ? ` since ${clock(since)}` : ''}
                </span>
                {battery.watts === null ? null : (
                  <span>
                    {going} {power(Math.abs(battery.watts), 1)}
                  </span>
                )}
              </div>
            </Head>
          </div>
          {battery.watts === null ? null : (
            <LiveGraph
              key={label}
              name={going}
              data={{ samples, top, words: ([watts = 0]) => [power(watts, 1)], scale: [power(top), power(top / 2)] }}
            />
          )}
        </>
      }
    >
      <div className="details-two">
        {many ? (
          <Section title={`${live.batteries.length} batteries`}>
            <ul className="items">
              {live.batteries.map((one, i) => (
                <li key={i}>
                  <button className="item details-choice" aria-pressed={i === at} onClick={() => setChosen(i)}>
                    <span className="circle">
                      <Icon name={iconOf(one)} />
                    </span>
                    <span className="words">
                      <span className="title">{name(i)}</span>
                      <span className="second">{DOING[one.state]}</span>
                    </span>
                    <span className="value">
                      <b>{share(one.percent)}</b>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </Section>
        ) : null}
        {battery.health === null && battery.cycles === null ? null : (
          <Section title="Capacity">
            <Facts
              rows={[
                battery.health !== null && ['Holds', `${share(battery.health)} of its original capacity`],
                battery.cycles !== null && ['Charge cycles', count(battery.cycles)],
              ]}
            />
          </Section>
        )}
        <Using programs={busy} value={(program) => <b>{cores(program.cpu)}</b>} processes={live.processes.length} />
      </div>
      <Recorded
        metrics={['battery.percent', 'battery.discharging']}
        draw={({ series, events }, range) => {
          const of = (metric: string) => series.find((one) => one.metric === metric && one.label === label)?.points ?? [];
          const percent = of('battery.percent');
          const discharging = of('battery.discharging');
          const times = batteryTimes(discharging, percent, stepOf(range));
          return {
            figures: percent.length
              ? [
                  { name: 'On battery', value: span(times.onBattery) },
                  { name: 'Charging', value: span(times.charging) },
                ]
              : [],
            above: percent.length ? (
              <ul className="details-keys" aria-label="Which colour is which">
                <li>
                  <i className="details-first" />
                  On battery
                </li>
                <li>
                  <i className="details-charging" />
                  Plugged in
                </li>
              </ul>
            ) : null,
            graphs: (
              <RecordedGraph
                name={`Charge of the ${many ? name(at) : 'battery'} over time`}
                lines={turns(percent, discharging)}
                format={share}
                top={100}
                gaps={gaps(events, percent)}
              />
            ),
          };
        }}
      />
    </Detail>
  );
}

/** The charge as two lines that take turns. Where it changes, both have the point, so that they meet. */
function turns(percent: Point[], discharging: Point[]) {
  const down = new Map(discharging.map(({ time, average }) => [time, average >= 0.5]));
  const isDown = percent.map(({ time }) => down.get(time) ?? false);
  return [
    { name: 'On battery', tone: 'accent' as const, points: percent.filter((_, i) => isDown[i] || isDown[i - 1]) },
    { name: 'Plugged in', tone: 'charging' as const, points: percent.filter((_, i) => !isDown[i] || !(isDown[i - 1] ?? true)) },
  ];
}
