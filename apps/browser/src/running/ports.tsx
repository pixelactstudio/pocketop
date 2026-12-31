// Open ports: what listens, who can reach it, and what opened since yesterday.
import { byProgram, groupPorts, isFresh, type OpenPort, type Place, placeOf, PLACES } from '@pocketop/client/addresses.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { count, midnight, when } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { shortService } from '@pocketop/client/running.ts';
import { Link } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { ProgramMark } from '../parts.tsx';
import { Chips, SearchField } from '../parts/controls.tsx';
import { Figures } from '../parts/stage.tsx';
import { Nothing, NotYet, useCame } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import { useAsk, useWatch } from '../use.ts';
import { RunningNav } from './nav.tsx';
import { useLinks } from './shared.tsx';
import './running.css';

const MONTH = 30 * 86_400_000;
/** The order of the places, as `groupPorts` has them: the widest first. */
const RANK: Record<Place, number> = { all: 0, public: 1, private: 2, tailscale: 3, machine: 4 };

/** The ports of one program that the same devices can reach. */
type Row = {
  key: string;
  place: Place;
  first: OpenPort;
  numbers: string;
  protocols: string;
  addresses: string;
  opened: number | null;
  isNew: boolean;
};

/** Of more numbers than this, the first ones show, and a click shows the others. */
const FEW = 4;

function Numbers({ of }: { of: string }) {
  const [showsAll, setShowsAll] = useState(false);
  const all = of.split(', ');
  if (showsAll || all.length <= FEW) return <b>{of}</b>;
  return (
    <>
      <b>{all.slice(0, FEW - 1).join(', ')}</b>{' '}
      <button className="running-link quiet" title={of} onClick={() => setShowsAll(true)}>
        and {all.length - FEW + 1} more
      </button>
    </>
  );
}

