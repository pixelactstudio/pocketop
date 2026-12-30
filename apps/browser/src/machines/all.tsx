// All machines beside each other: one row each, sorted by any of what they do.
import { clean } from '@pocketop/client/check.ts';
import { clock, diskName, partOf, plural, share, speedParts, uptime } from '@pocketop/client/format.ts';
import type { Connection, State } from '@pocketop/client/connection.ts';
import type { Ignored } from '@pocketop/client/ignored.ts';
import { fullest, percent, sum } from '@pocketop/client/live.ts';
import { repeated } from '@pocketop/client/said.ts';
import { Link, useNavigate } from '@tanstack/react-router';
import { useContext } from 'react';

import { notIgnored, useIgnored } from '../alerts/ignored.ts';
import { useApp } from '../context.ts';
import { SystemLine } from '../parts.tsx';
import { Nothing } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import type { Machine } from '../session.ts';
import { ShellContext } from '../shell.tsx';
import { useStatus } from '../use.ts';
import { type Trouble, TROUBLE, troubleOf, worst } from '../words.ts';
import { Head } from './head.tsx';
import './machines.css';
import { useStates } from './use-states.ts';

const NEEDS = { cpu: true, memory: true, disks: true, networks: true };

/** What a machine shows in this table. Null where it has no value to compare. */
function rowOf({ machine, connection, state }: { machine: Machine; connection: Connection; state: State }, ignored: Ignored[]) {
  const trouble = troubleOf(state);
  const { live } = state;
  // What is left of a machine that is gone is not compared with what others do now.
  const now = trouble ? null : live;
  const disk = now && fullest(now);
  const physical = now?.networks.filter((one) => one.physical) ?? [];
  const rate = (of: 'downRate' | 'upRate') => (physical.length ? sum(physical, (one) => one[of]) : null);
  return {
    machine,
    connection,
    state,
    trouble,
    alerts: trouble ? [] : notIgnored(ignored, machine.id, repeated(state.alerts).map(([alert]) => alert)),
    cpu: now?.cpu?.usage ?? null,
    memory: now?.memory ? percent(now.memory.used, now.memory.total) : null,
    disk,
    down: rate('downRate'),
    up: rate('upRate'),
    uptime: now?.memory ? now.uptimeSecs : null,
  };
}
type Row = ReturnType<typeof rowOf>;

/** Sorted by state, what needs a look comes first. */
const TROUBLES: Partial<Record<Trouble, number>> = { asking: 8, certificate: 7, revoked: 4, version: 3, offline: 2, connecting: 1 };

function rank({ trouble, alerts }: Row): number {
  if (trouble) return TROUBLES[trouble] ?? 2;
  const severity = worst(alerts)?.severity;
  return severity === 'critical' ? 6 : severity === 'warning' ? 5 : 0;
}

const COLUMNS: Column<Row>[] = [
  { id: 'name', name: 'Machine', by: ({ machine }) => machine.name, className: 'machines-c-name' },
  { id: 'state', name: 'State', by: rank, className: 'machines-c-state' },
  { id: 'cpu', name: 'CPU', by: (row) => row.cpu, className: 'machines-c-cpu' },
  { id: 'memory', name: 'Memory', by: (row) => row.memory, className: 'machines-c-memory' },
  { id: 'disk', name: 'Fullest disk', by: (row) => row.disk?.percent ?? null, className: 'machines-c-disk' },
  { id: 'down', name: 'Down', by: (row) => row.down, className: 'machines-c-speed machines-wide' },
  { id: 'up', name: 'Up', by: (row) => row.up, className: 'machines-c-speed machines-wide' },
  { id: 'since', name: 'Up for', by: (row) => row.uptime, className: 'machines-c-uptime machines-widest' },
];

