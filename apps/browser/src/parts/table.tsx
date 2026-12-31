// A table that sorts by its columns and shows its first rows. With values that change each second,
// its order stands still while the pointer is over it. Also the values in it.
import { type Amount, coresParts, count } from '@pocketop/client/format.ts';
import { type ReactNode, useRef, useState } from 'react';

import { Icon } from '../parts.tsx';

export type Column<T> = {
  id: string;
  name: string;
  /**
   * What to sort by. A column of words begins with A, one of numbers with the largest. A row
   * without a value (null) stands last either way.
   */
  by?: (row: T) => number | string | null;
  /** For its width, and where it goes away on a narrow screen. */
  className?: string;
};

export const Value = ({ of }: { of: Amount | null }) =>
  of ? (
    <>
      <b>{of.number}</b> <span className="quiet">{of.unit}</span>
    </>
  ) : (
    <span className="dash">–</span>
  );

/** Whether something does nothing worth a number: less than a hundredth of a core. `cpu` is percent of one. */
export const isIdle = (cpu: number): boolean => cpu < 1;

/** What something takes of the processor. */
export const Cores = ({ of }: { of: number | null }) =>
  of !== null && isIdle(of) ? <span className="quiet">idle</span> : <Value of={of === null ? null : coresParts(of)} />;

/** Fewer idle rows than this stay in the list. */
const FOLDS = 3;

/** Whether so many idle rows become one line, which is only where they stand together at the end. */
export const foldsIdle = (idle: number, { by, isDown }: Sorting): boolean => idle >= FOLDS && by === 'cpu' && isDown;

/** The line for all idle rows, which shows them. */
export const IdleLine = ({ count: many, noun, isOpen, onToggle }: { count: number; noun: string; isOpen: boolean; onToggle: () => void }) => (
  <button className="idle-line" aria-expanded={isOpen} onClick={onToggle}>
    <span>
      {count(many)} {noun} are idle
    </span>
    <span>{isOpen ? 'Hide' : 'Show'}</span>
  </button>
);

/** `now`, or what it was when `isStill` began. Another `key` counts at once. */
export function useStill<T>(now: T, key: string, isStill: boolean): T {
  const last = useRef({ key, value: now });
  if (!isStill || last.current.key !== key) last.current = { key, value: now };
  return last.current.value;
}

const compare = (a: number | string, b: number | string) =>
  typeof a === 'string' ? a.localeCompare(b as string) : a - (b as number);

export type Sorting = { by: string; isDown: boolean };

/** The head row, whose names sort. A column of words begins with A, as `sample` shows. */
export function Heads<T>({
  columns,
  sort,
  onSort,
  sample,
}: {
  columns: Column<T>[];
  sort: Sorting;
  onSort: (sort: Sorting) => void;
  sample: T | undefined;
}) {
  return (
    <thead>
      <tr>
        {columns.map((column) => (
          <th
            key={column.id}
            scope="col"
            className={column.className}
            aria-sort={column.id === sort.by ? (sort.isDown ? 'descending' : 'ascending') : column.by ? 'none' : undefined}
          >
            {column.by ? (
              <button
                onClick={() => {
                  const isWord = typeof sample !== 'undefined' && typeof column.by!(sample) === 'string';
                  onSort({ by: column.id, isDown: column.id === sort.by ? !sort.isDown : !isWord });
                }}
              >
                <span>{column.name}</span>
                {column.id === sort.by ? (
                  <span className="way">
                    <Icon name={sort.isDown ? 'unfold' : 'fold'} size={14} />
                  </span>
                ) : null}
              </button>
            ) : (
              column.name
            )}
          </th>
        ))}
      </tr>
    </thead>
  );
}

export function Table<T>({
  label,
  columns,
  rows,
  keyOf,
  initial,
  shows,
  noun,
  first = 50,
  isLive = false,
  cpuOf,
  children,
}: {
  /** For screen readers, such as "Programs". */
  label: string;
  columns: Column<T>[];
  rows: T[];
  keyOf: (row: T) => string;
  initial: { by: string; isDown: boolean };
  /** What a filter of the screen leaves. */
  shows?: (row: T) => boolean;
  /** Of the rows, for "Show all 120 programs". */
  noun: string;
  first?: number;
  /** The values change on their own: the order stands still under the pointer. */
  isLive?: boolean;
  /** Percent of one core. With it, idle rows are one line while the busiest stand first. */
  cpuOf?: (row: T) => number;
  /** The `<tr>` of a row. Its `<th scope="row">` comes first. */
  children: (row: T) => ReactNode;
}) {
  const [sort, setSort] = useState(initial);
  const [showsAll, setShowsAll] = useState(false);
  const isOver = useRef(false);

  const by = columns.find((column) => column.id === sort.by)!.by!;
  const sorted = [...rows].sort((a, b) => {
    const [x, y] = [by(a), by(b)];
    const order =
      x === null || y === null ? Number(x === null) - Number(y === null) : compare(x, y) * (sort.isDown ? -1 : 1);
    return order || keyOf(a).localeCompare(keyOf(b));
  });
  const still = useStill(
    { keys: sorted.map(keyOf), idle: new Set(cpuOf && sorted.filter((row) => isIdle(cpuOf(row))).map(keyOf)) },
    `${sort.by} ${sort.isDown}`,
    isLive && isOver.current,
  );
  const place = new Map(still.keys.map((key, i) => [key, i]));
  const placeOf = (row: T) => place.get(keyOf(row)) ?? Number.MAX_SAFE_INTEGER;
  sorted.sort((a, b) => placeOf(a) - placeOf(b));

  const found = shows ? sorted.filter(shows) : sorted;
  const idle = found.filter((row) => still.idle.has(keyOf(row))).length;
  const folds = foldsIdle(idle, sort);
  const busy = folds ? found.filter((row) => !still.idle.has(keyOf(row))) : found;

  return (
    <>
      <table
        aria-label={label}
        onPointerEnter={(event) => (isOver.current = event.pointerType === 'mouse')}
        onPointerLeave={() => (isOver.current = false)}
      >
        <Heads
          columns={columns}
          sort={sort}
          onSort={setSort}
          sample={rows[0]}
        />
        <tbody>{(showsAll ? found : busy.slice(0, first)).map(children)}</tbody>
      </table>
      {folds && busy.length <= first ? (
        <IdleLine count={idle} noun={noun} isOpen={showsAll} onToggle={() => setShowsAll(!showsAll)} />
      ) : found.length > first ? (
        <button className="button more" aria-expanded={showsAll} onClick={() => setShowsAll(!showsAll)}>
          {showsAll ? 'Show fewer' : `Show all ${count(found.length)} ${noun}`}
        </button>
      ) : null}
    </>
  );
}
