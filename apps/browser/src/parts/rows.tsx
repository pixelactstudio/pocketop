// The entries of a list, names with their values, and long lists that show their first ones.
import { count } from '@pocketop/client/format.ts';
import type { IconName } from '@pocketop/client/icons.ts';
import { createLink } from '@tanstack/react-router';
import { type ComponentPropsWithRef, Fragment, type ReactNode, useState } from 'react';

import { Icon } from '../parts.tsx';

export type Entry = {
  icon?: IconName;
  /** Instead of the icon, such as `<ProgramMark>`. */
  mark?: ReactNode;
  name: ReactNode;
  second?: ReactNode;
  value?: ReactNode;
};

const Inside = ({ icon, mark, name, second, value }: Entry) => (
  <>
    {mark ?? (icon ? (
      <span className="circle">
        <Icon name={icon} />
      </span>
    ) : null)}
    <span className="words">
      <span className="title">{name}</span>
      {second ? <span className="second">{second}</span> : null}
    </span>
    {value ? <span className="value">{value}</span> : null}
  </>
);

/** An entry that does something on this page, or only says something. */
export const Item = ({ onClick, label, ...entry }: Entry & { onClick?: () => void; label?: string }) =>
  onClick ? (
    <button className="item" aria-label={label} onClick={onClick}>
      <Inside {...entry} />
    </button>
  ) : (
    <div className="item">
      <Inside {...entry} />
    </div>
  );

function Anchor({ icon, mark, name, second, value, className = '', ...link }: Entry & Omit<ComponentPropsWithRef<'a'>, 'name'>) {
  return (
    <a {...link} className={`item ${className}`}>
      <Inside icon={icon} mark={mark} name={name} second={second} value={value} />
    </a>
  );
}

/** An entry that opens a page: `<LinkItem to=… params=… name=…>`. The open one is marked. */
export const LinkItem = createLink(Anchor);

/** A list that starts with its first entries, such as "Show all 24". */
export function Fold<T>({
  items,
  keyOf,
  first = 5,
  label,
  children,
}: {
  items: readonly T[];
  keyOf: (item: T) => string | number;
  first?: number;
  /** For screen readers, where no heading says what the list is. */
  label?: string;
  children: (item: T) => ReactNode;
}) {
  const [showsAll, setShowsAll] = useState(false);
  return (
    <>
      <ul className="items" aria-label={label}>
        {(showsAll ? items : items.slice(0, first)).map((item) => (
          <li key={keyOf(item)}>{children(item)}</li>
        ))}
      </ul>
      {items.length > first ? (
        <button className="button more" aria-expanded={showsAll} onClick={() => setShowsAll(!showsAll)}>
          {showsAll ? 'Show fewer' : `Show all ${count(items.length)}`}
        </button>
      ) : null}
    </>
  );
}

type Fact = readonly [name: string, value: ReactNode];

/** Names and their values. What has no value is left out. */
export const Facts = ({ rows }: { rows: readonly (Fact | false | null | undefined)[] }) => (
  <dl className="facts">
    {rows.map((row) =>
      row && row[1] !== null && row[1] !== undefined && row[1] !== '' && row[1] !== false ? (
        <Fragment key={row[0]}>
          <dt>{row[0]}</dt>
          <dd>{row[1]}</dd>
        </Fragment>
      ) : null,
    )}
  </dl>
);
