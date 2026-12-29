// The processes that run now: one row for those of one name in one place, or whole families as a
// tree. A row renders again only when one of its words changes, and the order stands still while a
// finger is on the list.
import { memo, useState, type ReactNode } from 'react';
import { View } from 'react-native';
import { clean } from '@pocketop/client/check.ts';
import { count, plural } from '@pocketop/client/format.ts';
import type { Fallback } from '@pocketop/client/kinds.ts';
import { finds } from '@pocketop/client/programs.ts';
import { inHeldRows, rowsOfFamilies, rowsOfProcesses, shownValues, SORTS, type Row, type Sort } from '@pocketop/client/running.ts';
import { capital } from '@pocketop/client/said.ts';

import { useMachineState } from '../machines.ts';
import { Chips } from './button.tsx';
import { useEntry } from './machine.tsx';
import { useOpenPage } from './program-rows.tsx';
import { ProcessRow, TreeRow } from './rows.tsx';
import { CountHead } from './running-head.tsx';
import { SheetList, useHeld } from './sheet-list.tsx';
import { Says, Waiting } from './waiting.tsx';

const NEEDS = { processes: true };

type Item =
  | { kind: 'row'; key: string; row: Row }
  | { kind: 'family'; key: string; row: Row; open: boolean }
  | { kind: 'member'; key: string; row: Row; place: number };

export function ProcessList({
  above,
  search,
  onSearch,
  sort,
  onSort,
  tree,
  onTree,
}: {
  above: ReactNode;
  /** Null while nothing is searched. */
  search: string | null;
  onSearch: () => void;
  sort: Sort;
  onSort: (sort: Sort) => void;
  tree: boolean;
  onTree: (tree: boolean) => void;
}) {
  const { connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  const [opened, setOpened] = useState<ReadonlySet<string> | null>(null);
  const old = state.status !== 'online';
  const { processes } = state.live;
  const searching = search !== null;
  const asTree = tree && !searching;
  const found = searching ? processes.filter((process) => finds(process, search)) : processes;
  const { shown: rows, touch } = useHeld(
    asTree ? rowsOfFamilies(found, sort) : rowsOfProcesses(found, sort),
    `${asTree} ${sort} ${search}`,
    inHeldRows,
  );

  if (processes.length === 0) {
    return (
      <View style={{ flex: 1 }}>
        {above}
        <Waiting state={state} />
      </View>
    );
  }

  // The first family is open until the finger says otherwise.
  const open = opened ?? new Set(rows.slice(0, 1).map((row) => row.key));
  const toggle = (key: string) => {
    const next = new Set(open);
    if (!next.delete(key)) next.add(key);
    setOpened(next);
  };

  const items: Item[] = !asTree
    ? rows.map((row) => ({ kind: 'row', key: row.key, row }))
    : rows.flatMap((row): Item[] => {
        const head: Item = { kind: 'family', key: row.key, row, open: open.has(row.key) };
        if (!head.open || isAlone(row)) return [head];
        return [head, ...row.processes.map((process, place): Item => ({ kind: 'member', key: `${row.key} ${process.pid}`, row, place }))];
      });

  return (
    <SheetList
      tabs
      data={items}
      keyExtractor={(item) => item.key}
      {...touch}
      above={
        searching ? (
          <Says text={`${count(found.length)} of ${count(processes.length)}, by name, user, service or number`} />
        ) : (
          <>
            {above}
            <CountHead
              total={processes.length}
              one="process"
              many="processes"
              old={old}
              tree={{ on: tree, onChange: onTree }}
              onSearch={onSearch}
            />
            <Chips label="Sort by" options={SORTS} value={sort} onChange={onSort} />
          </>
        )
      }
      empty={<Says text="No running process matches." />}
      renderItem={({ item }) => {
        const { row } = item;
        if (item.kind === 'member') {
          const process = row.processes[item.place]!;
          const values = shownValues(process, sort);
          return (
            <Member
              pid={process.pid}
              started={process.started}
              name={process.name}
              title={clean(process.name)}
              value={values.value}
              other={values.other}
              more={item.place < row.processes.length - 1}
            />
          );
        }
        const first = row.processes[0]!;
        const { value, other } = shownValues(row.use, sort);
        if (item.kind === 'family' && !isAlone(row)) {
          return (
            <FamilyLine
              id={row.key}
              mark={row.name}
              kind={row.kind === 'service' || row.kind === 'container' ? row.kind : 'program'}
              // A container can have any name, what runs in it says more.
              inside={row.kind === 'container' ? first.name : (first.container ?? first.service)}
              title={clean(row.name)}
              second={[row.kind === 'process' ? null : row.kind && capital(row.kind), plural(row.processes.length, 'process', 'processes')]
                .filter(Boolean)
                .join(', ')}
              value={value}
              other={other}
              old={old}
              open={item.open}
              onToggle={toggle}
            />
          );
        }
        return (
          <ProcessLine
            pid={first.pid}
            started={first.started}
            mark={first.name}
            inside={first.container ?? first.service}
            title={clean(first.name)}
            second={clean(first.container ?? first.service ?? first.user)}
            value={value}
            other={other}
            old={old}
            many={row.processes.length > 1}
          />
        );
      }}
    />
  );
}

/** A process that started nothing and belongs to nothing has no family to unfold. */
const isAlone = (row: Row) => row.kind === 'process' && row.processes.length === 1;

const ProcessLine = memo(function ProcessLine({
  pid,
  started,
  mark,
  inside,
  title,
  second,
  value,
  other,
  old,
  many,
}: {
  pid: number;
  started: number;
  mark: string;
  inside: string | null;
  title: string;
  second: string;
  value: string;
  other: string;
  old: boolean;
  /** Several processes of this name: the row opens their family. */
  many: boolean;
}) {
  const open = useOpenPage();
  return (
    <ProcessRow
      name={mark}
      inside={inside}
      title={title}
      second={second}
      value={value}
      other={other}
      state={old ? 'old' : undefined}
      onPress={() => open(many ? 'family' : 'process', { pid: String(pid), started: String(started), name: mark })}
    />
  );
});

const FamilyLine = memo(function FamilyLine({
  id,
  mark,
  kind,
  inside,
  title,
  second,
  value,
  other,
  old,
  open,
  onToggle,
}: {
  id: string;
  mark: string;
  kind: Fallback;
  inside: string | null;
  title: string;
  second: string;
  value: string;
  other: string;
  old: boolean;
  open: boolean;
  onToggle: (id: string) => void;
}) {
  return (
    <ProcessRow
      name={mark}
      kind={kind}
      inside={inside}
      title={title}
      second={second}
      value={value}
      other={other}
      state={old ? 'old' : undefined}
      fold={open ? 'open' : 'folded'}
      onPress={() => onToggle(id)}
    />
  );
});

const Member = memo(function Member({
  pid,
  started,
  name,
  title,
  value,
  other,
  more,
}: {
  pid: number;
  started: number;
  name: string;
  title: string;
  value: string;
  other: string;
  more: boolean;
}) {
  const open = useOpenPage();
  return (
    <TreeRow
      level={1}
      more={more}
      title={title}
      second={`Process ${pid}`}
      value={value}
      other={other}
      onPress={() => open('process', { pid: String(pid), started: String(started), name })}
    />
  );
});
