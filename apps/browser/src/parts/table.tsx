// A table that sorts by its columns and shows its first rows. With values that change each second,
// its order stays for a while and while the pointer is over it.
import { count } from '@pocketop/client/format.ts';
import { type ReactNode, useEffect, useRef, useState } from 'react';

import { Icon } from '../parts.tsx';

export type Column<T> = {
  id: string;
  name: string;
  /** What to sort by. A column of words begins with A, one of numbers with the largest. */
  by?: (row: T) => number | string;
  /** For its width, and where it goes away on a narrow screen. */
  className?: string;
};

const compare = (a: number | string, b: number | string) =>
  typeof a === 'string' ? a.localeCompare(b as string) : a - (b as number);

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
  /** The values change on their own: sorted again at most every 5 seconds. */
  isLive?: boolean;
  /** The `<tr>` of a row. Its `<th scope="row">` comes first. */
  children: (row: T) => ReactNode;
}) {
  const [sort, setSort] = useState(initial);
  const [held, setHeld] = useState<string[] | null>(null);
  const [showsAll, setShowsAll] = useState(false);
  const isOver = useRef(false);
  const sortedAt = useRef(0);

  const by = columns.find((column) => column.id === sort.by)!.by!;
  const sorted = [...rows].sort(
    (a, b) => compare(by(a), by(b)) * (sort.isDown ? -1 : 1) || keyOf(a).localeCompare(keyOf(b)),
  );
  useEffect(() => {
    if (!isLive || !rows.length || (held && (isOver.current || Date.now() - sortedAt.current < 5000))) return;
    sortedAt.current = Date.now();
    setHeld(sorted.map(keyOf));
  }, [rows, held === null]);

  const place = new Map(isLive ? held?.map((key, i) => [key, i]) : undefined);
  const ordered = isLive
    ? sorted.sort((a, b) => (place.get(keyOf(a)) ?? Number.MAX_SAFE_INTEGER) - (place.get(keyOf(b)) ?? Number.MAX_SAFE_INTEGER))
    : sorted;
  const found = shows ? ordered.filter(shows) : ordered;

  return (
    <>
      <table
        aria-label={label}
        onPointerEnter={(event) => (isOver.current = event.pointerType === 'mouse')}
        onPointerLeave={() => (isOver.current = false)}
      >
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
                      const isWord = typeof rows[0] !== 'undefined' && typeof column.by!(rows[0]) === 'string';
                      setSort({ by: column.id, isDown: column.id === sort.by ? !sort.isDown : !isWord });
                      setHeld(null);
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
        <tbody>{(showsAll ? found : found.slice(0, first)).map(children)}</tbody>
      </table>
      {found.length > first ? (
        <button className="button more" aria-expanded={showsAll} onClick={() => setShowsAll(!showsAll)}>
          {showsAll ? 'Show fewer' : `Show all ${count(found.length)} ${noun}`}
        </button>
      ) : null}
    </>
  );
}
