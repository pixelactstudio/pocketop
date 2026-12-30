// Every rule that is on against the values of now, the nearest to its limit first, and while none
// fires, the last day of those that come nearest.
import { healthNow, nearest, signOf, stateText } from '@pocketop/client/alerting.ts';
import { clean } from '@pocketop/client/check.ts';
import { period } from '@pocketop/client/format.ts';
import { fine, type Nearness } from '@pocketop/client/health.ts';
import { watchedWords } from '@pocketop/client/measures.ts';
import { needsOf } from '@pocketop/client/readings.ts';
import { nowText, valueText } from '@pocketop/client/sentence.ts';
import { asksFailing, same, testsOf } from '@pocketop/client/condition.ts';
import { boundsOf, laneName, lately, metricOf } from '@pocketop/client/watching.ts';
import type { Alert, AlertRule } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';
import type { ReactNode } from 'react';

import { useScreen } from '../context.ts';
import { Icon } from '../parts.tsx';
import { useOpenDetail } from '../parts/detail.tsx';
import { GraphGroup, RecordedGraph } from '../parts/graph.tsx';
import { Section } from '../parts/page.tsx';
import { Answer, Nothing } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import { useScale } from '../prefs.ts';
import { useAsk, useWatch } from '../use.ts';
import { alertSearch, Sign } from './view.tsx';

const DAY = 86_400_000;

const COLUMNS: Column<Nearness>[] = [
  { id: 'rule', name: 'Rule', by: (one) => clean(one.rule.settings.name), className: 'c-name' },
  // What fires is nearer than all that does not.
  { id: 'now', name: 'Now', by: (one) => (one.alert ? 1e6 : 0) + one.near, className: 'alerts-c-now' },
  { id: 'limit', name: 'Limit', className: 'alerts-c-limit' },
];

const keyOf = (one: Nearness) => one.rule.settings.name;

type Groups = readonly (readonly [Alert, ...Alert[]])[];

/** The first words of a row. What fires leads to its alert, everything else to its rule. */
function Name({ one, groups, children }: { one: Nearness; groups: Groups; children: ReactNode }) {
  const { machine } = useScreen();
  const open = useOpenDetail();
  const { name } = one.rule.settings;
  const own = groups.filter(([alert]) => alert.rule === name);
  const found = own.find(([alert]) => one.name && same(alert.subject, one.name)) ?? own[0];
  if (!found) {
    return (
      <Link to="/machines/$id/alerts/rules/$name" params={{ id: machine.id, name }} className="program">
        {children}
      </Link>
    );
  }
  const [{ since, ...alert }] = found;
  return (
    <Link {...open} to="/machines/$id/alerts/one" params={{ id: machine.id }} search={alertSearch({ ...alert, from: since, to: null })} className="program">
      {children}
    </Link>
  );
}

function Row({ one, groups }: { one: Nearness; groups: Groups }) {
  const { rule, test, value, alert } = one;
  const scale = useScale();
  const { name, when, lasting } = rule.settings;
  const { title, which } = watchedWords(one);
  const state = testsOf(when)?.state ?? null;
  return (
    <tr key={name}>
      <th scope="row">
        <Name one={one} groups={groups}>
          <span className="circle">
            <Icon name={signOf(when)} />
          </span>
          <span className="words">
            <span className="title">{clean(title)}</span>
            {which ? <span className="second">{clean(which)}</span> : null}
          </span>
        </Name>
      </th>
      <td>
        {alert ? <Sign severity={alert.severity} /> : null}
        <b>{test ? (value === null ? '–' : nowText(test.what, value, scale).replace(/ free$/, '')) : stateText(state, value)}</b>
      </td>
      <td>
        <span>{test && !asksFailing(test) ? `${test.compare.startsWith('<') ? 'below ' : ''}${valueText(test.what, test.limit, scale)}` : '–'}</span>
        {lasting ? <span className="alerts-lasting quiet">for {period(lasting)}</span> : null}
      </td>
    </tr>
  );
}

export function Health({ rules, groups }: { rules: AlertRule[]; groups: Groups }) {
  const { state } = useScreen();
  useWatch(needsOf(rules.filter(({ on }) => on).map(({ settings }) => testsOf(settings.when))));
  const all = healthNow(rules, state.live, state.alerts);
  return (
    <Section title="Health" aside={all.length ? <span className="quiet">{`${fine(all)} of ${all.length} fine`}</span> : null}>
      {all.length ? (
        <div className="alerts-health">
          <Table label="Rules that are on" columns={COLUMNS} rows={all} keyOf={keyOf} initial={{ by: 'now', isDown: true }} noun="rules" first={20} isLive>
            {(one) => <Row key={keyOf(one)} one={one} groups={groups} />}
          </Table>
        </div>
      ) : (
        <Nothing>No rule is on.</Nothing>
      )}
    </Section>
  );
}

/** The last day of the values that come nearest to their limits, one graph each. */
export function Nearest({ rules }: { rules: AlertRule[] }) {
  const { machine, connection, state } = useScreen();
  const scale = useScale();
  const near = nearest(rules, state.live);
  const metrics = [...new Set(near.map((one) => metricOf(one.test!.what)!))];
  const asked = useAsk(
    `nearest ${metrics.join()}`,
    async () => {
      const range = lately(DAY);
      return { range, series: metrics.length ? await connection.history({ range, points: 240, metrics }) : [] };
    },
    { every: 60_000 },
  );
  if (!near.length) return null;
  return (
    <Section title="Nearest to a limit" aside={<span className="quiet">Last 24 hours</span>}>
      <Answer of={asked} height={200}>
        {({ range, series }) => (
          <GraphGroup range={range}>
            {near.map((one) => {
              const { what, limit, compare } = one.test!;
              const points = series.find((found) => found.metric === metricOf(what) && (!one.name || found.label === one.name))?.points ?? [];
              const name = clean(laneName(what, one.name));
              const format = (value: number) => valueText(what, value, scale);
              return (
                <RecordedGraph
                  key={`${what} ${one.name}`}
                  name={name}
                  title={
                    <Link to="/machines/$id/alerts/rules/$name" params={{ id: machine.id, name: one.rule.settings.name }} className="alerts-title">
                      {name}
                    </Link>
                  }
                  lines={[{ points }]}
                  format={format}
                  {...boundsOf(what, points.map((point) => point.average), limit)}
                  limit={{ value: limit, below: compare.startsWith('<') }}
                  height={120}
                />
              );
            })}
          </GraphGroup>
        )}
      </Answer>
    </Section>
  );
}
