// Power: what the processor and the graphics cards draw now, the energy over time with its cost, and
// this month of all machines. Only what a machine measures.
import { clean } from '@pocketop/client/check.ts';
import {
  allPower,
  averagePerDay,
  type BarsOf,
  CURRENCIES,
  ENERGY_STEP,
  energyBars,
  kwh,
  kwhByPart,
  kwhPer,
  monthOf,
  POWER,
  priceOf,
  wattsByPart,
} from '@pocketop/client/energy.ts';
import { inSteps } from '@pocketop/client/fired.ts';
import { cores, energyParts, midnight, money, moneyParts, power, share } from '@pocketop/client/format.ts';
import { samplesOf } from '@pocketop/client/measures.ts';
import { byUse } from '@pocketop/client/programs.ts';
import { niceTop } from '@pocketop/client/series.ts';
import { Link, useNavigate } from '@tanstack/react-router';
import { type ReactNode, useState } from 'react';

import { useApp, useScreen } from '../context.ts';
import { type Range, RANGES } from '../graph.ts';
import { LiveGraph } from '../live-graph.tsx';
import { useStates } from '../machines/use-states.ts';
import { Ranges } from '../parts/controls.tsx';
import { NumberField } from '../parts/form.tsx';
import { GraphGroup, RecordedGraph } from '../parts/graph.tsx';
import { programsOf } from '../parts/live-data.ts';
import { Section } from '../parts/page.tsx';
import { LinkItem } from '../parts/rows.tsx';
import { Figure, Figures, Head } from '../parts/stage.tsx';
import { Answer, Nothing, NotYet, useCame } from '../parts/states.tsx';
import { useAsk, useWatch } from '../use.ts';
import { ALL_RANGES, Detail, Using } from './shared.tsx';

const NEEDS = { cpu: true, gpus: true, processes: true };
const NOTHING = {};
const HOUR = 3_600_000;
const BARS: Record<Range, BarsOf> = { '1h': 'Hour', '24h': 'Day', '7d': 'Week', '30d': 'Month', '1y': 'Year' };
const EACH: Record<Range, string> = {
  '1h': 'Energy each 5 minutes',
  '24h': 'Energy each hour',
  '7d': 'Energy each day',
  '30d': 'Energy each day',
  '1y': 'Energy each month',
};
const PRICE_KEY = 'pocketop-price';

type Price = { text: string; currency: string };
type Cost = { price: number; currency: string } | null;

/** The price of electricity stays in this browser, as it stays in the phone with the app. */
function usePrice() {
  const [price, setPrice] = useState<Price>(() => {
    try {
      const { text, currency } = JSON.parse(localStorage.getItem(PRICE_KEY) ?? '{}') as Partial<Price>;
      return {
        text: typeof text === 'string' ? text.slice(0, 12) : '',
        currency: CURRENCIES.find((one) => one === currency) ?? CURRENCIES[0]!,
      };
    } catch {
      return { text: '', currency: CURRENCIES[0]! };
    }
  });
  const keep = (next: Price) => {
    setPrice(next);
    try {
      localStorage.setItem(PRICE_KEY, JSON.stringify(next));
    } catch {
      // Without storage it holds until the page is left.
    }
  };
  const value = priceOf(price.text);
  const cost: Cost = value === null ? null : { price: value, currency: price.currency };
  return { price, keep, cost };
}

