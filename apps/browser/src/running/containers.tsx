// The containers of a machine, those that run first, and how to give access when none show.
import { DOCKER_ACCESS } from '@pocketop/client/admin.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { count, sizeParts } from '@pocketop/client/format.ts';
import { containersWithUse, type ContainerUse } from '@pocketop/client/programs.ts';
import { containerProblem } from '@pocketop/client/recording.ts';
import { Link } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { ProgramMark } from '../parts.tsx';
import { SearchField } from '../parts/controls.tsx';
import { ListDetail, useOpenDetail } from '../parts/detail.tsx';
import { Command, Nothing, NotYet, useCame } from '../parts/states.tsx';
import { type Column, Cores, Table, Value } from '../parts/table.tsx';
import { useStatus, useWatch } from '../use.ts';
import { containerSaid } from '../words.ts';
import { RunningNav } from './nav.tsx';
import { rateParts, useLinks } from './shared.tsx';
import './running.css';

const disk = ({ use }: ContainerUse) => use.readRate + use.writeRate;
const network = ({ use }: ContainerUse) =>
  use.downRate === null && use.upRate === null ? null : (use.downRate ?? 0) + (use.upRate ?? 0);

export default function Containers() {
  const { machine, connection, state, online, old } = useScreen();
  useWatch({ containers: true, processes: true });
  const came = useCame('containers');
  const status = useStatus(connection, online);
  const [search, setSearch] = useState('');
  const links = useLinks();
  const openDetail = useOpenDetail();

  const { containers } = state.live;
  const wanted = search.trim().toLowerCase();
  const found = containersWithUse(containers, state.live.processes).filter(({ name, image }) =>
    [name, image].some((text) => text.toLowerCase().includes(wanted)),
  );
  // Only Linux has a socket with a group.
  const mayHelp = !!status && !/^(windows|macos)/i.test(status.system);
  const access = (
    <div className="note">
      <p className="quiet">If there should be some, Pocketop may not open the socket of Docker or Podman. For Docker, run this on the machine:</p>
      <Command text={DOCKER_ACCESS} />
      <p className="quiet">This gives Pocketop full control of the machine.</p>
    </div>
  );
  const hasNetwork = found.some((one) => network(one) !== null);
  const running = containers.filter((one) => one.running).length;

  const columns: Column<ContainerUse>[] = [
    { id: 'name', name: 'Name', by: ({ name }) => name, className: 'c-name' },
    { id: 'status', name: 'Status', by: (one) => (one.running ? -Math.round(one.use.cpu) : 1), className: 'running-c-status' },
    { id: 'cpu', name: 'CPU', by: (one) => (one.running ? one.use.cpu : null), className: 'c-cpu' },
    { id: 'memory', name: 'Memory', by: (one) => (one.running ? one.use.memory : null), className: 'c-memory' },
    { id: 'disk', name: 'Disk', by: (one) => (one.running ? disk(one) : null), className: 'c-disk' },
    ...(hasNetwork
      ? [{ id: 'network', name: 'Network', by: (one: ContainerUse) => (one.running ? network(one) : null), className: 'c-network' }]
      : []),
  ];

  return (
    <ListDetail back={{ to: '/machines/$id/running/containers', params: { id: machine.id } }}>
      <div className={old ? 'page running-list is-old' : 'page running-list'}>
        <RunningNav at="containers" />
        {!containers.length ? (
          came ? (
            <>
              <Nothing>No container was found.</Nothing>
              {mayHelp ? access : null}
            </>
          ) : (
            <NotYet />
          )
        ) : (
          <>
            <div className="running-bar">
              <span className="quiet">
                {count(running)} running, {count(containers.length - running)} stopped
              </span>
              <SearchField label="Name or image" value={search} onChange={setSearch} />
            </div>
            <div className="running-table running-containers">
              <Table
                label="Containers"
                columns={columns}
                rows={found}
                keyOf={({ id }) => id}
                initial={{ by: 'status', isDown: false }}
                noun="containers"
                isLive
              >
                {(one) => {
                  const { said, isBad } = containerSaid(cleanText(one.status, 80));
                  return (
                    <tr key={one.id}>
                      <th scope="row">
                        <Link {...openDetail} {...links.container(one.name)} className="program" title={clean(one.name)}>
                          <ProgramMark name={one.name} inside={one.image} kind="container" />
                          <span className="words">
                            <span className="title">{clean(one.name)}</span>
                            {/* Its state where the status has no column. */}
                            <span className="second">
                              {one.running ? null : <span className="running-narrow">{said}, </span>}
                              {cleanText(one.image, 120)}
                            </span>
                          </span>
                        </Link>
                      </th>
                      <td className="running-c-status">
                        <span className={isBad ? 'running-bad' : one.running ? undefined : 'quiet'} title={cleanText(one.status, 120)}>
                          {said}
                        </span>
                      </td>
                      <td className="c-cpu">
                        <Cores of={one.running ? one.use.cpu : null} />
                      </td>
                      <td className="c-memory">
                        <Value of={one.running ? sizeParts(one.use.memory) : null} />
                      </td>
                      <td className="c-disk">
                        <Value of={one.running ? rateParts(disk(one)) : null} />
                      </td>
                      {hasNetwork ? (
                        <td className="c-network">
                          <Value of={one.running ? rateParts(network(one)) : null} />
                        </td>
                      ) : null}
                    </tr>
                  );
                }}
              </Table>
            </div>
            {found.length ? null : <Nothing>No container with “{clean(search.trim())}”</Nothing>}
            {/* The machine says that some are missing. */}
            {mayHelp && containerProblem(status.problems) ? access : null}
          </>
        )}
      </div>
    </ListDetail>
  );
}
