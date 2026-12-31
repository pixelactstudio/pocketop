// Heat: the sensor that came closest to its limit, all sensors and fans now, and one over time.
import { clean } from '@pocketop/client/check.ts';
import { gaps } from '@pocketop/client/events.ts';
import { clock, count, degrees, heat, heatParts } from '@pocketop/client/format.ts';
import { curve } from '@pocketop/client/live.ts';
import { nearestToLimit, summary, type Sensor } from '@pocketop/client/range.ts';
import { around, nearLimit, sensorNames } from '@pocketop/client/sensors.ts';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { LiveGraph } from '../live-graph.tsx';
import { RecordedGraph } from '../parts/graph.tsx';
import { Sign } from '../parts/heads.tsx';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Beside, Figure, Head } from '../parts/stage.tsx';
import { Nothing, NotYet, useCame } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import { useScale } from '../prefs.ts';
import { useAsk, useWatch } from '../use.ts';
import { worstAbout } from '../words.ts';
import { Detail, Recorded } from './shared.tsx';

const NEEDS = { temperatures: true, fans: true };

/** `Fan, processor`: apart from the sensor of the same name. */
const fanName = (label: string) => (/fan/i.test(label) ? label : `Fan, ${label.replace(/^[A-Z](?=[a-z])/, (letter) => letter.toLowerCase())}`);
const DAY = 86_400_000;