export default function Power() {
  const { machine, state } = useScreen();
  useWatch(NEEDS);
  const came = useCame('gpus');
  const { live, recent, tooOldFor } = state;
  const price = usePrice();
  const [processor, graphics] = wattsByPart(live);

  if (!live.time || (processor === null && graphics === null && !came)) {
    return (
      <Detail title="Power">
        <NotYet />
      </Detail>
    );
  }
  const isOld = processor === null && tooOldFor.includes('processorWatts');
  const update = `The processor's power shows after an update of Pocketop on ${clean(machine.name)}.`;
  if (processor === null && graphics === null) {
    return (
      <Detail title="Power">
        <Nothing>{isOld ? update : 'This machine does not measure its power.'}</Nothing>
      </Detail>
    );
  }
  const both = processor !== null && graphics !== null;
  const what = both ? 'Processor and graphics cards' : processor === null ? 'Graphics cards' : 'Processor';
  const samples = samplesOf(recent, 'cpu', (then) => {
    const [one, two] = wattsByPart(then);
    return one === null && two === null ? null : both ? [one ?? 0, two ?? 0] : [(one ?? 0) + (two ?? 0)];
  }) as { time: number; values: number[] }[];
  const top = niceTop(Math.max(10, ...samples.map(({ values }) => values.reduce((sum, one) => sum + one, 0))), 10);
  const there = { params: { id: machine.id }, className: 'details-link' };

  return (
    <Detail
      title="Power"
      stage={
        <>
          <div className="stage">
            <Head name="Power">
              <Figure number={((processor ?? 0) + (graphics ?? 0)).toFixed(0)} unit="W" />
              <div className="below">{what}, not the whole computer</div>
              {both ? (
                <ul className="details-keys" aria-label="The parts">
                  <li>
                    <i style={{ background: 'var(--layer1)' }} />
                    <Link to="/machines/$id/cpu" {...there}>
                      Processor
                    </Link>
                    <b>{power(processor)}</b>
                  </li>
                  <li>
                    <i style={{ background: 'var(--layer3)' }} />
                    <Link to="/machines/$id/graphics" {...there}>
                      Graphics cards
                    </Link>
                    <b>{power(graphics)}</b>
                  </li>
                </ul>
              ) : null}
              {isOld ? <div className="below">{update}</div> : null}
            </Head>
          </div>
          <LiveGraph
            name="Power"
            data={{
              samples,
              top,
              layers: both ? ['var(--layer1)', 'var(--layer3)'] : undefined,
              words: (values) =>
                both
                  ? [power(values[0]! + values[1]!), `Processor ${power(values[0]!)}`, `Graphics ${power(values[1]!)}`]
                  : [power(values[0]!)],
              scale: [power(top), power(top / 2)],
            }}
          />
        </>
      }
    >
      <Energy cost={price.cost} />
      <div className="details-two">
        <Using
          title="Using the processor now"
          note="The power of one program is not measured."
          programs={byUse(programsOf(live.processes), 'cpu').filter((one) => one.cpu > 0)}
          value={(program) => <b>{cores(program.cpu)}</b>}
          processes={live.processes.length}
        />
        <Month cost={price.cost}>
          <form className="form" onSubmit={(event) => event.preventDefault()}>
            <NumberField
              label="Price of 1 kWh"
              hint="Stays in this browser. Without it, no cost is shown."
              error={price.price.text && !price.cost ? 'Write a price such as 0.30.' : null}
              maxLength={12}
              value={price.price.text}
              onChange={(text) => price.keep({ ...price.price, text })}
              unit={price.price.currency}
              units={CURRENCIES}
              onUnit={(currency) => price.keep({ ...price.price, currency })}
            />
          </form>
        </Month>
      </div>
    </Detail>
  );
}

/** A number of kWh, also a very small one, such as the upper line of five minutes. */
const inKwh = (value: number) => `${value > 0 && value < 0.01 ? Number(value.toPrecision(1)) : energyParts(value).number} kWh`;

const figureOf = (name: string, value: number) => {
  const { number, unit } = energyParts(value);
  return { name, value: number, unit };
};

const costFigure = (kwh: number, cost: NonNullable<Cost>) => ({
  name: 'Cost of these parts',
  value: moneyParts(kwh * cost.price, cost.currency).number,
  unit: cost.currency,
});