export default function Ports() {
  const { machine, connection, state, old, now } = useScreen();
  // The processes say which service or container a port belongs to.
  useWatch({ ports: true, processes: true });
  const came = useCame('ports');
  const [chosen, setChosen] = useState<Place | 'every'>('every');
  const [search, setSearch] = useState('');
  const links = useLinks();
  // Says when a port was opened.
  const events = useAsk('port events', () => connection.events({ from: Date.now() - MONTH, to: Date.now() + 60_000 }, 500, ['port']), {
    every: 300_000,
  });

  const { ports, processes, time, uptimeSecs } = state.live;
  // In whole minutes, as both values move with each second.
  const booted = Math.round((time / 1000 - uptimeSecs) / 60) * 60_000;
  const isNew = (port: OpenPort) => isFresh(port, midnight(now, -1), booted);
  const byPid = new Map(processes.map((one) => [one.pid, one]));
  const runsIn = ({ pid }: OpenPort) => (pid === null ? undefined : byPid.get(pid));
  const ownerOf = (port: OpenPort) => runsIn(port)?.container ?? runsIn(port)?.service ?? null;

  const groups = groupPorts(ports, events.data ?? []);
  const rows: Row[] = groups.flatMap(({ place, ports: own }) =>
    byProgram(own, ownerOf).map(({ ports: program, protocols, numbers }) => {
      const first = program[0]!;
      const owner = ownerOf(first);
      const listening = ports.filter(
        (port) =>
          placeOf(port.address) === place &&
          program.some((one) => one.port === port.port && one.protocol === port.protocol && one.process === port.process),
      );
      const opened = program.reduce<number | null>((latest, { opened }) => (opened !== null && opened > (latest ?? 0) ? opened : latest), null);
      return {
        // The number first, so that rows of one place stand by it.
        key: `${String(first.port).padStart(5, '0')} ${place} ${first.protocol} ${first.process} ${owner}`,
        place,
        first,
        numbers,
        protocols,
        addresses: [...new Set(listening.map(({ address }) => clean(address)))].join(', '),
        opened,
        isNew: program.some(isNew),
      };
    }),
  );

  const all = groups.flatMap((group) => group.ports);
  const reached = sum(groups, ({ place, ports }) => (place === 'machine' ? 0 : ports.length));
  const placeWords = (place: Place) => (place === 'machine' ? `Only ${clean(machine.name)}` : PLACES[place]);
  // A group can go while it is chosen.
  const shown = groups.some(({ place }) => place === chosen) ? chosen : 'every';
  const wanted = search.trim().toLowerCase();
  const found = rows.filter(
    ({ place, first, numbers, addresses }) =>
      (shown === 'every' || place === shown) &&
      [first.process ?? 'Unknown program', ownerOf(first) ?? '', numbers, addresses].some((text) => text.toLowerCase().includes(wanted)),
  );

  const columns: Column<Row>[] = [
    { id: 'program', name: 'Program', by: ({ first }) => first.process, className: 'c-name' },
    { id: 'port', name: 'Port', by: ({ first }) => first.port, className: 'running-c-ports' },
    { id: 'protocol', name: 'Protocol', by: ({ protocols }) => protocols, className: 'running-c-count' },
    { id: 'place', name: 'Reachable from', by: ({ place }) => RANK[place], className: 'running-c-place' },
    { id: 'address', name: 'Address', by: ({ addresses }) => addresses, className: 'running-c-address' },
    { id: 'opened', name: 'Opened', by: ({ opened }) => opened, className: 'running-c-since' },
  ];

  const program = ({ first, place, opened, isNew }: Row) => {
    const process = runsIn(first);
    const owner = ownerOf(first);
    const name = first.process === null ? 'Unknown program' : clean(first.process);
    const to = process?.container
      ? links.container(process.container)
      : process?.service
        ? links.service(process.service)
        : process
          ? links.process(process)
          : first.process === null
            ? null
            : links.app(first.process);
    const words = [
      isNew ? `New, opened ${when(opened!, now)}` : null,
      owner === null ? null : process?.container ? `Container ${clean(owner)}` : `Service ${clean(shortService(owner))}`,
    ].filter(Boolean);
    const inside = (
      <>
        <ProgramMark name={first.process ?? '?'} inside={owner} />
        <span className="words">
          <span className="title">{name}</span>
          <span className="second">
            {/* Also where the place has no column. */}
            <span className="running-narrow">{[placeWords(place), ...words].join(', ')}</span>
            <span className="running-wide">{words.join(', ')}</span>
          </span>
        </span>
      </>
    );
    return to ? (
      // Closing the details leads back here.
      <Link {...to} state={{ fromList: true }} className="program" title={name}>
        {inside}
      </Link>
    ) : (
      <span className="program">{inside}</span>
    );
  };

  return (
    <div className={old ? 'sheet page running-list is-old' : 'sheet page running-list'}>
      <RunningNav at="ports" />
      {!ports.length ? (
        came ? (
          <Nothing>No open port was found.</Nothing>
        ) : (
          <NotYet />
        )
      ) : (
        <>
          <Figures
            figures={[
              { name: 'Open', value: count(all.length) },
              { name: 'Reachable from other devices', value: count(reached) },
              ...(events.data ? [{ name: 'New since yesterday', value: count(all.filter(isNew).length) }] : []),
            ]}
          />
          <div className="running-bar">
            {groups.length > 1 ? (
              <Chips<string>
                label="Who can reach them"
                options={{
                  every: `All ${count(all.length)}`,
                  ...Object.fromEntries(groups.map(({ place, ports }) => [place, `${placeWords(place)} ${count(ports.length)}`])),
                }}
                value={shown}
                onChange={(value) => setChosen(value as Place | 'every')}
              />
            ) : null}
            <SearchField label="Program or port" value={search} onChange={setSearch} />
          </div>
          <div className="running-table running-ports">
            <Table label="Open ports" columns={columns} rows={found} keyOf={({ key }) => key} initial={{ by: 'place', isDown: false }} noun="rows">
              {(row) => (
                <tr key={row.key}>
                  <th scope="row">{program(row)}</th>
                  <td className="running-c-ports">
                    <Numbers of={row.numbers} />
                  </td>
                  <td className="running-c-count">{row.protocols.toUpperCase()}</td>
                  <td className="running-c-place">{placeWords(row.place)}</td>
                  <td className="running-c-address" title={row.addresses}>
                    <span className="quiet">{cleanText(row.addresses, 200)}</span>
                  </td>
                  <td className="running-c-since">
                    {row.opened === null ? <span className="dash">–</span> : <span className="quiet">{when(row.opened, now)}</span>}
                  </td>
                </tr>
              )}
            </Table>
          </div>
          {found.length ? null : <Nothing>No port with “{clean(search.trim())}”</Nothing>}
          {events.failed ? <p className="quiet">When ports were opened could not be read. {events.failed}</p> : null}
        </>
      )}
    </div>
  );
}
