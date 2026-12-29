// The programs: a table that sorts and filters, and stays still under the pointer.
import { clean } from '@pocketop/client/check.ts';
import { coresParts, count, sizeParts, speedParts, type Amount } from '@pocketop/client/format.ts';
import type { Program } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';
import { Fragment, memo, useEffect, useRef, useState } from 'react';

import { useScreen } from './context.ts';
import { Icon, ProgramMark } from './parts.tsx';

const COLUMNS = { name: 'Name', cpu: 'CPU', memory: 'Memory', disk: 'Disk', network: 'Network' };
type Column = keyof typeof COLUMNS;

// A computer runs hundreds of programs. Drawing all of them each second costs about a tenth of a
// core and makes the page very long, so the table starts with the first ones of the chosen order.
const FIRST = 50;

/** A row shows nothing for less than this, such as a byte now and then. */
const LEAST_RATE = 1024;

const keyOf = ({ name, user, service, container }: Program) => JSON.stringify([name, user, service, container]);
const ofWhom = ({ container, service, user }: Program) => clean(container ?? service ?? user);
const network = ({ downRate, upRate }: Program) => (downRate === null && upRate === null ? null : (downRate ?? 0) + (upRate ?? 0));

const VALUE: Record<Exclude<Column, 'name'>, (program: Program) => number> = {
  cpu: (program) => program.cpu,
  memory: (program) => program.memory,
  disk: (program) => program.readRate + program.writeRate,
  network: (program) => network(program) ?? -1,
};

const Value = ({ of }: { of: Amount | null }) =>
  of ? (
    <>
      <b>{of.number}</b> <span className="quiet">{of.unit}</span>
    </>
  ) : (
    <span className="dash">–</span>
  );

/** A service name breaks after its points and `@`, not in the middle of a word. */
const breakable = (text: string) =>
  text.split(/(?<=[.@])/).map((part, i) => (
    <Fragment key={i}>
      {part}
      <wbr />
    </Fragment>
  ));

type RowProps = {
  id: string;
  name: string;
  second: string;
  inside: string | null;
  cpu: number;
  memory: number;
  disk: number;
  down: number | null;
  hasNetwork: boolean;
};

// Its own component, so that a row that did not change is not drawn again each second.
const Row = memo(function Row({ id, name, second, inside, cpu, memory, disk, down, hasNetwork }: RowProps) {
  return (
    <tr>
      <th scope="row">
        <Link to="/machines/$id/running/app/$name" params={{ id, name }} className="program">
          <ProgramMark name={name} inside={inside} />
          <span className="words">
            <span className="title">{clean(name)}</span>
            <span className="second">{breakable(second)}</span>
          </span>
        </Link>
      </th>
      <td className="c-cpu">
        <Value of={coresParts(cpu)} />
      </td>
      <td className="c-memory">
        <Value of={sizeParts(memory)} />
      </td>
      <td className="c-disk">
        <Value of={disk < LEAST_RATE ? null : speedParts(disk)} />
      </td>
      {hasNetwork ? (
        <td className="c-network">
          <Value of={down === null || down < LEAST_RATE ? null : speedParts(down)} />
        </td>
      ) : null}
    </tr>
  );
});

export function Programs({ programs, processes, title }: { programs: Program[]; processes: number; title: string }) {
  const [sort, setSort] = useState<{ by: Column; isDown: boolean }>({ by: 'cpu', isDown: true });
  const [filter, setFilter] = useState('');
  const [held, setHeld] = useState<string[] | null>(null);
  const [showsAll, setShowsAll] = useState(false);
  const isOver = useRef(false);
  const sortedAt = useRef(0);
  const { id } = useScreen().machine;

  const { by, isDown } = sort;
  const sorted = [...programs].sort(
    (a, b) =>
      (by === 'name' ? a.name.localeCompare(b.name) : VALUE[by](a) - VALUE[by](b)) * (isDown ? -1 : 1) ||
      a.name.localeCompare(b.name),
  );
  // Sorted again at most every 5 seconds, and not while the pointer is over the table.
  useEffect(() => {
    if (!programs.length || (held && (isOver.current || Date.now() - sortedAt.current < 5000))) return;
    sortedAt.current = Date.now();
    setHeld(sorted.map(keyOf));
  }, [programs, held === null]);

  const place = new Map(held?.map((key, i) => [key, i]));
  const ordered = [...sorted].sort(
    (a, b) => (place.get(keyOf(a)) ?? Number.MAX_SAFE_INTEGER) - (place.get(keyOf(b)) ?? Number.MAX_SAFE_INTEGER),
  );
  const wanted = filter.trim().toLowerCase();
  const found = ordered.filter((one) => `${one.name} ${ofWhom(one)}`.toLowerCase().includes(wanted));
  const shown = showsAll ? found : found.slice(0, FIRST);
  const hasNetwork = programs.some((one) => network(one) !== null);
  const columns = (Object.keys(COLUMNS) as Column[]).filter((one) => one !== 'network' || hasNetwork);

  return (
    <section className="programs">
      <div className="section-head">
        <h2>{title}</h2>
        <span className="quiet">{count(processes)} processes</span>
        <label className="field small">
          <Icon name="search" size={16} />
          <input
            type="search"
            placeholder="Filter programs"
            aria-label="Filter programs"
            autoComplete="off"
            spellCheck={false}
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
          />
        </label>
      </div>
      <table
        onPointerEnter={(event) => (isOver.current = event.pointerType === 'mouse')}
        onPointerLeave={() => (isOver.current = false)}
      >
        <thead>
          <tr>
            {columns.map((column) => (
              <th
                key={column}
                scope="col"
                className={`c-${column}`}
                aria-sort={column === by ? (isDown ? 'descending' : 'ascending') : 'none'}
              >
                <button
                  onClick={() => {
                    setSort({ by: column, isDown: column === by ? !isDown : column !== 'name' });
                    setHeld(null);
                  }}
                >
                  <span>{COLUMNS[column]}</span>
                  {column === by ? (
                    <span className="way">
                      <Icon name={isDown ? 'unfold' : 'fold'} size={14} />
                    </span>
                  ) : null}
                </button>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {shown.map((program) => (
            <Row
              key={keyOf(program)}
              id={id}
              name={program.name}
              second={ofWhom(program)}
              inside={program.container ?? program.service}
              cpu={program.cpu}
              memory={program.memory}
              disk={VALUE.disk(program)}
              down={network(program)}
              hasNetwork={hasNetwork}
            />
          ))}
        </tbody>
      </table>
      {found.length === 0 && wanted ? <p className="nothing quiet">No program with “{filter.trim()}”</p> : null}
      {found.length > FIRST ? (
        <button className="button more" aria-expanded={showsAll} onClick={() => setShowsAll(!showsAll)}>
          {showsAll ? 'Show fewer' : `Show all ${count(found.length)} programs`}
        </button>
      ) : null}
    </section>
  );
}
