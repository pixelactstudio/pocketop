// What runs now: programs, families or single processes, in one table that sorts and filters.
import { clean } from '@pocketop/client/check.ts';
import { count, plural, sizeParts } from '@pocketop/client/format.ts';
import { appName } from '@pocketop/client/measures.ts';
import { branchesOf, finds, sumOf } from '@pocketop/client/programs.ts';
import { rowsOfFamilies, rowsOfProcesses, sorted, type Row, type Sort, whereOf } from '@pocketop/client/running.ts';
import { type TreeEntry, treeRows } from '@pocketop/client/used.ts';
import type { Process } from '@pocketop/protocol';
import { Link, useParams } from '@tanstack/react-router';
import { type CSSProperties, useRef, useState } from 'react';

import { useScreen } from '../context.ts';
import { Icon, ProgramMark } from '../parts.tsx';
import { SearchField, Segmented } from '../parts/controls.tsx';
import { ListDetail, useOpenDetail } from '../parts/detail.tsx';
import { Nothing, Waiting } from '../parts/states.tsx';
import { type Column, Cores, foldsIdle, IdleLine, isIdle, type Sorting, useStill, Value } from '../parts/table.tsx';
import { useWatch } from '../use.ts';
import { keyOfProcess } from './end.ts';
import { isUnder, LiveTable, useSteadyRows } from './live-table.tsx';
import { RunningNav } from './nav.tsx';
import { rateParts, TreeLines, useLinks } from './shared.tsx';
import './running.css';

const MODES = { programs: 'Programs', families: 'Families', processes: 'Each process' };
type Mode = keyof typeof MODES;
const NOUNS: Record<Mode, string> = { programs: 'programs', families: 'families', processes: 'processes' };

/** What was chosen last, for the way back from another list. */
const chosen: { mode: Mode; sort: Sorting } = { mode: 'programs', sort: { by: 'cpu', isDown: true } };

const SORT_OF: Record<string, Sort> = { cpu: 'CPU', memory: 'Memory', disk: 'Disk', network: 'Network' };

const down = (process: Pick<Process, 'downRate' | 'upRate'>) =>
  process.downRate === null && process.upRate === null ? null : (process.downRate ?? 0) + (process.upRate ?? 0);


const COLUMNS: (Column<Row> & { only?: Mode })[] = [
  { id: 'name', name: 'Name', by: (row) => row.name, className: 'c-name' },
  { id: 'pid', name: 'PID', by: (row) => row.processes[0]!.pid, className: 'running-c-pid', only: 'processes' },
  { id: 'user', name: 'User', by: (row) => row.processes[0]!.user, className: 'running-c-user', only: 'processes' },
  { id: 'cpu', name: 'CPU', by: (row) => row.use.cpu, className: 'c-cpu' },
  { id: 'memory', name: 'Memory', by: (row) => row.use.memory, className: 'c-memory' },
  { id: 'disk', name: 'Disk', by: (row) => row.use.readRate + row.use.writeRate, className: 'c-disk' },
  { id: 'network', name: 'Network', by: (row) => down(row.use) ?? -1, className: 'c-network' },
];

/** The rows of a mode, in the order of a column. */
function rowsIn(mode: Mode, processes: Process[], { by, isDown }: Sorting): Row[] {
  const sort = SORT_OF[by] ?? 'Name';
  const rows =
    mode === 'programs'
      ? rowsOfProcesses(processes, sort)
      : mode === 'families'
        ? rowsOfFamilies(processes, sort)
        : sorted<Row>(
            processes.map((one) => ({ key: keyOfProcess(one), name: one.name, processes: [one], use: sumOf([one]) })),
            sort,
          );
  if (by === 'pid') rows.sort((a, b) => a.processes[0]!.pid - b.processes[0]!.pid);
  if (by === 'user') rows.sort((a, b) => a.processes[0]!.user.localeCompare(b.processes[0]!.user));
  // `sorted` has the largest first and names from A.
  return isDown === (by in SORT_OF) ? rows : rows.reverse();
}

