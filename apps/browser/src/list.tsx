// Screen 1: all machines, their CPU on one time axis.
import { gaps, gapAt } from '@pocketop/client/events.ts';
import { clock, heat, midnight, plural, share, speedParts, uptime, weekday } from '@pocketop/client/format.ts';
import { clean } from '@pocketop/client/check.ts';
import { fullest, percent, sum } from '@pocketop/client/live.ts';
import { gapWords } from '@pocketop/client/measures.ts';
import { nearestToLimit } from '@pocketop/client/range.ts';
import { Link } from '@tanstack/react-router';
import { type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from 'react';

import { useShown } from './alerts/ignored.ts';
import { broken, nearest, paths, type Range, RANGES, snap, stepOf, ticks } from './graph.ts';
import { Icon, RingWithDot, SystemLine, Words } from './parts.tsx';
import { useScale } from './prefs.ts';
import type { Machine } from './session.ts';
import { useAnswer, useMachine, useNow, useStatus, useTitle, useWidth } from './use.ts';
import { waysTo, waysWords } from './ways.ts';
import { TROUBLE, troubleOf, troubleSaid, worst } from './words.ts';

const NEEDS = { cpu: true, memory: true, disks: true, networks: true, temperatures: true };

/** A time of an axis: the hour, or the weekday where the axis holds days. */
const timeWords = (range: Range, time: number) => (range === '7d' ? weekday(time) : clock(time));
const chosenWords = (range: Range, time: number) =>
  range === '7d' ? `${weekday(time)}, ${clock(time)}` : clock(time);

type Shared = { range: Range; now: number; time: number | null; width: number };

function Row({ machine, hidden, range, now, time, width }: Shared & { machine: Machine; hidden: boolean }) {
  const scale = useScale();
  const { connection, state } = useMachine(machine.id, NEEDS);
  const online = state.status === 'online';
  const trouble = troubleOf(state);
  const { live } = state;
  const { span, every } = RANGES[range];
  const step = stepOf(range);
  const status = useStatus(connection, online);
  const history = useAnswer(
    `history ${range}`,
    online,
    async () => {
      const found = await connection.history({
        range: { from: Date.now() - span, to: Date.now() },
        points: RANGES[range].points,
        metrics: ['cpu.used_percent'],
      });
      return (found[0]?.points ?? []).map(({ time, average }) => ({ time, value: average }));
    },
    every,
  );
  const events = useAnswer(
    `events ${range}`,
    online,
    () => connection.events({ from: Date.now() - span, to: Date.now() }, 500, ['agent']),
    every,
  );

  const points = history.data ?? [];
  const holes = gaps(events.data ?? [], points.map(({ time, value }) => ({ time, average: value, peak: value })));
  const from = now - span;
  const x = (at: number) => Math.min(1, Math.max(0, (at - from) / span));
  const { line, area } = paths(
    broken(points, step).map(({ time, value }) => [x(time) * 1000, value === null ? null : 99 - value * 0.98]),
    100,
  );
  const hover = time === null ? null : (nearest(points, time, step)?.value ?? null);
  const gap = time === null ? null : gapAt(holes, time);
  const hoverWord = hover !== null ? share(hover) : gap ? gapWords(gap, now).label : 'No data';

  const alerts = useShown(machine.id, state.alerts);
  const alert = online ? worst(alerts)?.severity : undefined;
  const isOld = trouble !== null;
  const memory = live.memory && share(percent(live.memory.used, live.memory.total));
  const disk = fullest(live);
  const physical = live.networks.filter((one) => one.physical);
  const [down, up] = [sum(physical, (one) => one.downRate), sum(physical, (one) => one.upRate)].map(speedParts);
  const sensor = nearestToLimit(live.temperatures, [])[0];
  const hasValues = live.memory !== null;
  const seen = live.time ? `, seen ${clock(live.time)}` : '';
  const gone = trouble && (trouble === 'connecting' ? (hasValues ? null : 'Connecting') : TROUBLE[trouble].short + seen);
  const diskName = disk && clean(disk.mount);
  const ways = waysWords(waysTo(machine, state));

  const label = [
    machine.name,
    gone,
    alert && `${alert} alert`,
    !isOld && live.cpu && `CPU ${share(live.cpu.usage)}`,
    status && `${status.system} ${status.kernel ?? ''}`,
    !isOld && memory && `memory ${memory}`,
    !isOld && disk && `${diskName} ${share(disk.percent)} full`,
    !isOld && physical.length > 0 && `${down!.number} ${down!.unit} down, ${up!.number} ${up!.unit} up`,
    !isOld && sensor && heat(sensor.celsius, scale),
    !isOld && hasValues && `up ${uptime(live.uptimeSecs)}`,
    ways && `connected over ${ways}`,
  ];

  return (
    <Link
      to="/machines/$id"
      params={{ id: machine.id }}
      className={`row ${isOld && hasValues ? 'offline' : ''}`}
      hidden={hidden}
      aria-label={label.filter(Boolean).join(', ')}
      aria-describedby="keys-hint"
      data-name={machine.name}
      draggable={false}
    >
      <span className="who">
        <RingWithDot value={!isOld && live.cpu ? live.cpu.usage : null} alert={alert} big />
        <span className="names">
          <span className="name">{clean(machine.name)}</span>
          {status ? <SystemLine system={clean(status.system)} kernel={status.kernel && clean(status.kernel)} /> : null}
          {ways ? (
            <span className="ways" title="How this page reaches it">
              {ways}
            </span>
          ) : null}
        </span>
      </span>
      <span className="graph">
        <span className="gridlines">
          {ticks(range, now, width).map((tick) => (
            <i key={tick.time} style={{ left: `${tick.share * 100}%` }} />
          ))}
        </span>
        <span className="base" />
        <span className="plot-slot">
          <svg className={`plot ${isOld ? 'old' : ''}`} viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true">
            {isOld ? null : <path className="area" d={area} />}
            <path className="line" d={line} />
          </svg>
        </span>
        <span className={`signs ${time !== null && hover === null ? 'dim' : ''}`}>
          {history.failed ? (
            <span className="gap said" style={{ left: '50%' }}>
              {history.failed}
            </span>
          ) : (
            holes
              .filter((one) => ((Math.min(now, one.to) - Math.max(from, one.from)) / span) * width > 110)
              .map((one) => (
                <span
                  key={one.from}
                  className="gap"
                  style={{ left: `${((x(one.from) + x(one.to)) / 2) * 100}%` }}
                >
                  <Icon name={one.why === 'asleep' ? 'asleep' : 'offline'} size={14} />
                  {gapWords(one, now).label}
                </span>
              ))
          )}
        </span>
        {time !== null && width > 0 ? (
          <span className={`cross ${x(time) > 0.9 ? 'flip' : ''}`} style={{ left: `${x(time) * 100}%` }}>
            {hover !== null ? <i style={{ '--v': hover / 100 } as React.CSSProperties} /> : null}
            <em />
            <b className={hover === null ? 'none' : ''}>{hoverWord}</b>
          </span>
        ) : null}
      </span>
      {trouble === 'asking' ? (
        <span className="vals gone machines-asks">
          <Icon name="security" size={16} />
          {TROUBLE.asking.short}
          {/* The whole row leads to the question. */}
          <span className="button primary">Answer</span>
        </span>
      ) : gone ? (
        <span className="vals gone">{gone}</span>
      ) : (
        <span className="vals">
          <span className="v mem">
            <span className="k">Memory</span>
            <b>{memory ?? '–'}</b>
          </span>
          <span className="v disk">
            {disk ? (
              <>
                <span className="k2">
                  {disk.mount === '/' ? (
                    <>
                      <span className="k">Disk</span> /
                    </>
                  ) : (
                    diskName
                  )}
                </span>
                <b>{share(disk.percent)}</b>
              </>
            ) : (
              <span className="dash">–</span>
            )}
          </span>
          <span className="v net">
            {physical.length > 0 ? (
              <>
                <span>
                  <b>
                    {down!.number} {down!.unit}
                  </b>{' '}
                  down
                </span>
                <span>
                  {up!.number} {up!.unit} up
                </span>
              </>
            ) : (
              <span className="dash">–</span>
            )}
          </span>
          <span className="v heat">
            {sensor ? (
              <b>{heat(sensor.celsius, scale)}</b>
            ) : (
              <span className="dash" title="No sensor">
                –
              </span>
            )}
          </span>
          <span className="v since">
            <span className="k">Up</span>
            <span>{hasValues ? uptime(live.uptimeSecs) : '–'}</span>
          </span>
        </span>
      )}
    </Link>
  );
}

export function List({ machines, search }: { machines: Machine[]; search: string }) {
  useTitle('Machines');
  const [range, setRange] = useState<Range>('24h');
  const [time, setTime] = useState<number | null>(null);
  const [readout, setReadout] = useState('');
  const isByKeys = useRef(false);
  const now = useNow(10_000);
  const [axis, width] = useWidth<HTMLSpanElement>();
  const rows = useRef<HTMLDivElement>(null);
  // Only what keeps this computer from being live: that holds for the whole page. Another machine
  // says it in its row, so that one that sleeps does not stand above the list all day.
  const own = troubleOf(useMachine('this', NEEDS).state);
  // With this computer hidden, only what stops the whole page.
  const isOfPage = machines.some(({ id }) => id === 'this') || own === 'stopped' || own === 'login';
  const said = own && own !== 'connecting' && isOfPage ? troubleSaid(own, null) : null;
  const { span, words } = RANGES[range];
  const step = stepOf(range);
  const shared = { range, now, time: time === null ? null : Math.max(now - span, Math.min(time, now)), width };
  const shown = (name: string) => name.toLowerCase().includes(search);
  const pill = shared.time === null ? 0 : (shared.time - (now - span)) / span;

  useEffect(() => {
    if (time === null || !isByKeys.current) return;
    isByKeys.current = false;
    const said = [...rows.current!.querySelectorAll<HTMLElement>('.row:not([hidden])')].map(
      (row) => `${row.dataset.name} ${row.querySelector('.cross b')?.textContent?.toLowerCase()}`,
    );
    setReadout(`${chosenWords(range, time)}. ${said.join(', ')}.`);
  }, [time, range]);

  /** The box of the graph, which all rows share. */
  const graphBox = () => rows.current!.querySelector('.row:not([hidden]) .graph')?.getBoundingClientRect();

  function follow(event: PointerEvent) {
    const box = graphBox();
    if (!width || !box) return;
    const isInside = event.clientX >= box.left - 2 && event.clientX <= box.right + 2;
    setTime(isInside ? snap((event.clientX - box.left) / box.width, now, span, step) : null);
  }

  function key(event: KeyboardEvent<HTMLDivElement>) {
    const all = [...event.currentTarget.querySelectorAll<HTMLElement>('.row:not([hidden])')];
    const row = (event.target as HTMLElement).closest<HTMLElement>('.row');
    if (!row) return;
    if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
      event.preventDefault();
      all[all.indexOf(row) + (event.key === 'ArrowUp' ? -1 : 1)]?.focus();
      return;
    }
    if (!width) return;
    const by = (event.shiftKey ? 10 : 1) * step;
    const at = time ?? now;
    const next = { ArrowLeft: at - by, ArrowRight: at + by, Home: now - span, End: now, Escape: null }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    isByKeys.current = true;
    setTime(next === null ? null : snap((next - (now - span)) / span, now, span, step));
  }

  if (machines.length === 0) {
    return (
      <div className="list">
        <div className="list-head">
          <h1>No machines yet</h1>
        </div>
        <div className="sheet">
          <div className="add-first">
            <p>This page shows none. Add one, or this computer again.</p>
            <Link to="/add" className="button primary">
              Add a machine
            </Link>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="list">
      <div className="list-head">
        <h1>{plural(machines.length, 'machine')}</h1>
        <span className="caption quiet">CPU, {words}</span>
        {machines.length > 1 ? (
          <Link to="/all" className="button">
            Compare
          </Link>
        ) : null}
        <Link to="/share" className="button share" aria-label="Show on another device">
          <Icon name="scan" size={18} />
          <span>Show on another device</span>
        </Link>
        <div className="segment" role="group" aria-label="Time shown">
          {(['1h', '24h', '7d'] as const).map((one) => (
            <button
              key={one}
              aria-pressed={one === range}
              onClick={() => {
                setRange(one);
                setTime(null);
              }}
            >
              {RANGES[one].button}
            </button>
          ))}
        </div>
      </div>
      <div className="sheet">
        {said ? (
          <p className="notice" role="status">
            <b>{said.title}.</b> <Words text={said.help} />
          </p>
        ) : null}
        <div className="cols" aria-hidden="true">
          <span>Machine</span>
          <span className="graph-head">
            <span>CPU, {words}</span>
            <span className="faint">0 to 100%</span>
          </span>
          <span className="r">Memory</span>
          <span className="r">Fullest disk</span>
          <span className="r">Network</span>
          <span className="r">Heat</span>
          <span className="r">Up for</span>
        </div>
        <div
          className="rows"
          ref={rows}
          onPointerMove={follow}
          // A finger on a graph reads it; a tap beside the graphs opens the machine.
          onPointerDown={(event) => event.pointerType !== 'mouse' && (event.target as Element).closest('.graph') && follow(event)}
          onPointerLeave={(event) => event.pointerType === 'mouse' && setTime(null)}
          onClickCapture={(event) => {
            const { pointerType } = event.nativeEvent as globalThis.PointerEvent;
            if (pointerType === 'touch' && width && (event.target as Element).closest('.graph')) event.preventDefault();
          }}
          onKeyDown={key}
          onBlur={(event) => {
            if (!event.currentTarget.contains(event.relatedTarget) && !event.currentTarget.matches(':hover')) setTime(null);
          }}
        >
          {machines.map((machine) => (
            <Row key={machine.id} machine={machine} hidden={!shown(machine.name)} {...shared} />
          ))}
        </div>
        {machines.some(({ name }) => shown(name)) ? null : <p className="nothing quiet">No machine with that name</p>}
        <div className="axis" aria-hidden="true">
          <span />
          <span className="axis-in" ref={axis}>
            <span className="ticks">
              {ticks(range, now, width).map((tick) => (
                <span
                  key={tick.time}
                  // A time that the pill would cover, even in part, steps aside.
                  style={{
                    left: `${tick.share * 100}%`,
                    visibility: shared.time !== null && Math.abs(tick.share - pill) * width < 70 ? 'hidden' : undefined,
                  }}
                >
                  {timeWords(range, range === '7d' ? midnight(tick.time) : tick.time)}
                </span>
              ))}
              <span className="last" style={{ visibility: shared.time !== null && (1 - pill) * width < 70 ? 'hidden' : undefined }}>
                Now
              </span>
            </span>
            {shared.time !== null ? (
              <span className="pill" style={{ left: `clamp(44px, ${pill * 100}%, 100% - 44px)` }}>
                {chosenWords(range, shared.time)}
              </span>
            ) : null}
          </span>
        </div>
        {machines.length === 1 ? (
          <div className="add-first">
            <h2>Add another machine</h2>
            <p className="quiet">Pocketop finds those in your Tailscale and your SSH config, or takes a pairing link.</p>
            <Link to="/add" className="button">
              Add a machine
            </Link>
          </div>
        ) : null}
        <p id="keys-hint" className="sr">
          Left and right arrow keys move a time line through all machines.
        </p>
        <p className="sr" aria-live="polite">
          {readout}
        </p>
      </div>
    </div>
  );
}
