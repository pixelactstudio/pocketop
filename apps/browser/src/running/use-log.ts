// The lines of one question to the log: the newest first, new ones every two seconds, and older
// ones on request.
//
// shortcut: the same as `use-log.ts` of the app, as the client package has no React and the two apps
// pin different ones. Share it when they agree on one.
import { useEffect, useRef, useState } from 'react';
import { Disconnected, type Connection } from '@pocketop/client/connection.ts';

import { asked, MOST_LINES, numbered, type LogFilter, type Numbered } from '@pocketop/client/log.ts';

/** Of one page, and of what may have been written since the last question. */
const PAGE = 200;
const MOST_NEW = 1000;

type Log = {
  key: string;
  /** Oldest first. */
  lines: Numbered[];
  /** The newest line when the list was stopped, and null while it follows. */
  mark: number | null;
  /** Where the oldest answer began, which may be a line that was not kept. */
  from: number | null;
  loaded: boolean;
  error: string | null;
  /** Why older lines did not come the last time. */
  olderError: string | null;
  /** There is nothing older. */
  start: boolean;
};

const empty = (key: string): Log => ({ key, lines: [], mark: null, from: null, loaded: false, error: null, olderError: null, start: false });

export function useLog(
  connection: Connection,
  { source, severity, search }: LogFilter,
  /** Only lines before this time, and no new ones. */
  until: number | null,
  /** The machine answers. */
  reads: boolean,
) {
  const key = JSON.stringify([source, severity, search, until]);
  const [stored, setStored] = useState(() => empty(key));
  const log = stored.key === key ? stored : empty(key);
  // An answer that comes after the question has changed is for no one.
  const change = (make: (log: Log) => Log) => setStored((old) => (old.key === key ? make(old) : old));
  /** The time after which the next new lines are asked for. */
  const last = useRef<{ key: string; after: number } | null>(null);
  const busy = useRef(false);
  const [tries, setTries] = useState(0);

  useEffect(() => {
    // A new question starts with its newest page. Lines of a time in the past are asked for once.
    if (last.current?.key !== key) last.current = null;
    if (!reads || (until !== null && last.current)) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const put = (make: (log: Log) => Log) => setStored((old) => make(old.key === key ? old : empty(key)));
    const { query, keeps } = asked({ source, severity, search });
    const read = () => {
      const after = last.current?.after ?? null;
      // Until a line is there: what was written a moment before this question is not missed.
      const asking = (connection.state.live.time || Date.now()) - 60_000;
      const again = () => {
        // Lines of a time in the past do not grow.
        if (until === null) timer = setTimeout(read, 2000);
      };
      connection
        .logs(after === null ? { ...query, before: until, limit: PAGE } : { ...query, after, limit: MOST_NEW })
        .then(
          (found) => {
            if (stopped) return;
            last.current = { key, after: found.at(-1)?.time ?? after ?? asking };
            const lines = numbered(found.filter(keeps));
            put((log) =>
              after === null
                ? { ...empty(key), loaded: true, lines, from: found[0]?.time ?? null }
                : // shortcut: what goes beyond the most is dropped from the old end, so reading
                  // back stops there.
                  { ...log, error: null, lines: lines.length ? [...log.lines, ...lines].slice(-MOST_LINES) : log.lines },
            );
            again();
          },
          (error: Error) => {
            if (stopped || error instanceof Disconnected) return;
            put((log) => ({ ...log, error: log.loaded ? log.error : error.message }));
            // A search that took too long is not asked again and again.
            if (after !== null) again();
          },
        );
    };
    read();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [connection, key, source, severity, search, until, reads, tries]);

  const older = () => {
    if (!reads || busy.current || log.start || log.from === null || log.lines.length >= MOST_LINES) return;
    const { query, keeps } = asked({ source, severity, search });
    busy.current = true;
    connection.logs({ ...query, before: log.from, limit: PAGE }).then(
      (found) => {
        busy.current = false;
        change((now) => ({
          ...now,
          olderError: null,
          start: found.length === 0,
          from: found[0]?.time ?? now.from,
          lines: [...numbered(found.filter(keeps)), ...now.lines],
        }));
      },
      (error: Error) => {
        busy.current = false;
        change((now) => ({ ...now, olderError: error.message }));
      },
    );
  };

  // A stopped list whose line was dropped shows the oldest that are left.
  const end = log.mark === null ? log.lines.length : log.lines.findIndex(({ id }) => id === log.mark) + 1;
  const shown = log.mark === null || end > 0 ? log.lines.slice(0, end) : log.mark ? log.lines.slice(0, PAGE) : [];

  return {
    lines: shown,
    /** Lines that came while the list stood still. */
    waiting: log.lines.length - shown.length,
    stopped: log.mark !== null,
    loaded: log.loaded,
    error: log.error,
    olderError: log.olderError,
    atStart: log.start || log.from === null,
    /** No more is kept, so nothing older is asked for. */
    isFull: log.lines.length >= MOST_LINES,
    older,
    /** After an error on the first page. */
    retry: () => {
      last.current = null;
      setTries(tries + 1);
    },
    stop: () => change((now) => (now.mark === null ? { ...now, mark: now.lines.at(-1)?.id ?? 0 } : now)),
    follow: () => change((now) => ({ ...now, mark: null })),
  };
}