/** A row of the table, or one of the processes of an open one. */
type Line = { key: string; row: Row; member?: TreeEntry };

function linesOf(rows: Row[], mode: Mode, open: ReadonlySet<string>): Line[] {
  return rows.flatMap((row) => {
    const head: Line = { key: row.key, row };
    if (mode === 'processes' || !open.has(row.key) || row.processes.length < 2) return [head];
    // Those of a program all stand on one level. By when they started, so that they stand still.
    const branches =
      mode === 'families' ? branchesOf(row.processes) : row.processes.map((process) => ({ process, children: [] }));
    return [
      head,
      ...treeRows(branches, 'started').map((member) => ({ key: `${row.key} ${member.process.pid}`, row, member })),
    ];
  });
}

export default function Running() {
  const { machine, state, online, old } = useScreen();
  useWatch({ processes: true });
  const [mode, setMode] = useState(chosen.mode);
  const [sort, setSort] = useState(chosen.sort);
  const [search, setSearch] = useState('');
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [showsIdle, setShowsIdle] = useState(false);
  Object.assign(chosen, { mode, sort });

  const { processes } = state.live;
  const wanted = search.trim();
  const found = wanted ? processes.filter((process) => finds(process, wanted)) : processes;
  const table = useRef<HTMLTableElement>(null);
  const order = `${mode} ${sort.by} ${sort.isDown} ${wanted}`;
  const isHeld = isUnder(table.current);
  const rows = useSteadyRows(rowsIn(mode, found, sort), order, isHeld);
  // What is open stays in the list, whatever it does.
  const { name: shown } = useParams({ strict: false });
  const isShown = (row: Row) => shown !== undefined && appName(row.name) === shown;
  const idle = useStill(
    new Set(rows.filter((row) => isIdle(row.use.cpu) && !open.has(row.key) && !isShown(row)).map((row) => row.key)),
    `${order} ${shown}`,
    isHeld,
  );
  // Who looks for one finds it.
  const folds = !wanted && foldsIdle(idle.size, sort);
  const present = new Set(processes.map(keyOfProcess));
  const hasNetwork = processes.some((process) => down(process) !== null);
  const columns = COLUMNS.filter((column) => (!column.only || column.only === mode) && (column.id !== 'network' || hasNetwork));

  const toggle = (key: string) =>
    setOpen((before) => {
      const next = new Set(before);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  return (
    <ListDetail back={{ to: '/machines/$id/running', params: { id: machine.id } }}>
      <div className={old ? 'page running-list is-old' : 'page running-list'}>
        <RunningNav at="programs" />
        {!processes.length ? (
          online ? <Waiting /> : <Nothing>Shows when the machine is back.</Nothing>
        ) : (
          <>
            <div className="running-bar">
              <Segmented label="How to show the processes" options={MODES} value={mode} onChange={setMode} />
              <span className="quiet">
                {wanted ? `${count(found.length)} of ` : ''}
                {plural(processes.length, 'process', 'processes')}
              </span>
              <SearchField label="Name, user, service or PID" value={search} onChange={setSearch} />
            </div>
            <LiveTable
              label={MODES[mode]}
              columns={columns}
              sort={sort}
              onSort={setSort}
              sample={rows[0]}
              lines={linesOf(folds && !showsIdle ? rows.filter((row) => !idle.has(row.key)) : rows, mode, open)}
              table={table}
            >
              {(line, index) => (
                <Entry
                  key={line.key}
                  index={index}
                  line={line}
                  mode={mode}
                  isOpen={open.has(line.row.key)}
                  isShown={!line.member && isShown(line.row)}
                  onToggle={toggle}
                  isGone={(line.member ? [line.member.process] : line.row.processes).every((one) => !present.has(keyOfProcess(one)))}
                  hasNetwork={hasNetwork}
                />
              )}
            </LiveTable>
            {folds ? <IdleLine count={idle.size} noun={NOUNS[mode]} isOpen={showsIdle} onToggle={() => setShowsIdle(!showsIdle)} /> : null}
            {rows.length ? null : <Nothing>No process with “{clean(wanted)}”</Nothing>}
          </>
        )}
      </div>
    </ListDetail>
  );
}

function Entry({
  line: { row, member },
  index,
  mode,
  isOpen,
  isShown,
  onToggle,
  isGone,
  hasNetwork,
}: {
  line: Line;
  index: number;
  mode: Mode;
  isOpen: boolean;
  /** Its details stand beside the list. */
  isShown: boolean;
  onToggle: (key: string) => void;
  isGone: boolean;
  hasNetwork: boolean;
}) {
  const links = useLinks();
  const openDetail = useOpenDetail();
  const process = member?.process;
  const many = !process && row.processes.length > 1;
  // A family of processes is named by the one that started it, and its details show the tree.
  const isTree = !process && mode === 'families' && row.kind === 'process';
  const first = process ?? (isTree ? branchesOf(row.processes)[0]!.process : row.processes[0]!);
  const group = !process && mode === 'families' && row.kind !== 'process' ? row.kind : undefined;
  const use = process ?? row.use;
  const name = clean(process ? process.name : row.name);
  const number = plural(row.processes.length, 'process', 'processes');
  // The shorter word where a row deep in a tree has little room.
  const second = process ? (
    <>
      <span className="running-wide">Process</span>
      <span className="running-narrow">PID</span> {process.pid}
    </>
  ) : group ? (
    `${group === 'service' ? 'Service' : 'Container'}, ${number}`
  ) : (
    [clean(whereOf(first) ?? first.user), many && number].filter(Boolean).join(', ')
  );
  const to =
    group === 'service'
      ? links.service(first.service!)
      : group === 'container'
        ? links.container(first.container!)
        : many && !isTree
          ? links.app(row.name)
          : links.process(first);

  return (
    <tr aria-rowindex={index} className={isGone ? 'running-gone' : undefined}>
      <th scope="row">
        {member ? <TreeLines row={member} /> : null}
        <div
          className={member ? 'running-cell running-member' : 'running-cell'}
          style={member ? ({ '--level': member.level } as CSSProperties) : undefined}
        >
          {mode === 'processes' || member ? null : many ? (
            <button
              className="icon-button running-toggle"
              aria-expanded={isOpen}
              aria-label={`Processes of ${name}`}
              onClick={() => onToggle(row.key)}
            >
              <Icon name={isOpen ? 'unfold' : 'next'} size={16} />
            </button>
          ) : (
            <span className="running-toggle" />
          )}
          {/* A link to a page of services or containers is no detail of this list. */}
          <Link {...(group ? {} : openDetail)} {...to} {...(isShown && !group ? { 'aria-current': 'page' } : {})} className="program" title={name}>
            {member ? null : (
              // A container can have any name, what runs in it says more.
              <ProgramMark name={row.name} inside={group === 'container' ? first.name : (first.container ?? first.service)} />
            )}
            <span className="words">
              <span className="title">{name}</span>
              <span className="second">{isGone ? 'Ended' : second}</span>
              {/* The lines are only to be seen. The row of the family is the first level. */}
              {member ? <span className="sr">, level {member.level + 1}</span> : null}
            </span>
          </Link>
        </div>
      </th>
      {mode === 'processes' ? (
        <>
          <td className="running-c-pid">{first.pid}</td>
          <td className="running-c-user">{clean(first.user)}</td>
        </>
      ) : null}
      <td className="c-cpu">
        <Cores of={use.cpu} />
      </td>
      <td className="c-memory">
        <Value of={sizeParts(use.memory)} />
      </td>
      <td className="c-disk">
        <Value of={rateParts(use.readRate + use.writeRate)} />
      </td>
      {hasNetwork ? (
        <td className="c-network">
          <Value of={rateParts(down(use))} />
        </td>
      ) : null}
    </tr>
  );
}