function Energy({ cost }: { cost: Cost }) {
  const { connection, machine } = useScreen();
  const navigate = useNavigate();
  const [range, setRange] = useState<Range>('24h');
  const energy = useAsk(
    `energy bars ${range}`,
    async () => {
      const now = Date.now();
      const plan = energyBars(BARS[range], now);
      // Today also stands beside yesterday.
      const from = range === '24h' ? Math.min(plan.from, midnight(now, -1)) : plan.from;
      const series = await inSteps((query) => connection.history(query), POWER, { from, to: now }, plan.step);
      return { points: allPower(series), plan, now, range };
    },
    { every: RANGES[range].every },
  );

  return (
    <Section title="Energy" aside={<Ranges ranges={ALL_RANGES} value={range} onChange={setRange} />}>
      <Answer of={energy} height={264}>
        {({ points, plan, now, range: of }) => {
          const { from, step, lasting, start, end } = plan;
          const shown = points.filter(({ time }) => time >= from);
          if (shown.length === 0) return <Nothing>No power was recorded in this time.</Nothing>;
          const bars = kwhPer(shown, step, now, start);
          const today = midnight(now);
          const inDay = of === '24h';
          const total = kwh(inDay ? points.filter(({ time }) => time >= today) : shown, step, now);
          const yesterday = points.filter(({ time }) => time >= midnight(now, -1) && time < today);
          const beside = cost
            ? costFigure(total, cost)
            : inDay
              ? figureOf('Yesterday', kwh(yesterday, step, now))
              : of === '1h'
                ? { name: 'Average', value: power((total * 1000 * HOUR) / (now - from)) }
                : figureOf('Average a day', averagePerDay(total, from, now));
          const names: Record<Range, string> = { '1h': 'Last hour', '24h': 'Today', '7d': '7 days', '30d': '30 days', '1y': '12 months' };
          return (
            <>
              <Figures figures={[figureOf(names[of], total), beside]} />
              <GraphGroup
                range={{ from, to: end }}
                onPick={(time) =>
                  void navigate({
                    to: '/machines/$id/history/at/$time',
                    params: { id: machine.id, time: String(Math.round(Math.min(now, time + lasting / 2))) },
                  })
                }
              >
                <RecordedGraph
                  name={EACH[of]}
                  title={EACH[of]}
                  kind="bars"
                  lasting={lasting}
                  lines={[{ points: bars.map((bar) => ({ time: bar.time, average: bar.kwh, peak: bar.kwh })) }]}
                  format={inKwh}
                  top={niceTop(Math.max(0.001, ...bars.map((bar) => bar.kwh)), 10)}
                />
              </GraphGroup>
            </>
          );
        }}
      </Answer>
    </Section>
  );
}

/** This month of all machines that are reached now. */
function Month({ cost, children }: { cost: Cost; children: ReactNode }) {
  const { machines } = useApp();
  const { all, now } = useStates(machines, NOTHING);
  const reached = all.map(({ machine, state }) => `${machine.id} ${state.status}`).join();
  const month = useAsk(`power month ${reached} ${Math.floor(now / HOUR)}`, () => {
    const range = { from: monthOf(Date.now()), to: Date.now() };
    return Promise.all(
      all.map(async ({ machine, connection }) => {
        const one = { id: machine.id, name: machine.name };
        if (connection.getState().status !== 'online') return { ...one, kwh: null, why: 'Offline' };
        try {
          const series = await inSteps((query) => connection.history(query), POWER, range, ENERGY_STEP);
          return { ...one, kwh: kwhByPart(series, ENERGY_STEP, range.to).total, why: 'Not measured' };
        } catch {
          return { ...one, kwh: null, why: 'Not read' };
        }
      }),
    );
  });

  return (
    <Section title="This month" aside={cost ? <span className="quiet">{money(cost.price, cost.currency)} for 1 kWh</span> : null}>
      <Answer of={month} height={120}>
        {(data) => {
          const total = data.reduce((sum, one) => sum + (one.kwh ?? 0), 0);
          return (
            <>
              <Figures
                figures={[
                  figureOf(data.length > 1 ? 'All machines' : 'Energy', total),
                  cost ? costFigure(total, cost) : figureOf('Average a day', averagePerDay(total, monthOf(now), now)),
                ]}
              />
              {data.length > 1 ? (
                <ul className="items">
                  {[...data]
                    .sort((a, b) => (b.kwh ?? -1) - (a.kwh ?? -1))
                    .map((one) => (
                      <li key={one.id}>
                        <LinkItem
                          to="/machines/$id/power"
                          params={{ id: one.id }}
                          name={clean(one.name)}
                          second={
                            one.kwh === null ? one.why : cost ? money(one.kwh * cost.price, cost.currency) : share((one.kwh / (total || 1)) * 100)
                          }
                          value={one.kwh === null ? '–' : <b>{inKwh(one.kwh)}</b>}
                        />
                      </li>
                    ))}
                </ul>
              ) : null}
            </>
          );
        }}
      </Answer>
      <p className="quiet">Only processors and graphics cards. {cost ? 'The electricity bill is higher.' : 'The rest of a computer is not in it.'}</p>
      {children}
    </Section>
  );
}
