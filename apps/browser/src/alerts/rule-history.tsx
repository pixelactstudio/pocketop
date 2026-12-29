// How often a rule would have fired in the last week, counted from what the machine recorded, with
// the limit on the recorded values, where it can be moved.
import { firedParts, startsOf, targetOf, type Target } from '@pocketop/client/alerting.ts';
import { clean } from '@pocketop/client/check.ts';
import { same, testsOf } from '@pocketop/client/condition.ts';
import { pastAlerts } from '@pocketop/client/events.ts';
import { inSteps, MINUTE, tracksOf, wouldHaveFired } from '@pocketop/client/fired.ts';
import { periodMs, plural } from '@pocketop/client/format.ts';
import type { RuleForm } from '@pocketop/client/rules.ts';
import { nameOf, nowText, valueText } from '@pocketop/client/sentence.ts';
import { boundsOf, isLeast, isRoom, lately, nearestTrack, pointsOf, stateFirings, stepOf, thin, type Bounds } from '@pocketop/client/watching.ts';
import type { AlertRule, Metric, TimeRange } from '@pocketop/protocol';
import { type ReactNode, useMemo, useState } from 'react';

import { useScreen } from '../context.ts';
import { Band, RecordedGraph } from '../parts/graph.tsx';
import { Figure } from '../parts/stage.tsx';
import { Failed, Waiting } from '../parts/states.tsx';
import { useAsk, useWatch } from '../use.ts';
import { ALERT_EVENTS, said, useRecording } from './data.ts';

const DAY = 86_400_000;
const DAYS = 7;
/** More than a graph of this width can show apart. */
const DRAWN = 400;
const MOST_EVENTS = 4000;
/** The recorded values grow slowly against a week. */
const AGAIN = 5 * 60_000;

type Props = {
  form: RuleForm;
  /** Null for a new one. */
  rule: AlertRule | null;
  /** Without it, the limit is only shown. */
  onLimit?: (value: number) => void;
};

export function RuleHistory(props: Props) {
  const watched = targetOf(props.form);
  if (!watched) return null;
  if (startsOf(watched.what)) return <Starts {...props} watched={watched} />;
  if (watched.what.startsWith('process')) return <Processes rule={props.rule} />;
  return <Numbers {...props} watched={watched} />;
}

const times = (count: number, days: number) => `${count === 1 ? 'time' : 'times'} in ${plural(days, 'day')}`;

/** A number with what it counts, above the graph. */
function Said({ name, number, unit, below }: { name: string; number: string; unit?: string; below?: ReactNode }) {
  return (
    <div className="alerts-said">
      <h3>{name}</h3>
      <Figure number={number} unit={unit} />
      {below ? <p className="quiet">{below}</p> : null}
    </div>
  );
}

const Note = ({ children }: { children: ReactNode }) => <p className="quiet">{children}</p>;

function Fired({ range, fired, severity, label }: { range: TimeRange; fired: readonly { from: number; to: number | null }[]; severity: string; label: string }) {
  const parts = firedParts(fired, range).filter(({ state }) => state === 'failed');
  return (
    <div className="alerts-strip">
      <Band
        range={range}
        parts={severity === 'info' ? parts.map((part) => ({ ...part, state: 'running' as const })) : parts}
        bad={severity === 'critical' ? 'critical' : 'warning'}
        label={label}
      />
    </div>
  );
}

