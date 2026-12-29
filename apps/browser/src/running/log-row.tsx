// One line of a log: when, from whom, and what.
import { clean } from '@pocketop/client/check.ts';
import { clockExactly } from '@pocketop/client/format.ts';
import type { LogLine } from '@pocketop/protocol';
import type { ReactNode } from 'react';

/** A longer line is cut: nobody reads it, and the browser slows down. */
const LONGEST = 4000;
/** Also said, so that colour is not the only sign. */
const SAID = { info: null, warning: 'Warning: ', critical: 'Error: ' };

/** `find` is what was searched for, and is marked. `children` are what can be done with the line. */
export function LogRow({ line, find = '', children }: { line: LogLine; find?: string; children?: ReactNode }) {
  const text = line.message.slice(0, LONGEST);
  const wanted = find.toLowerCase();
  const parts: ReactNode[] = [];
  let from = 0;
  for (let at = wanted ? text.toLowerCase().indexOf(wanted) : -1; at >= 0; at = text.toLowerCase().indexOf(wanted, from)) {
    parts.push(text.slice(from, at), <mark key={at}>{text.slice(at, at + wanted.length)}</mark>);
    from = at + wanted.length;
  }
  parts.push(text.slice(from));
  return (
    <div className={`running-line ${line.severity}`}>
      <time dateTime={new Date(line.time).toISOString()}>{clockExactly(line.time)}</time>
      <span className="running-source">{clean(line.source)}</span>
      <span className="running-message">
        {SAID[line.severity] ? <span className="sr">{SAID[line.severity]}</span> : null}
        {parts}
      </span>
      {children}
    </div>
  );
}
