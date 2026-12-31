// One disk: how full it is against the limit of its rule, what is read and written, what its drive
// says about itself, and how it filled up over time.
import { aboutDisk } from '@pocketop/client/alert-me.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { gaps } from '@pocketop/client/events.ts';
import { partOf, share, since, size, speed } from '@pocketop/client/format.ts';
import { curve, percent, type Live } from '@pocketop/client/live.ts';
import { diskLimit, healthFacts } from '@pocketop/client/measures.ts';
import { summary } from '@pocketop/client/range.ts';
import { saidOf } from '@pocketop/client/said.ts';
import { niceTop } from '@pocketop/client/series.ts';
import { presentText } from '@pocketop/client/watching.ts';
import { Link, useParams } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { RANGES, type Range, timeWords } from '../graph.ts';
import { LiveGraph } from '../live-graph.tsx';
import { Icon } from '../parts.tsx';
import { DetailHead } from '../parts/detail.tsx';
import { RecordedGraph } from '../parts/graph.tsx';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Nothing, NotYet, useCame } from '../parts/states.tsx';
import { Figures } from '../parts/stage.tsx';
import { useScale } from '../prefs.ts';
import { AlertMe } from '../running/shared.tsx';
import { useAsk, useWatch } from '../use.ts';
import { worstAbout } from '../words.ts';
import { Recorded } from './shared.tsx';

const NEEDS = { disks: true };

/** What the first value of the graph is called. */
const AGO: Record<Range, string> = {
  '1h': 'An hour ago',
  '24h': 'A day ago',
  '7d': 'A week ago',
  '30d': 'A month ago',
  '1y': 'A year ago',
};

export default function Disk() {
  const scale = useScale();
  const { connection, state, gone, now, machine } = useScreen();
  const { mount = '' } = useParams({ strict: false });
  useWatch(NEEDS);
  const came = useCame('disks');
  const { live, alerts, tooOldFor } = state;
  const rules = useAsk('rules', () => (tooOldFor.includes('rules') ? Promise.resolve([]) : connection.rules()), {
    version: state.edits,
  }).data;
  const limit = rules ? diskLimit(rules, mount) : null;
  const disk = live.disks.find((one) => one.mount === mount);
  const alert = worstAbout(alerts, mount) ?? alerts.find((one) => one.subject === mount);
  const used = disk ? percent(disk.used, disk.total) : 0;

  return (
    <>
      <DetailHead title={clean(mount)} second={disk ? partOf(disk.used, disk.total) : undefined} />
      {alert && !gone ? (
        <Link
          to="/machines/$id/alerts"
          params={{ id: machine.id }}
          search={{ rule: alert.rule, subject: alert.subject, since: alert.since }}
          className={`alert-line details-alert ${alert.severity}`}
        >
          <Icon name={alert.severity} />
          <span className="said">
            {saidOf(cleanText(presentText(alert, rules?.find((rule) => rule.settings.name === alert.rule), live, scale), 200)).line}
          </span>
          <span className="since quiet">{since(alert.since, now)}</span>
        </Link>
      ) : null}
      {disk ? null : came ? <Nothing>This disk is not there now.</Nothing> : <NotYet />}
      {disk ? (
        <>
          <Figures
            figures={[
              { name: 'Full', value: share(used) },
              { name: 'Free', value: size(Math.max(0, disk.total - disk.used)) },
              ...(disk.inodesUsedPercent != null ? [{ name: 'Inodes used', value: share(disk.inodesUsedPercent) }] : []),
            ]}
          />
          <div
            className={`details-full ${alert?.severity ?? ''}`}
            role="img"
            aria-label={`${share(used)} full${limit ? `, the limit of the rule is ${share(limit.percent)}` : ''}`}
          >
            <i style={{ width: `${Math.min(100, used)}%` }} />
            {limit ? <b style={{ left: `${Math.min(100, limit.percent)}%` }} /> : null}
          </div>
          {gone ? null : <Now mount={mount} disk={disk} />}
          <Section title="Health" aside={disk.health ? <span className="quiet">{disk.health.drives.map(clean).join(', ')}</span> : null}>
            <Facts rows={healthFacts(disk.health, state.level).map(({ name, value, second }) => [name, second ? `${value}. ${second}` : value])} />
          </Section>
          <AlertMe wishes={aboutDisk(mount, used)} />
        </>
      ) : null}
      <Recorded
        metrics={['disk.used_percent']}
        by="disk"
        initial="1y"
        draw={({ series, events, range }, shown) => {
          const points = series.find(({ label }) => label === mount)?.points ?? [];
          const first = points[0];
          const all = summary(points);
          const span = range.to - range.from;
          return {
            figures:
              first && all
                ? [
                    {
                      // The records can begin well after the time shown does.
                      name: first.time - range.from < (2 * span) / RANGES[shown].points ? AGO[shown] : `At first, ${timeWords(first.time, span)}`,
                      value: share(first.average),
                    },
                    { name: 'Highest', value: share(all.peak) },
                  ]
                : [],
            main: points,
            graphs: (
              <RecordedGraph
                name="How full"
                lines={[{ points }]}
                format={share}
                top={100}
                gaps={gaps(events, points)}
                limit={limit ? { value: limit.percent, label: `${clean(limit.name)}, ${share(limit.percent)}` } : undefined}
              />
            ),
          };
        }}
      />
    </>
  );
}

/** What is read and written of this disk in the last minute. */
function Now({ mount, disk }: { mount: string; disk: Live['disks'][number] }) {
  const { state } = useScreen();
  const read = curve(state.recent, 'disks', (then) => then.disks.find((one) => one.mount === mount)?.readRate);
  const written = curve(state.recent, 'disks', (then) => then.disks.find((one) => one.mount === mount)?.writeRate);
  const top = niceTop(Math.max(10 * 1024, ...read.map(({ value }) => value), ...written.map(({ value }) => value)), 1024);
  const scale = (rate: number) => speed(rate).replace('.0 ', ' ');
  return (
    <Section title="Read and written now" aside={disk.busy != null ? <span className="quiet">{share(disk.busy)} busy</span> : null}>
      <ul className="details-keys">
        <li>
          <i className="details-first" />
          {speed(disk.readRate)} read
        </li>
        <li>
          <i className="details-second" />
          {speed(disk.writeRate)} written
        </li>
      </ul>
      <div className="details-live">
        <LiveGraph
          name={`Reading and writing of ${clean(mount)}`}
          data={{
            samples: read.map(({ time, value }, i) => ({ time, values: [value, written[i]?.value ?? 0] })),
            top,
            words: ([a = 0, b = 0]) => [`${speed(a)} read`, `${speed(b)} written`],
            scale: [scale(top), scale(top / 2)],
          }}
        />
      </div>
    </Section>
  );
}
