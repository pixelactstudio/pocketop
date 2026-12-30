// What fires on every machine, most serious first. Each leads to its machine.
import { clean, cleanText } from '@pocketop/client/check.ts';
import { clock, plural, when } from '@pocketop/client/format.ts';
import type { Connection, State } from '@pocketop/client/connection.ts';
import { isIgnored } from '@pocketop/client/ignored.ts';
import { repeated, saidOf, timesText } from '@pocketop/client/said.ts';
import { presentText } from '@pocketop/client/watching.ts';
import type { Alert } from '@pocketop/protocol';
import { Link, useNavigate } from '@tanstack/react-router';
import { useContext } from 'react';

import { useIgnored } from '../alerts/ignored.ts';
import { useApp } from '../context.ts';
import { Icon } from '../parts.tsx';
import { Section } from '../parts/page.tsx';
import { Item, LinkItem } from '../parts/rows.tsx';
import { Nothing, Waiting } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import { useScale } from '../prefs.ts';
import type { Machine } from '../session.ts';
import { ShellContext } from '../shell.tsx';
import { useAnswer } from '../use.ts';
import { TROUBLE, troubleOf } from '../words.ts';
import { Head } from './head.tsx';
import './machines.css';
import { useStates } from './use-states.ts';

type Firing = {
  machine: Machine;
  connection: Connection;
  state: State;
  alert: Alert;
  times: number;
  /** Told to be quiet in this browser: it still stands here, after the others. */
  isQuiet: boolean;
};

const RANK = { critical: 3, warning: 2, info: 1 };
const NAMES = { critical: 'Critical', warning: 'Warning', info: 'Info' };

const COLUMNS: Column<Firing>[] = [
  // What is not ignored first, the worst of that, and of those the newest. A time in milliseconds stays below the step.
  { id: 'alert', name: 'Alert', by: ({ alert, isQuiet }) => (isQuiet ? 0 : 1e14) + RANK[alert.severity] * 1e13 + alert.since },
  { id: 'machine', name: 'Machine', by: ({ machine }) => machine.name, className: 'machines-wide machines-c-machine' },
  { id: 'since', name: 'Since', by: ({ alert }) => alert.since, className: 'machines-c-since' },
];

function FiringRow({ machine, connection, state, alert, times, isQuiet, now }: Firing & { now: number }) {
  const scale = useScale();
  const navigate = useNavigate();
  const online = state.status === 'online';
  // A rule of one value says what it is now, as on the page of the machine.
  const rules = useAnswer(`rules ${state.edits}`, online, () => connection.rules(), 0, connection).data;
  const rule = rules?.find((one) => one.settings.name === alert.rule);
  const said = saidOf(cleanText(presentText(alert, rule, state.live, scale), 200)).line;
  const name = clean(machine.name);
  const to = { to: '/machines/$id/alerts', params: { id: machine.id } } as const;
  return (
    <tr className="machines-row" onClick={(event) => !(event.target as Element).closest('a') && void navigate(to)}>
      <th scope="row">
        <Link {...to} className="program">
          <span className={`circle ${isQuiet ? '' : `machines-${alert.severity}`}`}>
            <Icon name={alert.severity} />
          </span>
          <span className="words">
            <span className="title">
              <span className="sr">{NAMES[alert.severity]}: </span>
              {said}
            </span>
            <span className="second machines-narrow">{name}</span>
            {times > 1 ? <span className="second">{timesText(alert.message, times)}</span> : null}
          </span>
        </Link>
      </th>
      <td className="machines-wide machines-c-machine">
        <Link to="/machines/$id" params={{ id: machine.id }}>
          {name}
        </Link>
      </td>
      <td>{isQuiet ? <span className="quiet">Ignored</span> : when(alert.since, now)}</td>
    </tr>
  );
}

export default function Firing() {
  const { machines } = useApp();
  const { search } = useContext(ShellContext);
  const { now, all } = useStates(machines, {});
  const ignored = useIgnored();
  const troubles = all.map((one) => ({ ...one, trouble: troubleOf(one.state) }));
  const firing: Firing[] = troubles
    .filter(({ trouble }) => !trouble)
    .flatMap(({ machine, connection, state }) =>
      repeated(state.alerts).map((same) => ({
        machine,
        connection,
        state,
        alert: same[0],
        times: same.length,
        isQuiet: isIgnored(ignored, { ...same[0], machine: machine.id }, now),
      })),
    );
  // Without its agent nothing can fire, so what would is not known either.
  const silent = troubles.filter(({ trouble, state }) => (trouble ? trouble !== 'connecting' : !state.agent));
  const asking = troubles.filter(({ trouble }) => trouble === 'connecting').length;
  const asked = machines.length - silent.length - asking;
  // The same number as on the bell: what is ignored is not counted there.
  const loud = firing.filter(({ isQuiet }) => !isQuiet);
  const on = new Set(loud.map(({ machine }) => machine.id)).size;
  const said = [
    loud.length ? `${plural(loud.length, 'alert')} on ${plural(on, 'machine')}` : '',
    firing.length > loud.length ? `${firing.length - loud.length} ignored` : '',
  ].filter(Boolean);
  const shown = ({ machine }: { machine: Machine }) => machine.name.toLowerCase().includes(search);

  return (
    <div className="machines-wrap">
      <Head
        title="Alerts"
        second={said.join(', ') || 'On all machines'}
      />
      <div className="sheet machines-one">
        {firing.length ? (
          <div className="machines-table machines-firing">
            <Table
              label="Alerts of all machines"
              noun="alerts"
              rows={firing}
              keyOf={({ machine, alert }) => JSON.stringify([machine.id, alert.rule, alert.subject])}
              initial={{ by: 'alert', isDown: true }}
              columns={COLUMNS}
              shows={shown}
            >
              {(row) => <FiringRow key={JSON.stringify([row.machine.id, row.alert.rule, row.alert.subject])} {...row} now={now} />}
            </Table>
          </div>
        ) : asked ? (
          <Nothing>Nothing fires on {asked === machines.length && asked === 1 && machines[0]!.id === 'this' ? 'this computer' : plural(asked, 'machine')}.</Nothing>
        ) : null}
        {asking ? (
          <div className="machines-asking">
            <Waiting rows={1} />
          </div>
        ) : null}
        {silent.length ? (
          <Section title="Not known" className="machines-silent">
            <p className="quiet">What fires on these cannot be asked now.</p>
            <ul className="items">
              {silent.filter(shown).map(({ machine, state, trouble }) => {
                const words = trouble
                  ? TROUBLE[trouble].short + (state.live.time ? `, seen ${clock(state.live.time)}` : '')
                  : 'The agent does not run';
                return (
                  <li key={machine.id}>
                    {machine.id === 'this' ? (
                      <Item icon="offline" name={clean(machine.name)} second={words} />
                    ) : (
                      <LinkItem
                        to="/machines/$id/settings"
                        params={{ id: machine.id }}
                        icon="offline"
                        name={clean(machine.name)}
                        second={words}
                      />
                    )}
                  </li>
                );
              })}
            </ul>
          </Section>
        ) : null}
      </div>
    </div>
  );
}
