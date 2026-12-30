// The stage of the page of a rule: how often it would have fired in the last days, counted from what
// the machine recorded, with the limit on the recorded values, which a finger can move.
import { useMemo, useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { AlertRule, Metric } from '@pocketop/protocol';
import { SOURCES, startsOf, targetOf, type Target } from '@pocketop/client/alerting.ts';
import { clean } from '@pocketop/client/check.ts';
import { same, testsOf } from '@pocketop/client/condition.ts';
import type { State } from '@pocketop/client/connection.ts';
import { pastAlerts } from '@pocketop/client/events.ts';
import { inSteps, MINUTE, tracksOf, wouldHaveFired } from '@pocketop/client/fired.ts';
import { periodMs, plural, when } from '@pocketop/client/format.ts';
import { ticksOf } from '@pocketop/client/measures.ts';
import type { RuleForm } from '@pocketop/client/rules.ts';
import { nameOf, nowText, valueText } from '@pocketop/client/sentence.ts';
import {
  boundsOf,
  isLeast,
  isRoom,
  lately,
  nearestTrack,
  pointsOf,
  stateFirings,
  stepOf,
  thin,
  type Bounds,
} from '@pocketop/client/watching.ts';

import { ALERT_EVENTS } from '../lib/notifications.ts';
import { useAlerts, useMachineState } from '../machines.ts';
import { useSettings } from '../settings.ts';
import { FiredStrip } from './alert-stage.tsx';
import { LimitGraph } from './graphs/limit.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { StateWord } from './notifications.tsx';
import { useNow } from './now.ts';
import { Headline } from './stage.tsx';
import { usePick, useWatch } from './use-live.ts';

const DAY = 86_400_000;
const DAYS = 7;
/** More than a graph of this width can show apart. */
const DRAWN = 400;
const MOST_EVENTS = 4000;

/** Whether the machine records when what this rule watches starts and stops. */
export function useRecorded(form: RuleForm, state: State): boolean {
  const { connection } = useEntry();
  const kind = startsOf(targetOf(form)?.what);
  const { data } = useAnswer(
    kind && !state.tooOldFor.includes('recording') ? 'recording' : null,
    state.status === 'online',
    () => connection.recording(),
  );
  return !kind || !data || (data.values.history && data.values[kind]);
}

type Props = {
  form: RuleForm;
  /** Null for a new one. */
  rule: AlertRule | null;
  recorded: boolean;
  /** Without it, the limit is only shown. */
  onLimit?: (value: number) => void;
  /** While a finger is on the limit. */
  onHold?: (held: boolean) => void;
};

export function RuleStage(props: Props) {
  const watched = targetOf(props.form);
  if (!watched) return null;
  if (startsOf(watched.what)) return <Starts {...props} watched={watched} />;
  // A graph of what is only true or not shows nothing.
  if (watched.what.startsWith('process') || watched.what === 'disk.failing') return props.rule ? <Fired rule={props.rule} /> : null;
  return <Numbers {...props} watched={watched} />;
}

/** `Your own rule, fires since 05:20`. */
function useSaid(rule: AlertRule | null): string | undefined {
  const { connection } = useEntry();
  const now = useNow();
  const alerts = useAlerts(connection);
  if (!rule) return undefined;
  const alert = alerts.find((alert) => alert.rule === rule.settings.name);
  return [SOURCES[rule.source] ?? clean(rule.source), alert && `fires since ${when(alert.since, now)}`, !rule.on && 'off']
    .filter(Boolean)
    .join(', ');
}

const times = (count: number, days: number) => `${count === 1 ? 'time' : 'times'} in ${plural(days, 'day')}`;

function Numbers({ form, rule, watched, onLimit, onHold }: Props & { watched: Target }) {
  const { connection } = useEntry();
  const { scale } = useSettings();
  const now = useNow();
  const online = usePick(connection, ({ status }) => status === 'online');
  const said = useSaid(rule);
  const { what, which, compare, limit } = watched;
  const condition = testsOf(form.when);
  const tests = condition && !condition.state ? condition.tests : null;
  const whats = (tests?.map((test) => test.what) ?? [what]).join();
  const metrics = [...new Set(whats.split(','))] as Metric[];

  const week = useAnswer(`week ${metrics.join()} ${Math.floor(now / 300_000)}`, online, async () => {
    const range = lately(DAYS * DAY);
    const series = await inSteps((query) => connection.history(query), metrics, range, MINUTE);
    return { of: metrics.join(), range, series };
  });
  const data = week.data?.of === metrics.join() ? week.data : null;

  // The tracks do not depend on the limits, so that a finger only counts again.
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
  const points = useMemo(() => thin(all, DRAWN, least), [all, least]);

  // The scale stays while a finger moves the limit, and only grows when a typed number is outside.
  const [bounds, setBounds] = useState<(Bounds & { of: unknown }) | null>(null);
  if (all.length > 0 && (bounds?.of !== track || (limit !== null && (limit < bounds.bottom || limit > bounds.top)))) {
    setBounds({ of: track, ...boundsOf(what, all.map((point) => point.value), limit) });
  }

  const format = (value: number) => valueText(what, value, scale);
  const name = limit === null ? nameOf(what) : 'Would have fired';

  if (!data || !bounds || all.length === 0) {
    const nothing = data && all.length === 0;
    return (
      <View>
        <Headline
          name={name}
          value="–"
          below={
            nothing ? 'Nothing was recorded for this.' : week.error ? clean(week.error) : 'Reading the last 7 days…'
          }
        />
        <View style={styles.wait} />
      </View>
    );
  }

  const days = Math.min(DAYS, Math.max(1, Math.ceil((data.range.to - all[0]!.time) / DAY)));
  const firings = tests ? wouldHaveFired(tracks, tests, periodMs(form.lasting) ?? 0) : [];
  const most = isRoom(what)
    ? `the fullest of ${tracks.length} disks`
    : what.endsWith('celsius')
      ? `the hottest of ${tracks.length}`
      : `the ${least ? 'lowest' : 'highest'} of ${tracks.length}`;
  return (
    <View>
      {limit === null ? (
        <Headline
          name={name}
          value={nowText(what, all.reduce((sum, point) => sum + point.value, 0) / all.length, scale)}
          unit={`on average in ${plural(days, 'day')}`}
        />
      ) : (
        <Headline
          name={name}
          value={String(firings.length)}
          unit={times(firings.length, days)}
          below={rule?.source === 'file' && tracks.length > 1 ? `${clean(track!.name)}, ${most}` : said}
        />
      )}
      <LimitGraph
        range={data.range}
        points={points}
        top={bounds.top}
        bottom={bounds.bottom}
        limit={limit}
        step={stepOf(what, bounds.top)}
        below={compare.startsWith('<')}
        format={format}
        onLimit={onLimit}
        onHold={onHold}
        fired={firings}
        scale={{ upper: format(bounds.top), lower: bounds.bottom ? format(bounds.bottom) : undefined }}
        {...ticksOf('Week', data.range)}
        label={`${nameOf(what)} of the last ${plural(days, 'day')}`}
      />
    </View>
  );
}

const SERVICES = { services: true };
const CONTAINERS = { containers: true };

/** A rule about a service or a container that failed or stopped, from the starts and stops. */
function Starts({ form, rule, recorded, watched }: Props & { watched: Target }) {
  const { connection } = useEntry();
  const now = useNow();
  const said = useSaid(rule);
  const { what, which } = watched;
  const [kind, wanted] = what.split(' ') as ['service' | 'container', 'failed' | 'stopped'];
  useWatch(connection, kind === 'service' ? SERVICES : CONTAINERS);
  const { status, live } = useMachineState(connection);
  const { data, error } = useAnswer(
    recorded ? `starts ${kind} ${Math.floor(now / 300_000)}` : null,
    status === 'online',
    async () => {
      const range = lately(DAYS * DAY);
      return { range, events: await connection.events(range, MOST_EVENTS, [kind, 'agent']) };
    },
  );

  const service = (name: string) => live.services.find((one) => same(one.name, name));
  const container = (name: string) => live.containers.find((one) => one.name === name);
  const runs = (name: string) => {
    if (kind === 'container') return container(name)?.running === false ? 'stopped' : 'running';
    const state = service(name)?.state;
    return state === undefined || state === 'running' ? 'running' : state === 'failed' ? 'failed' : 'stopped';
  };
  const word = wanted === 'failed' ? 'Failed' : 'Stopped';

  if (!recorded) {
    // What it does now is all there is to say.
    const known = kind === 'container' ? container(which) : service(which);
    if (!which || !known) return null;
    const running = runs(which) === 'running';
    const status = running ? clean(container(which)?.status ?? '') : '';
    return (
      <StateWord
        state={running ? 'fine' : 'warning'}
        word={running ? 'Running' : word}
        second={[
          `${kind === 'service' ? 'Service' : 'Container'} ${clean(which)}`,
          status.charAt(0).toLowerCase() + status.slice(1),
        ]
          .filter(Boolean)
          .join(', ')}
      />
    );
  }
  if (!data) {
    return (
      <Headline name="Would have fired" value="–" below={error ? clean(error) : 'Reading the last 7 days…'} />
    );
  }
  const lasting = periodMs(form.lasting) ?? (wanted === 'stopped' ? MINUTE : 0);
  const except = form.except.split('\n').map((name) => name.trim());
  const firings = stateFirings(data.events, { state: what, which }, lasting, data.range, runs).filter(
    ({ name }) => !except.some((left) => left && same(left, name)),
  );
  return (
    <View>
      <Headline name="Would have fired" value={String(firings.length)} unit={times(firings.length, DAYS)} below={said} />
      <FiredStrip range={data.range} fired={firings} severity={form.severity} word={word} />
    </View>
  );
}

/** The history has no numbers for processes, so this says when the rule did fire. */
function Fired({ rule }: { rule: AlertRule }) {
  const { connection } = useEntry();
  const now = useNow();
  const said = useSaid(rule);
  const alerts = useAlerts(connection);
  const online = usePick(connection, ({ status }) => status === 'online');
  const { data } = useAnswer(`fired ${Math.floor(now / 300_000)}`, online, async () => {
    const range = lately(DAYS * DAY);
    return { range, events: await connection.events(range, MOST_EVENTS, ALERT_EVENTS) };
  });
  if (!data) return <Headline name="Fired" value="–" below="Reading the last 7 days…" />;
  const fired = pastAlerts(data.events, alerts).filter(
    (one) => one.rule === rule.settings.name && (one.to ?? now) > data.range.from,
  );
  return (
    <View>
      <Headline name="Fired" value={String(fired.length)} unit={times(fired.length, DAYS)} below={said} />
      <FiredStrip range={data.range} fired={fired} severity={rule.settings.severity} word={null} />
    </View>
  );
}

const styles = StyleSheet.create({
  // As high as the graph, so that nothing jumps when it arrives.
  wait: { height: 220 },
});
