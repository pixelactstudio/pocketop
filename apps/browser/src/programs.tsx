// The programs of the overview: what each of them takes now.
import { clean } from '@pocketop/client/check.ts';
import { coresParts, count, sizeParts, speedParts, type Amount } from '@pocketop/client/format.ts';
import { whereOf } from '@pocketop/client/running.ts';
import type { Program } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';
import { Fragment, memo, useState } from 'react';

import { useScreen } from './context.ts';
import { ProgramMark } from './parts.tsx';
import { SearchField } from './parts/controls.tsx';
import { type Column, Table } from './parts/table.tsx';

/** A row shows nothing for less than this, such as a byte now and then. */
const LEAST_RATE = 1024;

const keyOf = ({ name, user, service, container }: Program) => JSON.stringify([name, user, service, container]);
const ofWhom = (program: Program) => clean(whereOf(program) ?? program.user);
const network = ({ downRate, upRate }: Program) => (downRate === null && upRate === null ? null : (downRate ?? 0) + (upRate ?? 0));

const disk = (program: Program) => program.readRate + program.writeRate;

const COLUMNS: Column<Program>[] = [
  { id: 'name', name: 'Name', by: (program) => program.name, className: 'c-name' },
  { id: 'cpu', name: 'CPU', by: (program) => program.cpu, className: 'c-cpu' },
  { id: 'memory', name: 'Memory', by: (program) => program.memory, className: 'c-memory' },
  { id: 'disk', name: 'Disk', by: disk, className: 'c-disk' },
  { id: 'network', name: 'Network', by: (program) => network(program) ?? -1, className: 'c-network' },
];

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
  const [filter, setFilter] = useState('');
  const { id } = useScreen().machine;
  const wanted = filter.trim().toLowerCase();
  const shows = (one: Program) => `${one.name} ${ofWhom(one)}`.toLowerCase().includes(wanted);
  const hasNetwork = programs.some((one) => network(one) !== null);

  return (
    <section className="programs">
      <div className="section-head">
        <h2>{title}</h2>
        <span className="quiet">{count(processes)} processes</span>
        <SearchField label="Filter programs" value={filter} onChange={setFilter} />
      </div>
      {/* A computer runs hundreds of programs. Drawing all of them each second costs about a tenth of
          a core, so the table starts with the first ones of the chosen order. */}
      <Table
        label={title}
        columns={COLUMNS.filter((column) => column.id !== 'network' || hasNetwork)}
        rows={programs}
        keyOf={keyOf}
        initial={{ by: 'cpu', isDown: true }}
        shows={shows}
        noun="programs"
        isLive
      >
        {(program) => (
          <Row
            key={keyOf(program)}
            id={id}
            name={program.name}
            second={ofWhom(program)}
            inside={program.container ?? program.service}
            cpu={program.cpu}
            memory={program.memory}
            disk={disk(program)}
            down={network(program)}
            hasNetwork={hasNetwork}
          />
        )}
      </Table>
      {wanted && !programs.some(shows) ? <p className="nothing quiet">No program with “{filter.trim()}”</p> : null}
    </section>
  );
}
