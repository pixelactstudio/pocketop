// Temperatures: the sensor that came closest to its limit, all sensors and fans now, and one of each over time.
import { useState } from 'react';
import { View } from 'react-native';
import type { Series } from '@pocketop/protocol';
import { clean } from '@pocketop/client/check.ts';
import { clock, count, degrees, heat } from '@pocketop/client/format.ts';
import { samplesOf, together } from '@pocketop/client/measures.ts';
import { nearestToLimit, summary } from '@pocketop/client/range.ts';
import { around, fanNames, nearLimit, sensorNames } from '@pocketop/client/sensors.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { useAlerts, useMachineState } from '@/machines';
import { useSettings } from '@/settings';
import { Chips } from '@/ui/button';
import { KeyLine } from '@/ui/graphs/frame';
import { LastMinute } from '@/ui/last-minute';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { figuresOf, RecordedSection } from '@/ui/recorded-section';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Groups, Headline, SmallFigure } from '@/ui/stage';
import { useFrame, usePick, useWatch } from '@/ui/use-live';
import { BarRow } from '@/ui/values';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { temperatures: true, fans: true };
const DAY = 86_400_000;
/** More sensors stand behind "All 23". */
const SHOWN = 8;

export default function Heat() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  const now = useNow();
  // For the highest value of each sensor in the last day.
  const { data: day } = useAnswer(`heat day ${Math.floor(now / 300_000)}`, frame.status === 'online', () => {
    const range = { from: Date.now() - DAY, to: Date.now() };
    return connection.history({ range, points: 500, metrics: ['temperature.celsius'] });
  });
  const measured = usePick(connection, ({ live }) => live.temperatures.length > 0 || live.fans.length > 0);
  return (
    <MachinePage title="Temperatures" state={frame} live>
      {frame.live.time === 0 ? (
        <Waiting state={frame} />
      ) : !measured ? (
        <Says text="This machine shows no temperatures." />
      ) : (
        <Now day={day ?? []} />
      )}
    </MachinePage>
  );
}

function useScaleWords() {
  const { scale } = useSettings();
  return ({ top, bottom }: { top: number; bottom: number }) => ({
    upper: heat(top, scale),
    middle: heat((top + bottom) / 2, scale),
    lower: heat(bottom, scale),
  });
}

function Now({ day }: { day: Series[] }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const alerts = useAlerts(connection);
  const { scale } = useSettings();
  const words = useScaleWords();
  const [all, setAll] = useState(false);
  const old = state.status !== 'online';
  const ranked = nearestToLimit(state.live.temperatures, day);
  const sensor = ranked[0];
  const names = sensorNames(ranked.map(({ label }) => clean(label)));
  const nameOf = (label: string) => names.get(clean(label)) ?? clean(label);
  const fans = fanNames(state.live.fans.map(({ label }) => clean(label)));
  const own = sensor
    ? samplesOf(state.recent, 'temperatures', (live) => {
        const found = live.temperatures.find(({ label }) => label === sensor.label);
        return found ? [found.celsius] : null;
      })
    : [];
  const limit = sensor?.critical ?? null;
  const scaled = around(limit, own.map(({ values }) => values[0]!));
  return (
    <>
      <Groups>
        {sensor ? (
          <View>
            <Headline
              value={heat(sensor.celsius, scale)}
              below={[
                nameOf(sensor.label),
                limit !== null && `${degrees(limit - sensor.celsius, scale)} below its limit`,
              ]
                .filter(Boolean)
                .join(', ')}
              old={old}
            >
              {sensor.left === null ? null : (
                <SmallFigure
                  value={`${degrees(sensor.left, scale)} left`}
                  label={sensor.at === null ? 'closest, now' : `closest, ${clock(sensor.at)}`}
                />
              )}
            </Headline>
            <LastMinute
              state={state}
              what={nameOf(sensor.label)}
              format={(value) => heat(value, scale)}
              samples={own}
              {...scaled}
              scale={words(scaled)}
              limit={limit === null ? undefined : { value: limit, label: `Limit, ${heat(limit, scale)}` }}
            />
          </View>
        ) : null}
      </Groups>
      <Sheet>
        {ranked.length > 1 ? (
          <View>
            <SectionTitle
              title="Nearest to their limit"
              link={
                ranked.length > SHOWN
                  ? { label: all ? 'Fewer' : `All ${ranked.length}`, onPress: () => setAll(!all) }
                  : undefined
              }
            />
            <KeyLine entries={[{ color: 'limit', name: 'Highest of the last 24 hours' }]} />
            {ranked.slice(0, all ? undefined : SHOWN).map((one, index) => {
              const full = one.critical ?? 100;
              const alert = alerts.find((alert) => alert.subject === one.label);
              return (
                <BarRow
                  key={`${one.label} ${index}`}
                  title={nameOf(one.label)}
                  beside={one.critical === null ? undefined : `limit ${heat(one.critical, scale)}`}
                  value={heat(one.celsius, scale)}
                  share={one.celsius / full}
                  mark={one.highest / full}
                  markSays={`highest ${heat(one.highest, scale)}`}
                  sign={alert ? (alert.severity === 'critical' ? 'critical' : 'warning') : nearLimit(one.celsius, one.critical)}
                />
              );
            })}
          </View>
        ) : null}
        {state.live.fans.length > 0 ? (
          <View>
            <SectionTitle title="Fans" note="turns a minute" />
            {state.live.fans.map((fan, index) => (
              <FactRow key={`${fan.label} ${index}`} name={fans.get(clean(fan.label))!} value={count(fan.rpm)} />
            ))}
          </View>
        ) : null}
        <Recorded day={day} />
        <RecordedFans />
      </Sheet>
    </>
  );
}