export default function Heat() {
  const scale = useScale();
  const { connection, machine, state } = useScreen();
  useWatch(NEEDS);
  const came = useCame('temperatures');
  const { live, recent, alerts, tooOldFor } = state;
  const [chosen, setChosen] = useState<string | null>(null);
  // For the highest value of each sensor in the last day.
  const day = useAsk(
    'heat day',
    () => connection.history({ range: { from: Date.now() - DAY, to: Date.now() }, points: 500, metrics: ['temperature.celsius'] }),
    { every: 5 * 60_000 },
  ).data;

  if (!live.time || (live.temperatures.length === 0 && live.fans.length === 0 && !came)) {
    return (
      <Detail title="Temperatures">
        <NotYet />
      </Detail>
    );
  }
  const ranked = nearestToLimit(live.temperatures, day ?? []);
  const names = sensorNames(live.temperatures.map(({ label }) => clean(label)));
  const nameOf = (label: string) => names.get(clean(label)) ?? clean(label);
  const leftNow = (one: Sensor) => (one.critical === null ? null : one.critical - one.celsius);
  const sensor = ranked.find((one) => one.label === chosen) ?? ranked[0];
  const limit = sensor?.critical ?? null;
  const dots = sensor
    ? curve(recent, 'temperatures', (then) => then.temperatures.find(({ label }) => label === sensor.label)?.celsius)
    : [];
  const { top } = around(limit, dots.map(({ value }) => value));
  const sign = ({ label, celsius, critical }: Sensor) => {
    const near = nearLimit(celsius, critical);
    return <Sign of={worstAbout(alerts, label) ?? (near && { severity: near })} />;
  };

  if (!sensor && live.fans.length === 0) {
    return (
      <Detail title="Temperatures">
        <Nothing>This machine shows no temperatures.</Nothing>
      </Detail>
    );
  }
  const columns: Column<Sensor>[] = [
    { id: 'name', name: 'Sensor', by: (one) => nameOf(one.label) },
    { id: 'now', name: 'Now', by: (one) => one.celsius, className: 'details-degrees' },
    { id: 'highest', name: 'Highest 24 h', by: (one) => one.highest, className: 'details-degrees details-wide' },
    { id: 'limit', name: 'Limit', by: (one) => one.critical, className: 'details-degrees details-wide' },
    { id: 'left', name: 'To the limit', by: leftNow, className: 'details-degrees details-left' },
  ];

  return (
    <Detail
      title="Temperatures"
      stage={
        sensor ? (
          <>
            <div className="stage">
              <Head
                name="Temperature"
                beside={
                  // Now is said below the value.
                  sensor.left === null || sensor.at === null ? null : (
                    <Beside
                      name="Closest in 24 hours"
                      figure={degrees(Math.abs(sensor.left), scale)}
                      after={`${sensor.left < 0 ? 'over' : 'left'} at ${clock(sensor.at)}`}
                    />
                  )
                }
              >
                <Figure {...heatParts(sensor.celsius, scale)} />
                <div className="below">
                  {nameOf(sensor.label)}
                  {limit !== null ? (
                    <span>
                      {degrees(Math.abs(limit - sensor.celsius), scale)} {sensor.celsius > limit ? 'above' : 'below'} its limit
                    </span>
                  ) : null}
                </div>
              </Head>
            </div>
            <LiveGraph
              key={sensor.label}
              name={nameOf(sensor.label)}
              data={{
                samples: dots.map(({ time, value }) => ({ time, values: [value] })),
                top,
                words: ([value = 0]) => [heat(value, scale)],
                scale: [heat(top, scale), heat(top / 2, scale)],
              }}
            />
          </>
        ) : null
      }
    >
      <div className="details-two">
        {ranked.length > 0 ? (
          <Section title="Sensors">
            <Table
              label="Temperatures"
              columns={columns}
              rows={ranked}
              keyOf={(one) => one.label}
              initial={{ by: 'left', isDown: false }}
              noun="sensors"
              first={8}
              isLive
            >
              {(one) => (
                <tr key={one.label}>
                  <th scope="row">
                    <button
                      className="details-sensor"
                      aria-pressed={one.label === sensor?.label}
                      title="Show this sensor above and below"
                      onClick={() => setChosen(one.label)}
                    >
                      {sign(one)}
                      <span>{nameOf(one.label)}</span>
                    </button>
                  </th>
                  <td className="details-degrees">
                    <b>{heat(one.celsius, scale)}</b>
                  </td>
                  <td className="details-degrees details-wide">{heat(one.highest, scale)}</td>
                  <td className="details-degrees details-wide">
                    {one.critical === null ? <span className="dash">–</span> : heat(one.critical, scale)}
                  </td>
                  <td className="details-degrees details-left">
                    {one.critical === null ? <span className="dash">–</span> : degrees(one.critical - one.celsius, scale)}
                  </td>
                </tr>
              )}
            </Table>
          </Section>
        ) : null}
        {live.fans.length > 0 ? (
          <Section title="Fans" aside={<span className="quiet">turns a minute</span>}>
            <Facts rows={live.fans.map((fan) => [clean(fan.label), count(fan.rpm)])} />
          </Section>
        ) : tooOldFor.includes('fans') ? (
          <Section title="Fans">
            <Nothing>Fans show after an update of Pocketop on {clean(machine.name)}.</Nothing>
          </Section>
        ) : null}
      </div>
      <Recorded
        metrics={['temperature.celsius', 'fan.rpm']}
        by="cpu"
        draw={({ series, events }) => {
          const points = series.find((one) => one.metric === 'temperature.celsius' && one.label === sensor?.label)?.points ?? [];
          const fans = series.filter((one) => one.metric === 'fan.rpm');
          const figures = summary(points);
          const off = gaps(events, points);
          const values = around(limit, points.map(({ average }) => average));
          return {
            figures: figures
              ? [
                  { name: 'Average', value: heat(figures.average, scale) },
                  { name: 'Highest', value: heat(figures.peak, scale) },
                ]
              : [],
            main: points,
            graphs: (
              <>
                {sensor ? (
                  <RecordedGraph
                    name={`${nameOf(sensor.label)} over time`}
                    title={nameOf(sensor.label)}
                    lines={[{ points }]}
                    format={(value) => heat(value, scale)}
                    top={values.top}
                    bottom={values.bottom}
                    gaps={off}
                    limit={limit === null ? undefined : { value: limit, label: `Limit, ${heat(limit, scale)}` }}
                  />
                ) : null}
                {fans.map((fan) => (
                  <RecordedGraph
                    key={fan.label}
                    name={`${clean(fan.label)} over time`}
                    title={fanName(clean(fan.label))}
                    lines={[{ points: fan.points }]}
                    format={(value) => `${count(Math.round(value))} rpm`}
                    gaps={off}
                    height={96}
                  />
                ))}
              </>
            ),
          };
        }}
      />
    </Detail>
  );
}