function Numbers({ form, rule, watched, onLimit }: Props & { watched: Target }) {
  const { connection } = useScreen();
  const { what, which, compare, limit } = watched;
  const condition = testsOf(form.when);
  const tests = condition && !condition.state ? condition.tests : null;
  const whats = (tests?.map((test) => test.what) ?? [what]).join();
  const metrics = [...new Set(whats.split(','))] as Metric[];

  const week = useAsk(
    `week ${metrics.join()}`,
    async () => {
      const range = lately(DAYS * DAY);
      return { range, series: await inSteps((query) => connection.history(query), metrics, range, MINUTE) };
    },
    { every: AGAIN },
  );
  const data = week.data;

  // The tracks do not depend on the limits, so that moving one only counts again.
  const of = [whats, which, form.except].join('\t');
  const tracks = useMemo(() => {
    if (!data) return [];
    const [names, which, except] = of.split('\t') as [string, string, string];
    const tests = names.split(',').map((what) => ({ what, compare: '>' as const, limit: 0 }));
    const left = except.split('\n').map((name) => name.trim());
    return tracksOf({ tests, which, state: null }, left.filter(Boolean), data.series);
  }, [data, of]);

  const least = isLeast(what) || compare.startsWith('<');
  const track = useMemo(() => nearestTrack(tracks, least), [tracks, least]);
  const all = useMemo(() => (track ? pointsOf(track) : []), [track]);
  const points = useMemo(
    () => thin(all, DRAWN, least).map(({ time, value }) => ({ time, average: value, peak: value })),
    [all, least],
  );

  // The scale stays while the limit is moved, and only grows when a typed number is outside.
  const [bounds, setBounds] = useState<(Bounds & { of: unknown }) | null>(null);
  if (all.length > 0 && (bounds?.of !== track || (limit !== null && (limit < bounds.bottom || limit > bounds.top)))) {
    setBounds({ of: track, ...boundsOf(what, all.map((point) => point.value), limit) });
  }

  if (!data) {
    return week.failed ? <Failed text={said(week.failed)} onRetry={week.reload} /> : <Waiting height={300} />;
  }
  if (!bounds || all.length === 0) return <Note>Nothing was recorded for this in the last 7 days.</Note>;

  const format = (value: number) => valueText(what, value, 'C');
  const days = Math.min(DAYS, Math.max(1, Math.ceil((data.range.to - all[0]!.time) / DAY)));
  const firings = tests ? wouldHaveFired(tracks, tests, periodMs(form.lasting) ?? 0) : [];
  const most = isRoom(what)
    ? `the fullest of ${tracks.length} disks`
    : what.endsWith('celsius')
      ? `the hottest of ${tracks.length}`
      : `the ${least ? 'lowest' : 'highest'} of ${tracks.length}`;
  const drawn = tracks.length > 1 ? `The graph shows ${clean(track!.name)}, ${most}.` : null;
  return (
    <>
      {limit === null ? (
        <Said
          name={nameOf(what)}
          number={nowText(what, all.reduce((sum, point) => sum + point.value, 0) / all.length, 'C')}
          unit={`on average in ${plural(days, 'day')}`}
          below={drawn}
        />
      ) : (
        <Said name="Would have fired" number={String(firings.length)} unit={times(firings.length, days)} below={drawn} />
      )}
      <RecordedGraph
        name={`${nameOf(what)} of the last ${plural(days, 'day')}`}
        range={data.range}
        lines={[{ points }]}
        format={format}
        top={bounds.top}
        bottom={bounds.bottom}
        limit={
          limit === null
            ? undefined
            : {
                value: limit,
                below: compare.startsWith('<'),
                severity: form.severity === 'critical' ? 'critical' : 'warning',
                onChange: onLimit,
                // What can be typed, or a key would not move it on a narrow scale.
                step: stepOf(what, bounds.top),
              }
        }
        marks={firings.map(({ from }) => ({ time: from, severity: form.severity, text: 'Would have fired' }))}
        height={220}
      />
      {onLimit && limit !== null && rule?.source !== 'file' ? (
        <Note>Drag the limit on the graph, or use the arrow keys on it.</Note>
      ) : null}
    </>
  );
}

/** A rule about a service or a container that failed or stopped, from the starts and stops. */
function Starts({ form, watched }: Props & { watched: Target }) {
  const { machine, connection, state } = useScreen();
  const recording = useRecording().data;
  const { what, which } = watched;
  const [kind, wanted] = what.split(' ') as ['service' | 'container', 'failed' | 'stopped'];
  useWatch(kind === 'service' ? { services: true } : { containers: true });
  const isRecorded = !recording || (recording.values.history && recording.values[`${kind}s`]);
  const asked = useAsk(
    `starts ${kind} ${isRecorded}`,
    async () => {
      const range = lately(DAYS * DAY);
      return { range, events: isRecorded ? await connection.events(range, MOST_EVENTS, [kind, 'agent']) : [] };
    },
    { every: AGAIN },
  );

  if (!isRecorded) {
    return (
      <Note>
        {clean(machine.name)} does not record when {kind}s start and stop, so it cannot say how often this rule would have
        fired. The rule works all the same.
      </Note>
    );
  }
  if (!asked.data) {
    return asked.failed ? <Failed text={said(asked.failed)} onRetry={asked.reload} /> : <Waiting height={140} />;
  }
  const { range, events } = asked.data;
  const runs = (name: string) => {
    if (kind === 'container') return state.live.containers.find((one) => one.name === name)?.running === false ? 'stopped' : 'running';
    const found = state.live.services.find((one) => same(one.name, name))?.state;
    return found === undefined || found === 'running' ? 'running' : found === 'failed' ? 'failed' : 'stopped';
  };
  const lasting = periodMs(form.lasting) ?? (wanted === 'stopped' ? MINUTE : 0);
  const except = form.except.split('\n').map((name) => name.trim());
  const firings = stateFirings(events, { state: what, which }, lasting, range, runs).filter(
    ({ name }) => !except.some((left) => left && same(left, name)),
  );
  return (
    <>
      <Said name="Would have fired" number={String(firings.length)} unit={times(firings.length, DAYS)} />
      <Fired range={range} fired={firings} severity={form.severity} label={`It would have fired ${firings.length} times`} />
    </>
  );
}

/** The history has no numbers for processes, so this says when the rule did fire. */
function Processes({ rule }: { rule: AlertRule | null }) {
  const { connection, state } = useScreen();
  const note = (
    <Note>The history has no numbers for processes, so it cannot say how often this rule would have fired. The rule works all the same.</Note>
  );
  const asked = useAsk(
    `fired ${rule?.settings.name ?? ''}`,
    async () => {
      const range = lately(DAYS * DAY);
      return { range, events: rule ? await connection.events(range, MOST_EVENTS, ALERT_EVENTS) : [] };
    },
    { every: AGAIN },
  );
  if (!rule || !asked.data) return note;
  const { range, events } = asked.data;
  const fired = pastAlerts(events, state.alerts).filter((one) => one.rule === rule.settings.name && (one.to ?? range.to) > range.from);
  return (
    <>
      <Said name="Fired" number={String(fired.length)} unit={times(fired.length, DAYS)} />
      <Fired range={range} fired={fired} severity={rule.settings.severity} label={`It fired ${fired.length} times`} />
      {note}
    </>
  );
}
