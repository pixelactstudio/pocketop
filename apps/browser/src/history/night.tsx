// The night watch: one machine on a black screen that stays on, to be read from across the room,
// with what happened since it was opened. Opened by "Live". Nothing on it flashes or moves by itself.
import { clean, cleanText } from '@pocketop/client/check.ts';
import { clock, share } from '@pocketop/client/format.ts';
import { saidOf } from '@pocketop/client/said.ts';
import { useNavigate } from '@tanstack/react-router';
import { useEffect, useRef, useState } from 'react';

import { useScreen } from '../context.ts';
import { LiveGraph } from '../live-graph.tsx';
import { Icon } from '../parts.tsx';
import { graphOf } from '../parts/live-data.ts';
import { useAnswer, useNow, useWatch } from '../use.ts';
import { worst } from '../words.ts';
import './history.css';

const MINUTE = 60_000;
const DAY = 1440 * MINUTE;

/** Keeps the screen on while this is there, where the browser can. */
function useAwake() {
  useEffect(() => {
    let lock: WakeLockSentinel | undefined;
    let isGone = false;
    // The browser lets go of it whenever the page is hidden.
    const ask = () => {
      if (document.visibilityState !== 'visible') return;
      navigator.wakeLock?.request('screen').then(
        (got) => (isGone ? void got.release() : (lock = got)),
        () => {},
      );
    };
    ask();
    document.addEventListener('visibilitychange', ask);
    return () => {
      isGone = true;
      document.removeEventListener('visibilitychange', ask);
      void lock?.release();
    };
  }, []);
}

export default function Night() {
  const { machine, connection, state, online, old } = useScreen();
  const navigate = useNavigate();
  const dialog = useRef<HTMLDialogElement>(null);
  const [opened] = useState(Date.now);
  const now = useNow(1000);
  useAwake();
  useWatch({ cpu: true });
  useEffect(() => {
    if (dialog.current?.open) return;
    dialog.current?.showModal();
    // Not the close button: a ring around it would glow all night.
    dialog.current?.focus();
  }, []);
  const events = useAnswer(
    `night ${machine.id}`,
    online,
    () => {
      // By the clock of the machine, which the times of its events are of.
      const from = opened + (connection.state.ahead ?? 0);
      return connection.events({ from, to: from + DAY }, 100);
    },
    MINUTE,
  );

  const { live, recent, alerts, ahead } = state;
  const alert = worst(alerts);
  const happened = events.data ?? [];
  // What stands at one place all night burns into some screens, so it goes a little each minute.
  const step = Math.floor(now / MINUTE) % 8;
  const moved = { transform: `translate(${(step < 4 ? step : 8 - step) * 3}px, ${step * 2}px)` };

  return (
    <dialog
      ref={dialog}
      tabIndex={-1}
      className={`history-night ${old ? 'is-old' : ''}`}
      aria-label={`Night watch of ${clean(machine.name)}`}
      onClose={() => void navigate({ to: '/machines/$id', params: { id: machine.id } })}
    >
      <button
        type="button"
        className="icon-button history-night-close"
        aria-label="Close the night watch"
        title="Close"
        onClick={() => dialog.current?.close()}
      >
        <Icon name="close" />
      </button>
      <div className="history-night-words" style={moved}>
        <p className="history-night-head">
          <span>{clean(machine.name)}</span>
          <span>{clock(now)}</span>
        </p>
        <p className="history-night-number">{live.cpu ? share(live.cpu.usage) : '–'}</p>
        <p className={`history-night-says ${old || !alert ? '' : alert.severity}`} role="status">
          {old ? (
            <>
              <Icon name="offline" />
              {live.time > 0 ? `Connection lost at ${clock(live.time - (ahead ?? 0))}` : 'Not connected'}
            </>
          ) : alert ? (
            <>
              <Icon name={alert.severity} />
              {saidOf(cleanText(alert.message, 200)).line}
            </>
          ) : (
            'CPU'
          )}
        </p>
        <div className="history-night-since">
          <h2>Since {clock(opened)}</h2>
          {events.data === undefined ? null : happened.length === 0 ? (
            <p>Nothing happened.</p>
          ) : (
            <ul>
              {happened.slice(0, 5).map((event, i) => (
                <li key={`${event.time} ${i}`} className={event.severity}>
                  <span>{clock(event.time - (ahead ?? 0))}</span>
                  <span>{cleanText(event.message, 200)}</span>
                </li>
              ))}
              {happened.length > 5 ? <li>and {happened.length - 5} more</li> : null}
            </ul>
          )}
        </div>
      </div>
      <div className="history-night-graph">
        <LiveGraph name="CPU" data={graphOf('cpu', live, recent)} />
      </div>
    </dialog>
  );
}