/** What stands in the column of the state, with where it leads. */
function StateWords({ row }: { row: Row }) {
  const { machine, state, trouble, alerts } = row;
  const id = machine.id;
  if (trouble === 'asking') {
    return (
      <Link to="/machines/$id" params={{ id }} className="machines-warning">
        <i className="machines-dot" />
        Answer SSH
      </Link>
    );
  }
  if (trouble) {
    const seen = state.live.time && trouble !== 'connecting' ? `, seen ${clock(state.live.time)}` : '';
    const words = TROUBLE[trouble].short + seen;
    // What only this page can put right leads to where it is put right.
    return id !== 'this' && ['certificate', 'revoked', 'version'].includes(trouble) ? (
      <Link to="/machines/$id/settings" params={{ id }} className={trouble === 'certificate' ? 'machines-critical' : 'machines-link'}>
        {words}
      </Link>
    ) : (
      <span className="quiet">{words}</span>
    );
  }
  const severity = worst(alerts)?.severity;
  const count = alerts.filter((alert) => alert.severity !== 'info').length;
  if (severity) {
    return (
      <Link to="/machines/$id/alerts" params={{ id }} className={`machines-${severity}`}>
        <i className="machines-dot" />
        {plural(count, 'alert')}
      </Link>
    );
  }
  return state.tooOldFor.length ? (
    <Link to="/machines/$id/settings" params={{ id }} className="machines-link">
      Live, older version
    </Link>
  ) : (
    <span className="quiet">Live</span>
  );
}

const Dash = () => <span className="dash">–</span>;

function Speed({ value }: { value: number | null }) {
  if (value === null) return <Dash />;
  const { number, unit } = speedParts(value);
  return (
    <>
      <b>{number}</b> <span className="quiet">{unit}</span>
    </>
  );
}

function MachineRow({ row }: { row: Row }) {
  const navigate = useNavigate();
  const { machine, connection, state, trouble, cpu, memory, disk } = row;
  const status = useStatus(connection, state.status === 'online');
  const to = { to: '/machines/$id', params: { id: machine.id } } as const;
  const name = clean(machine.name);
  return (
    <tr
      className={`machines-row ${trouble ? 'machines-gone' : ''}`}
      onClick={(event) => !(event.target as Element).closest('a') && void navigate(to)}
    >
      <th scope="row">
        <Link {...to} className="machines-name">
          {name}
        </Link>
        {status ? <SystemLine system={clean(status.system)} kernel={null} /> : null}
        <span className="machines-narrow">
          <StateWords row={row} />
        </span>
      </th>
      <td className="machines-c-state">
        <StateWords row={row} />
      </td>
      <td>{cpu === null ? <Dash /> : <b>{share(cpu)}</b>}</td>
      <td>
        {memory === null ? (
          <Dash />
        ) : (
          <>
            <b>{share(memory)}</b>
            <span className="machines-under">{partOf(state.live.memory!.used, state.live.memory!.total)}</span>
          </>
        )}
      </td>
      <td>
        {disk ? (
          <>
            <b>{share(disk.percent)}</b>
            <span className="machines-under">{diskName(clean(disk.mount))}</span>
          </>
        ) : (
          <Dash />
        )}
      </td>
      <td className="machines-wide">
        <Speed value={row.down} />
      </td>
      <td className="machines-wide">
        <Speed value={row.up} />
      </td>
      <td className="machines-widest">{row.uptime === null ? <Dash /> : uptime(row.uptime)}</td>
    </tr>
  );
}

export default function All() {
  const { machines } = useApp();
  const { search } = useContext(ShellContext);
  const ignored = useIgnored();
  const rows = useStates(machines, NEEDS).all.map((one) => rowOf(one, ignored));
  const gone = rows.filter((row) => row.trouble && row.trouble !== 'connecting').length;
  const shown = ({ machine }: Row) => machine.name.toLowerCase().includes(search);

  return (
    <div className="machines-wrap">
      <Head title="All machines" second={`${plural(machines.length, 'machine')}${gone ? `, ${gone} not live` : ''}`} />
      <div className="sheet machines-table machines-all">
        <Table
          label="All machines"
          noun="machines"
          rows={rows}
          keyOf={(row) => row.machine.id}
          initial={{ by: 'name', isDown: false }}
          columns={COLUMNS}
          shows={shown}
          first={100}
          isLive
        >
          {(row) => <MachineRow key={row.machine.id} row={row} />}
        </Table>
        {rows.some(shown) ? null : <Nothing>{rows.length ? 'No machine with that name' : 'No machine here yet'}</Nothing>}
      </div>
    </div>
  );
}
