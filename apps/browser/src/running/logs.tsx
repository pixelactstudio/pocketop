// The log of a machine, following live: a graph of how much was written when, a choice by severity,
// service and time, and a search. What the person reads never moves.
import { clean, cleanText } from '@pocketop/client/check.ts';
import { clock, clockExactly, count, day, midnight, plural } from '@pocketop/client/format.ts';
import { bySource, MOST_LINES, type Numbered } from '@pocketop/client/log.ts';
import { useNavigate, useSearch } from '@tanstack/react-router';
import { Fragment, memo, type KeyboardEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react';

import { useScreen } from '../context.ts';
import { type Range, RANGES } from '../graph.ts';
import { Icon } from '../parts.tsx';
import { Ranges, SearchField, Segmented } from '../parts/controls.tsx';
import { type Mark, RecordedGraph } from '../parts/graph.tsx';
import { NotAllowed, Nothing, TooOld, Waiting } from '../parts/states.tsx';
import { say } from '../parts/toast.tsx';
import { useAsk, useTitle } from '../use.ts';
import { LogRow } from './log-row.tsx';
import { RunningNav } from './nav.tsx';
import { useLog } from './use-log.ts';
import './running.css';

type Level = 'all' | 'warning' | 'critical';
const LEVELS: Record<Level, string> = { all: 'All', warning: 'Warnings', critical: 'Errors' };
/** How long one bar of the graph stands for. */
const STEPS: Partial<Record<Range, number>> = { '1h': 60_000, '24h': 600_000, '7d': 3_600_000 };
/** The agent gives no more at once. */
const MOST_ASKED = 1000;

type Look = { service?: string; time?: number; level?: string };

export default function Logs() {
  const { machine, state, online } = useScreen();
  useTitle(`Logs · ${clean(machine.name)}`);
  const look: Look = useSearch({ strict: false });
  const navigate = useNavigate();
  const set = (next: Look) =>
    void navigate({ to: '/machines/$id/logs', params: { id: machine.id }, search: { ...look, ...next }, replace: true });
  // Before the machine has answered, nothing is known about the rights.
  const refused = online && !state.permissions.logs;

  return (
    <div className="sheet page running-list">
      <RunningNav at="logs" />
      <h2 className="sr">Logs</h2>
      {state.tooOldFor.includes('logs') ? (
        <TooOld says="The version there cannot send its logs to this page. Everything else works as before." />
      ) : refused ? (
        <NotAllowed right="logs" />
      ) : (
        <Reader look={look} onLook={set} />
      )}
    </div>
  );
}

function Reader({ look, onLook }: { look: Look; onLook: (next: Look) => void }) {
  const { connection, online, old } = useScreen();
  const source = look.service ?? null;
  const level: Level = look.level === 'warning' || look.level === 'critical' ? look.level : 'all';
  // The minute that the address names is shown whole.
  const until = look.time ? look.time + 60_000 : null;
  const [typed, setTyped] = useState('');
  const [search, setSearch] = useState<string | null>(null);
  // Not with every letter.
  useEffect(() => {
    const timer = setTimeout(() => setSearch(typed.trim() || null), 400);
    return () => clearTimeout(timer);
  }, [typed]);

  const log = useLog(connection, { source, severity: level === 'all' ? null : level, search }, until, online);
  const box = useRef<HTMLOListElement>(null);
  /** The list was stopped by scrolling, so scrolling back to the end starts it again. */
  const byScroll = useRef(false);
  /** The line at the top of what is seen, and where it stands there. */
  const anchor = useRef<{ id: string; offset: number } | null>(null);
  const lastTop = useRef(0);
  const [open, setOpen] = useState<number | null>(null);
  /** The one line that Tab goes to. The arrow keys go from there. */
  const [at, setAt] = useState<number | null>(null);
  const paused = log.stopped || until !== null;

  const keep = () => {
    const list = box.current!;
    const rows = list.querySelectorAll<HTMLElement>('[data-id]');
    let [low, high] = [0, rows.length - 1];
    while (low < high) {
      const middle = (low + high) >> 1;
      const row = rows[middle]!;
      if (row.offsetTop + row.offsetHeight > list.scrollTop) high = middle;
      else low = middle + 1;
    }
    const row = rows[low];
    anchor.current = row ? { id: row.dataset.id!, offset: row.offsetTop - list.scrollTop } : null;
    lastTop.current = list.scrollTop;
  };

  // New lines come at the end, older ones at the start: neither may move what is read.
  useLayoutEffect(() => {
    const list = box.current;
    if (!list) return;
    if (!log.stopped) list.scrollTop = list.scrollHeight;
    else if (anchor.current) {
      const row = list.querySelector<HTMLElement>(`[data-id="${anchor.current.id}"]`);
      if (row) list.scrollTop = row.offsetTop - anchor.current.offset;
    }
    keep();
  }, [log.stopped, log.lines.length, log.lines[0]?.id, log.lines.at(-1)?.id, open, log.atStart, log.olderError]);

  const scrolled = () => {
    const list = box.current!;
    const below = list.scrollHeight - list.scrollTop - list.clientHeight;
    // Only a move upwards stops: a change of the window's size also leaves lines below.
    if (!log.stopped && below > 40 && list.scrollTop < lastTop.current) {
      byScroll.current = true;
      log.stop();
    } else if (log.stopped && below < 8 && byScroll.current) {
      byScroll.current = false;
      log.follow();
    }
    if (list.scrollTop < 200 && !log.olderError) log.older();
    keep();
  };

  const follow = () => {
    byScroll.current = false;
    onLook({ time: undefined });
    log.follow();
  };

  const tabbed = log.lines.some(({ id }) => id === at) ? at : (log.lines.at(-1)?.id ?? null);
  const arrows = (event: KeyboardEvent) => {
    const by = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    const from = (event.target as Element).closest('li')?.dataset.id;
    if (!by || !from) return;
    event.preventDefault();
    const next = log.lines[log.lines.findIndex(({ id }) => id === Number(from)) + by];
    if (next) box.current!.querySelector<HTMLElement>(`[data-id="${next.id}"] button`)?.focus();
  };

  return (
    <>
      <div className="running-bar">
        <Segmented
          label="Lines shown"
          options={LEVELS}
          value={level}
          onChange={(next) => onLook({ level: next === 'all' ? undefined : next })}
        />
        <Sources value={source} onChange={(next) => onLook({ service: next ?? undefined })} />
        <SearchField label="Search the lines" value={typed} onChange={setTyped} />
      </div>

      <Written source={source} level={level} until={until} onPick={(time) => onLook({ time })}>
        <button
          className="button"
          onClick={
            paused
              ? follow
              : () => {
                  byScroll.current = false;
                  log.stop();
                }
          }
        >
          <Icon name={paused ? 'resume' : 'pause'} size={16} />
          {paused ? 'Read again' : 'Pause'}
        </button>
        <span className="quiet" role="status">
          {!online ? 'The machine is not reachable' : until !== null ? 'Lines of a time in the past' : log.stopped ? 'Paused' : 'Live'}
        </span>
        <label className="running-until">
          <span className="quiet">Until</span>
          <input
            type="datetime-local"
            className="input"
            value={look.time ? localOf(look.time) : ''}
            onChange={(event) => onLook({ time: new Date(event.target.value).getTime() || undefined })}
          />
        </label>
      </Written>

      {!log.loaded ? (
        log.error ? (
          <div className="note" role="alert">
            <p>{cleanText(log.error, 300)}</p>
            <button className="button" onClick={log.retry}>
              Try again
            </button>
          </div>
        ) : online ? (
          <Waiting />
        ) : (
          <Nothing>Shows when the machine is back.</Nothing>
        )
      ) : (
        <div className={old ? 'running-log-box is-old' : 'running-log-box'}>
          <ol className="running-log" ref={box} onScroll={scrolled} onKeyDown={arrows} aria-label="Lines of the log, the newest last">
            <li className="running-log-start quiet">
              {log.olderError ? (
                <span role="alert">Older lines did not come. {cleanText(log.olderError, 300)} </span>
              ) : null}
              {log.lines.length === 0 ? (
                search ? 'No line has these words.' : 'No lines.'
              ) : log.isFull ? (
                `This page keeps ${count(MOST_LINES)} lines. To read before them, choose a time above.`
              ) : log.atStart ? (
                'There is nothing older.'
              ) : (
                <button className="button" onClick={log.older}>
                  Older lines
                </button>
              )}
            </li>
            {log.lines.map((line, i) => {
              const before = log.lines[i - 1];
              return (
                <Fragment key={line.id}>
                  {!before || midnight(before.time) !== midnight(line.time) ? <li className="running-day quiet">{day(line.time)}</li> : null}
                  <Line
                    line={line}
                    find={search ?? ''}
                    isOpen={line.id === open}
                    isTabbed={line.id === tabbed}
                    onOpen={setOpen}
                    onFocus={setAt}
                  >
                    {line.id === open ? <Actions line={line} onSource={() => onLook({ service: line.source })} /> : null}
                  </Line>
                </Fragment>
              );
            })}
          </ol>
          {log.waiting > 0 && until === null ? (
            <button className="button primary running-newer" onClick={follow}>
              {plural(log.waiting, 'new line')}
            </button>
          ) : null}
        </div>
      )}
    </>
  );
}

/** The value of a `datetime-local` field, in the time of this computer. */
const localOf = (time: number) => new Date(time - new Date(time).getTimezoneOffset() * 60_000).toISOString().slice(0, 16);

/** One line. Those that did not change are not drawn again, as there are thousands. */
const Line = memo(
  function Line({
    line,
    find,
    isOpen,
    isTabbed,
    onOpen,
    onFocus,
    children,
  }: {
    line: Numbered;
    find: string;
    isOpen: boolean;
    isTabbed: boolean;
    onOpen: (id: number | null) => void;
    onFocus: (id: number) => void;
    children: ReactNode;
  }) {
    const toggle = () => onOpen(isOpen ? null : line.id);
    return (
      <li
        data-id={line.id}
        className={isOpen ? 'is-open' : undefined}
        // Words that were marked with the mouse are for copying, and open nothing.
        onClick={(event) => !(event.target as Element).closest('button, a') && !String(getSelection()) && toggle()}
      >
        <LogRow line={line} find={find}>
          <button
            className="icon-button running-line-more"
            tabIndex={isTabbed ? 0 : -1}
            aria-expanded={isOpen}
            aria-label={`More about the line of ${clockExactly(line.time)}`}
            onClick={toggle}
            onFocus={() => onFocus(line.id)}
          >
            <Icon name="more" size={16} />
          </button>
        </LogRow>
        {children}
      </li>
    );
  },
  (a, b) => !a.isOpen && !b.isOpen && a.line === b.line && a.find === b.find && a.isTabbed === b.isTabbed,
);

function Actions({ line, onSource }: { line: Numbered; onSource: () => void }) {
  const { machine } = useScreen();
  const navigate = useNavigate();
  const copy = () =>
    navigator.clipboard.writeText(`${day(line.time)} ${clockExactly(line.time)} ${clean(line.source)}: ${line.message}`).then(
      () => say('Copied'),
      () => say('This browser did not copy it. Select the line and copy it.'),
    );
  return (
    <div className="running-line-actions">
      <button className="button" onClick={onSource}>
        Only from {clean(line.source)}
      </button>
      <button
        className="button"
        onClick={() => void navigate({ to: '/machines/$id/history/at/$time', params: { id: machine.id, time: String(line.time) } })}
      >
        What ran at {clock(line.time)}
      </button>
      <button className="button" onClick={copy}>
        Copy the line
      </button>
    </div>
  );
}

/** Who wrote the newest lines, to show those of one of them. */
function Sources({ value, onChange }: { value: string | null; onChange: (source: string | null) => void }) {
  const { connection } = useScreen();
  const { data, failed } = useAsk('log sources', () => connection.logs({ limit: MOST_ASKED }), { every: 60_000 });
  const sources = bySource(data ?? []);
  // One that wrote nothing of late, or that the address names.
  if (value !== null && !sources.some(({ source }) => source === value)) sources.push({ source: value, lines: 0 });
  return (
    <select
      className="input running-sources"
      aria-label="Service or program"
      title={failed ?? (data?.[0] ? `Counted since ${clock(data[0].time)}` : undefined)}
      value={value ?? ''}
      onChange={(event) => onChange(event.target.value || null)}
    >
      <option value="">All services</option>
      {sources.map(({ source, lines }) => (
        <option key={source} value={source}>
          {clean(source).replace(/\.service$/, '')} ({count(lines)})
        </option>
      ))}
    </select>
  );
}

/** How much was written when. A click on a time shows its lines. */
function Written({
  source,
  level,
  until,
  onPick,
  children,
}: {
  source: string | null;
  level: Level;
  until: number | null;
  onPick: (time: number) => void;
  /** What stands in one row with the choice of the time shown. */
  children: ReactNode;
}) {
  const { connection } = useScreen();
  const [range, setRange] = useState<Range>('1h');
  const step = STEPS[range]!;
  // The machine only counts apart for services.
  const unit = source?.endsWith('.service') ? source : null;
  const { data, failed } = useAsk(
    `log graph ${unit} ${range} ${until}`,
    async () => {
      const to = until ?? Math.ceil(Date.now() / step) * step;
      const from = Math.floor((to - RANGES[range].span) / step) * step;
      return { from, to, minutes: await connection.logActivity({ from, to }, unit) };
    },
    { every: until === null ? 30_000 : 0 },
  );
  const counted = level === 'critical' ? 'error' : level === 'warning' ? 'warning or error' : 'line';
  const title =
    (level === 'critical' ? 'Errors' : level === 'warning' ? 'Warnings and errors' : 'Lines written') +
    (unit ? ` by ${clean(unit).replace(/\.service$/, '')}` : source ? ', all sources' : '');

  let graph: ReactNode = null;
  if (data) {
    const { from, to } = data;
    const bars = Array.from({ length: Math.round((to - from) / step) }, (_, i) => ({ time: from + i * step, value: 0, errors: 0 }));
    for (const minute of data.minutes) {
      const bar = bars[Math.floor((minute.time - from) / step)];
      if (!bar) continue;
      bar.value += level === 'critical' ? minute.errors : level === 'warning' ? minute.warnings + minute.errors : minute.lines;
      bar.errors += minute.errors;
    }
    const marks: Mark[] =
      level === 'critical'
        ? []
        : bars.filter((bar) => bar.errors).map(({ time, errors }) => ({ time, severity: 'critical', text: plural(errors, 'error') }));
    graph = (
      <RecordedGraph
        name={title}
        title={title}
        kind="bars"
        lasting={step}
        range={{ from, to }}
        lines={[{ points: bars.map(({ time, value }) => ({ time, average: value, peak: value })) }]}
        format={(value) => plural(Math.round(value), counted)}
        marks={marks}
        height={88}
        // The bar is shown whole, so its last minute.
        onPick={(time) => onPick(Math.floor(time / step) * step + step - 60_000)}
      />
    );
  }
  return (
    <div className="running-written">
      {graph ?? <p className="quiet">{failed ? `How much was written could not be read. ${failed}` : 'Counting the lines.'}</p>}
      <div className="running-bar">
        <Ranges value={range} onChange={setRange} />
        {children}
      </div>
    </div>
  );
}