function Recorded({ day }: { day: Series[] }) {
  const { connection } = useEntry();
  const { scale } = useSettings();
  const words = useScaleWords();
  // As one text, so that this only renders again when the sensors or their order change.
  const ranked = usePick(connection, ({ live }) =>
    nearestToLimit(live.temperatures, day)
      .map(({ label }) => label)
      .join('\n'),
  );
  const labels = [...new Set(ranked ? ranked.split('\n') : [])];
  const [chosen, setChosen] = useState<string | null>(null);
  const names = sensorNames(labels.map(clean));
  const nameOf = (one: string) => names.get(clean(one)) ?? clean(one);
  const label = chosen ?? labels[0];
  if (label === undefined) return null;
  const limit = connection.state.live.temperatures.find((sensor) => sensor.label === label)?.critical ?? null;
  return (
    <RecordedSection
      id={`heat ${label}`}
      by="cpu"
      label={`${nameOf(label)} over time`}
      load={async ({ range, points }) => {
        const all = await connection.history({ range, points, metrics: ['temperature.celsius'] });
        return { points: all.find((series) => series.label === label)?.points ?? [], limit };
      }}
      draw={(found) => {
        const figures = summary(found.points);
        const scaled = around(found.limit, found.points.map(({ average }) => average));
        return {
          samples: together([found.points]),
          ...scaled,
          scale: words(scaled),
          limit:
            found.limit === null ? undefined : { value: found.limit, label: `Limit, ${heat(found.limit, scale)}` },
          value: ({ values }) => heat(values[0]!, scale),
          figures: figures
            ? [
                { name: 'Average', value: heat(figures.average, scale) },
                { name: 'Highest', value: heat(figures.peak, scale) },
              ]
            : undefined,
        };
      }}
    >
      {labels.length > 1 ? (
        <Chips
          label="Sensor"
          options={labels.map(nameOf)}
          value={nameOf(label)}
          onChange={(name) => setChosen(labels.find((one) => nameOf(one) === name) ?? null)}
          top={4}
          bottom={8}
        />
      ) : null}
    </RecordedSection>
  );
}

const turns = (rpm: number) => `${count(Math.round(rpm))} rpm`;

function RecordedFans() {
  const { connection } = useEntry();
  // As one text, so that this only renders again when there are other fans.
  const all = usePick(connection, ({ live }) => live.fans.map(({ label }) => label).join('\n'));
  const labels = all ? all.split('\n') : [];
  const [chosen, setChosen] = useState<string | null>(null);
  const names = fanNames(labels.map(clean));
  const nameOf = (one: string) => names.get(clean(one)) ?? clean(one);
  const label = labels.find((one) => one === chosen) ?? labels[0];
  if (label === undefined) return null;
  return (
    <RecordedSection
      title="Fans, recorded"
      id={`fan ${label}`}
      by="cpu"
      label={`${nameOf(label)} over time`}
      load={async ({ range, points }) => {
        const found = await connection.history({ range, points, metrics: ['fan.rpm'] });
        return found.find((series) => series.label === label)?.points ?? [];
      }}
      draw={(points) => {
        const top = niceTop(Math.max(1000, ...points.map(({ average }) => average)), 10);
        return {
          samples: together([points]),
          top,
          scale: { upper: turns(top), middle: turns(top / 2) },
          value: ({ values }) => turns(values[0]!),
          figures: figuresOf(points, turns, ['Average', 'Highest']),
        };
      }}
    >
      {labels.length > 1 ? (
        <Chips
          label="Fan"
          options={labels.map(nameOf)}
          value={nameOf(label)}
          onChange={(name) => setChosen(labels.find((one) => nameOf(one) === name) ?? null)}
          top={4}
          bottom={8}
        />
      ) : null}
    </RecordedSection>
  );
}
