// The table of what runs now. It draws only the rows on screen, so that thousands stay smooth, and
// its order stands still while somebody is at the rows.
import { inHeldRows, type Row } from '@pocketop/client/running.ts';
import { type ReactNode, type RefObject, useLayoutEffect, useRef, useState } from 'react';

import { type Column, Heads, type Sorting } from '../parts/table.tsx';

/** The height of a row, see `tbody tr` in `style.css`. A row here never grows. */
const ROW = 56;
/** Rows drawn above and below what is seen, so that the keys and a fast scroll find them. */
const OVER = 10;
/** With the pointer over it, or with the keyboard in it. A finger leaves no pointer behind. */
export const isUnder = (element: Element | null): boolean =>
  !!element &&
  ((matchMedia('(hover: hover)').matches && element.matches(':hover')) || !!element.querySelector(':focus-visible'));

/**
 * The rows as they are shown. Their order stands still while somebody is at them: then one that is
 * gone keeps its place, and one that is new comes at the end. A new `order`, such as another column,
 * sorts at once.
 */
export function useSteadyRows(rows: Row[], order: string, isHeld: boolean): Row[] {
  const last = useRef({ order, rows: [] as Row[] });
  const before = last.current;
  const shown = isHeld && before.order === order && before.rows.length ? inHeldRows(rows, before.rows) : rows;
  last.current = { order, rows: shown };
  return shown;
}

export function LiveTable<L, C>({
  label,
  columns,
  sort,
  onSort,
  sample,
  lines,
  table,
  children,
}: {
  /** For screen readers. */
  label: string;
  columns: Column<C>[];
  sort: Sorting;
  onSort: (sort: Sorting) => void;
  sample: C | undefined;
  lines: L[];
  table: RefObject<HTMLTableElement | null>;
  /** The `<tr>` of a line, with its key and this `aria-rowindex`. */
  children: (line: L, index: number) => ReactNode;
}) {
  const body = useRef<HTMLTableSectionElement>(null);
  const [range, setRange] = useState({ first: 0, last: 40 });

  useLayoutEffect(() => {
    const measure = () => {
      const { top } = body.current!.getBoundingClientRect();
      const first = Math.max(0, Math.floor(-top / ROW) - OVER);
      const last = Math.max(0, Math.ceil((innerHeight - top) / ROW) + OVER);
      setRange((before) => (before.first === first && before.last === last ? before : { first, last }));
    };
    measure();
    addEventListener('scroll', measure, { capture: true, passive: true });
    addEventListener('resize', measure);
    return () => {
      removeEventListener('scroll', measure, { capture: true });
      removeEventListener('resize', measure);
    };
  });

  const first = Math.min(range.first, lines.length);
  const last = Math.min(range.last, lines.length);
  // One cell: columns go away on a narrow screen, and a span over more of them would add some.
  const gap = (rows: number) =>
    rows > 0 ? (
      <tr className="running-gap" aria-hidden="true">
        <td style={{ height: rows * ROW }} />
      </tr>
    ) : null;

  return (
    <table ref={table} className="running-table" aria-label={label} aria-rowcount={lines.length + 1}>
      <Heads columns={columns} sort={sort} onSort={onSort} sample={sample} />
      <tbody ref={body}>
        {gap(first)}
        {lines.slice(first, last).map((line, i) => children(line, first + i + 2))}
        {gap(lines.length - last)}
      </tbody>
    </table>
  );
}
