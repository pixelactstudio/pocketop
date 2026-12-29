// Health: every rule that is on against the values of now, what is nearest to its limit first.
import { View } from 'react-native';
import type { AlertRule } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { testsOf } from '@pocketop/client/condition.ts';
import { since } from '@pocketop/client/format.ts';
import { byArea, fine, health, relevant, type Nearness } from '@pocketop/client/health.ts';
import { watchedWords } from '@pocketop/client/measures.ts';
import { needsOf } from '@pocketop/client/readings.ts';
import { repeated, saidOf, severalText } from '@pocketop/client/said.ts';
import { limitText, nowText } from '@pocketop/client/sentence.ts';

import { useAlerts, useMachineState } from '@/machines';
import { useSettings } from '@/settings';
import { Stage } from '@/ui/fold';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage, OldMachine } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Headline } from '@/ui/stage';
import { useFrame, useWatch } from '@/ui/use-live';
import { BarRow } from '@/ui/values';
import { Says, Waiting } from '@/ui/waiting';

/** The limit stands at the same place in every row, with room for what is beyond it. */
const LIMIT = 0.8;

export default function Health() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const ruled = !frame.tooOldFor.includes('rules');
  const { data: rules, error, reload } = useAnswer(ruled ? `rules ${frame.edits}` : null, frame.status === 'online', () =>
    connection.rules(),
  );
  // Only what the rules compare, so processes only when a rule is about one.
  const needs = needsOf((rules ?? []).filter(({ on }) => on).map(({ settings }) => testsOf(settings.when)));
  useWatch(connection, needs);
  return (
    <MachinePage title="Health" state={frame} live>
      {!ruled ? (
        <OldMachine
          says="The version there cannot show its alert rules in this app. Everything else works as before."
          state={frame}
        />
      ) : rules && frame.live.time > 0 ? (
        <List rules={rules} />
      ) : error && !rules ? (
        <Says text={cleanText(error, 300)} onRetry={reload} />
      ) : (
        <Waiting state={frame} />
      )}
    </MachinePage>
  );
}

function List({ rules }: { rules: AlertRule[] }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const alerts = useAlerts(connection);
  const now = useNow();
  const { live } = state;
  const has = { battery: live.batteries.length > 0, gpu: live.gpus.length > 0, temperature: live.temperatures.length > 0 };
  const all = byArea(health(relevant(rules, has), live, alerts));
  const bad = all.filter(({ alert }) => alert !== null);
  const good = all.filter(({ alert }) => alert === null);
  const worst = bad[0]?.alert;
  const message = worst ? cleanText(worst.message, 200) : '';
  const alike = repeated(alerts.filter(({ rule }) => rule === worst?.rule)).length;
  const wrong = (alike > 1 && severalText(message, alike)) || saidOf(message).line;
  if (all.length === 0) return <Says text="No rule is on. Turn one on in the tab Alerts." />;
  return (
    <>
      <Stage>
        <Headline
          value={String(fine(all))}
          unit={`of ${all.length} fine`}
          below={worst ? `${wrong} ${since(worst.since, now)}` : 'Nothing is out of its limits'}
          old={state.status !== 'online'}
        />
      </Stage>
      <Sheet>
        {bad.length > 0 ? (
          <View>
            <SectionTitle title="Needs a look" />
            {bad.map((nearness) => (
              <Rule key={nearness.rule.settings.name} nearness={nearness} />
            ))}
          </View>
        ) : null}
        {good.length > 0 ? (
          <View>
            <SectionTitle title="Fine" note="nearest to its limit first" />
            {good.map((nearness) => (
              <Rule key={nearness.rule.settings.name} nearness={nearness} />
            ))}
          </View>
        ) : null}
      </Sheet>
    </>
  );
}

/** The value now of a rule that asks for a state, such as how many services have failed. */
function stateText(state: string | null, value: number | null): string {
  if (value === null) return '–';
  if (state === 'service failed') return String(value);
  return value ? 'stopped' : 'running';
}

function Rule({ nearness }: { nearness: Nearness }) {
  const open = useOpenPage();
  const { scale } = useSettings();
  const { rule, test, value, near, alert } = nearness;
  const { name, when } = rule.settings;
  const { title, which } = watchedWords(nearness);
  const limit = test && limitText(test, null, scale);
  const state = testsOf(when)?.state ?? null;
  return (
    <BarRow
      title={clean(title)}
      beside={[clean(which), limit].filter(Boolean).join(', ')}
      value={test ? (value === null ? '–' : nowText(test.what, value, scale)) : stateText(state, value)}
      share={near * LIMIT}
      mark={LIMIT}
      sign={alert ? (alert.severity === 'critical' ? 'critical' : 'warning') : undefined}
      onPress={() => open('rule', { name })}
    />
  );
}
