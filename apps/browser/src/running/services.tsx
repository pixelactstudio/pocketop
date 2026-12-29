// The services of a machine: what failed first, then what runs, then what is stopped.
import { clean, cleanText } from '@pocketop/client/check.ts';
import { coresParts, count, sizeParts, when } from '@pocketop/client/format.ts';
import { servicesWithUse, type ServiceUse } from '@pocketop/client/programs.ts';
import { shortService } from '@pocketop/client/running.ts';
import type { ServiceState } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { ProgramMark } from '../parts.tsx';
import { Chips, SearchField } from '../parts/controls.tsx';
import { ListDetail, useOpenDetail } from '../parts/detail.tsx';
import { Nothing, Waiting } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import { useTitle, useWatch } from '../use.ts';
import { RunningNav } from './nav.tsx';
import { useLinks, useSettled, Value } from './shared.tsx';
import './running.css';

export const STATE_WORDS: Record<ServiceState, string> = {
  running: 'Running',
  stopped: 'Stopped',
  failed: 'Failed',
  changing: 'Changing',
};
const RANK: Record<ServiceState, number> = { failed: 0, changing: 1, running: 2, stopped: 3 };

type Filter = 'all' | 'failed' | 'running' | 'stopped';
/** One that is just changing counts as running, so that it has a place. */
const groupOf = (state: ServiceState): Filter => (state === 'changing' ? 'running' : state);

/** A stopped service without processes uses nothing that could be told. */
const uses = ({ memory, use }: ServiceUse) => memory !== null || use.processes > 0;

const COLUMNS: Column<ServiceUse>[] = [
  { id: 'name', name: 'Name', by: ({ name }) => name, className: 'c-name' },
  { id: 'state', name: 'State', by: ({ state }) => RANK[state], className: 'running-c-state' },
  { id: 'since', name: 'Since', by: ({ since }) => since, className: 'running-c-since' },
  { id: 'cpu', name: 'CPU', by: (one) => (uses(one) ? one.use.cpu : null), className: 'c-cpu running-c-spare' },
  { id: 'memory', name: 'Memory', by: (one) => (uses(one) ? one.use.memory : null), className: 'c-memory' },
  { id: 'restarts', name: 'Restarts', by: ({ restarts }) => restarts, className: 'running-c-count' },
  { id: 'enabled', name: 'At start', by: ({ enabled }) => (enabled === null ? null : Number(enabled)), className: 'running-c-count' },
];

export default function Services() {
  const { machine, state, online, old, now } = useScreen();
  useWatch({ services: true, processes: true });
  useTitle(`Services · ${clean(machine.name)}`);
  const settled = useSettled(online);
  const [filter, setFilter] = useState<Filter>('all');
  const [search, setSearch] = useState('');
  const links = useLinks();
  const openDetail = useOpenDetail();

  const services = servicesWithUse(state.live.services, state.live.processes);
  const wanted = search.trim().toLowerCase();
  const found = services.filter(({ name, description }) => [name, description].some((text) => text.toLowerCase().includes(wanted)));
  const of = (which: Filter) => (which === 'all' ? found : found.filter((one) => groupOf(one.state) === which));
  const words = (name: string, which: Filter) => `${name} ${count(of(which).length)}`;

  return (
    <ListDetail back={{ to: '/machines/$id/running/services', params: { id: machine.id } }}>
      <div className={old ? 'page running-list is-old' : 'page running-list'}>
        <RunningNav at="services" />
        {!services.length ? (
          !online ? (
            <Nothing>Shows when the machine is back.</Nothing>
          ) : settled ? (
            <Nothing>This machine shows no services.</Nothing>
          ) : (
            <Waiting />
          )
        ) : (
          <>
            <div className="running-bar">
              <Chips
                label="Which services"
                options={{
                  all: words('All', 'all'),
                  failed: words('Failed', 'failed'),
                  running: words('Running', 'running'),
                  stopped: words('Stopped', 'stopped'),
                }}
                value={filter}
                onChange={setFilter}
              />
              <SearchField label="Filter services" value={search} onChange={setSearch} />
            </div>
            <div className="running-table">
              <Table
                label="Services"
                columns={COLUMNS}
                rows={of(filter)}
                keyOf={({ name }) => name}
                initial={{ by: 'state', isDown: false }}
                noun="services"
                isLive
              >
                {(one) => (
                  <tr key={one.name}>
                    <th scope="row">
                      <Link {...openDetail} {...links.service(one.name)} className="program" title={clean(one.name)}>
                        <ProgramMark name={shortService(one.name)} inside={one.name} kind="service" />
                        <span className="words">
                          <span className="title">{clean(shortService(one.name))}</span>
                          <span className="second">{cleanText(one.description, 200)}</span>
                        </span>
                      </Link>
                    </th>
                    <td className="running-c-state">
                      <span className={one.state === 'failed' ? 'running-bad' : one.state === 'stopped' ? 'quiet' : undefined}>
                        {STATE_WORDS[one.state]}
                      </span>
                    </td>
                    <td className="running-c-since">
                      {one.since === null ? <span className="dash">–</span> : <span className="quiet">{when(one.since, now)}</span>}
                    </td>
                    <td className="c-cpu running-c-spare">
                      <Value of={uses(one) ? coresParts(one.use.cpu) : null} />
                    </td>
                    <td className="c-memory">
                      <Value of={uses(one) ? sizeParts(one.use.memory) : null} />
                    </td>
                    <td className="running-c-count">{one.restarts === null ? <span className="dash">–</span> : count(one.restarts)}</td>
                    <td className="running-c-count">
                      {one.enabled === null ? <span className="dash">–</span> : one.enabled ? 'Yes' : 'No'}
                    </td>
                  </tr>
                )}
              </Table>
            </div>
            {of(filter).length ? null : (
              <Nothing>
                {wanted
                  ? `No service with “${clean(search.trim())}”`
                  : filter === 'failed'
                    ? 'No service failed.'
                    : filter === 'running'
                      ? 'No service runs.'
                      : 'No service is stopped.'}
              </Nothing>
            )}
          </>
        )}
      </div>
    </ListDetail>
  );
}
