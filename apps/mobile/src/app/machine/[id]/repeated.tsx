// One thing that kept coming back: how often in the last 7 days, when, and each time as a row.
import { useLocalSearchParams } from 'expo-router';
import { View } from 'react-native';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { pastAlerts } from '@pocketop/client/events.ts';
import { capital, saidOf, thingKey, timesText } from '@pocketop/client/said.ts';

import { ALERT_EVENTS } from '@/lib/notifications';
import { useAlerts } from '@/machines';
import { FiredStrip } from '@/ui/alert-stage';
import { TimeRows } from '@/ui/fired-list';
import { Stage } from '@/ui/fold';
import { useAnswer, useEntry } from '@/ui/machine';
import { StateWord } from '@/ui/notifications';
import { useNow } from '@/ui/now';
import { MachinePage } from '@/ui/page';
import { SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { useFrame } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

const DAY = 86_400_000;
const MOST_EVENTS = 1000;

export default function Repeated() {
  const { rule = '', subject = '' } = useLocalSearchParams<{ rule?: string; subject?: string }>();
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const alerts = useAlerts(connection);
  const now = useNow();
  const { data, error, reload } = useAnswer(`repeated ${alerts.map(({ since }) => since).join()}`, frame.status === 'online', () =>
    connection.events({ from: Date.now() - 14 * DAY, to: Date.now() }, MOST_EVENTS, ALERT_EVENTS),
  );
  const range = { from: now - 7 * DAY, to: now };
  const wanted = thingKey({ subject, message: '' });
  const all = pastAlerts(data ?? [], alerts).filter(
    (one) => one.rule === rule && thingKey(one) === wanted && (one.to === null || one.to > range.from),
  );
  const [last] = all;
  return (
    <MachinePage title={capital(clean(rule))} state={frame}>
      {last ? (
        <>
          <Stage>
            <StateWord
              state={last.to !== null ? 'ended' : last.severity === 'critical' ? 'failed' : last.severity}
              word={timesText(last.message, all.length)}
              second={`${saidOf(cleanText(last.message, 200)).thing}, in 7 days`}
            />
            <FiredStrip range={range} fired={all} severity={last.severity} word={null} axis="Week" keys={false} />
          </Stage>
          <Sheet>
            <View>
              <SectionTitle title="Each time" />
              <TimeRows alerts={all} />
            </View>
          </Sheet>
        </>
      ) : data || error ? (
        <Sheet style={{ flexGrow: 1 }}>
          {error ? <Says text={cleanText(error, 300)} onRetry={reload} /> : <Says text="This did not happen in the last 7 days." />}
        </Sheet>
      ) : (
        <Waiting state={frame} />
      )}
    </MachinePage>
  );
}
