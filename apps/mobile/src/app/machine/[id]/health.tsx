// Health: every rule that is on against the values of now, what is nearest to its limit first.
import { View } from 'react-native';
import type { AlertRule } from '@pocketop/protocol';

import { clean } from '@/lib/check';
import { testsOf } from '@/lib/condition';
import { since } from '@/lib/format';
import { fine, health, relevant, type Nearness } from '@/lib/health';
import { thingWords } from '@/lib/measures';
import { needsOf } from '@/lib/readings';
import { limitText, nowText } from '@/lib/sentence';
import { useAlerts, useMachineState } from '@/machines';
import { useSettings } from '@/settings';
import { Stage } from '@/ui/fold';
import { KeyLine } from '@/ui/graphs/frame';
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
  const { data: rules, error } = useAnswer(ruled ? `rules ${frame.edits}` : null, frame.status === 'online', () =>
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
        <Says text={error} />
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
  const all = health(relevant(rules, has), live, alerts);
  const firing = all.find(({ alert }) => alert !== null);
  if (all.length === 0) return <Says text="No rule is on. Turn one on in the tab Alerts." />;
  return (
    <>
      <Stage>
        <Headline
          value={String(fine(all))}
          unit={`of ${all.length} fine`}
          below={
            firing ? `${clean(firing.rule.settings.name)} fires ${since(firing.alert!.since, now)}` : 'Nothing fires'
          }
          old={state.status !== 'online'}
        />
      </Stage>
      <Sheet>
        <View>
          <SectionTitle title="Nearest to its limit first" />
          <KeyLine entries={[{ color: 'limit', name: 'Limit of the rule' }]} />
          {all.map((nearness) => (
            <Rule key={nearness.rule.settings.name} nearness={nearness} />
          ))}
        </View>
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
  const { name, when, lasting } = rule.settings;
  const state = testsOf(when)?.state ?? null;
  return (
    <BarRow
      title={clean(name)}
      value={test ? (value === null ? '–' : nowText(test.what, value, scale)) : stateText(state, value)}
      share={near * LIMIT}
      mark={LIMIT}
      sign={alert ? (alert.severity === 'critical' ? 'critical' : 'warning') : undefined}
      note={clean(thingWords(nearness))}
      note2={
        test
          ? limitText(test, lasting, scale)
          : // One failed service is one too many. Something stopped has no number.
            state === 'service failed'
            ? limitText({ what: '', compare: '>=', limit: 1 }, lasting, scale)
            : undefined
      }
      onPress={() => open('rule', { name })}
    />
  );
}
