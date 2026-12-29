// Who gets a message about the alerts of a machine, and whether that works.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { ReceiverInfo } from '@pocketop/protocol';
import { rulesTo } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import type { State } from '@pocketop/client/connection.ts';
import { plural } from '@pocketop/client/format.ts';
import { kindLabel } from '@pocketop/client/receivers.ts';

import { tellsNow } from '@/lib/messages';
import { useSettings } from '@/settings';
import { ReceiverRow } from '@/ui/alerts';
import { IconButton } from '@/ui/button';
import { useAnswer, useEntry } from '@/ui/machine';
import { MachinePage, MayNot, OLD_RULES, OldMachine } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { ReceiverKinds } from '@/ui/receiver-kinds';
import { SectionTitle, WaitingRow } from '@/ui/rows';
import { SheetList } from '@/ui/sheet-list';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useBack } from '@/ui/use-back';
import { useFrame } from '@/ui/use-live';
import { Says } from '@/ui/waiting';
import phone from '../../../../modules/pocketop-phone';

export default function Receivers() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  if (frame.old) {
    return (
      <MachinePage title="Receivers" state={frame}>
        <OldMachine says={OLD_RULES} state={frame} />
      </MachinePage>
    );
  }
  return <List state={frame} />;
}

type Item = { receiver: ReceiverInfo } | { end: true };

function List({ state }: { state: State }) {
  const { connection } = useEntry();
  const open = useOpenPage();
  const { tell } = useSettings();
  const [android, setAndroid] = useState(() => phone.messages());
  useBack(() => setAndroid(phone.messages()));
  // While the app is closed too: the alerts are asked for every 15 minutes.
  const tells = tellsNow(tell, android);
  const forbids = tell.on && !android.allowed;
  const online = state.status === 'online';
  const may = state.permissions.alerts;
  const receivers = useAnswer(`receivers ${state.edits}`, online, () => connection.receivers());
  const rules = useAnswer(`rules ${state.edits}`, online, () => connection.rules());

  const data = receivers.data;
  const items: Item[] = data ? [...data.map((receiver) => ({ receiver })), { end: true }] : [];

  const row = ({ name, kind, inFile, problem }: ReceiverInfo) => {
    const takes = rules.data ? rulesTo(rules.data, name).length : undefined;
    return (
      <ReceiverRow
        name={kind}
        title={clean(name)}
        second={[clean(kindLabel(kind)), inFile && 'in the config file'].filter(Boolean).join(', ')}
        // What does not work says why, which needs the room.
        value={takes === undefined || problem !== null ? undefined : plural(takes, 'rule')}
        broken={problem === null ? undefined : `Does not work: ${cleanText(problem, 300)}`}
        onPress={() => open('receiver', { name })}
      />
    );
  };

  /** Below the last receiver, or all there is without one. */
  const end = (
    <>
      {data?.length === 0 ? (
        <View>
          <View style={styles.nobody}>
            <Text kind="bar" accessibilityRole="header">
              Nobody gets a message
            </Text>
            <Text kind="paragraph" color="textQuiet">
              {tells === 'critical alerts' ? 'This phone tells you about critical alerts, up to 15 minutes late. ' : ''}
              {forbids ? 'This phone may not tell you either: that is turned off in the settings of Android. ' : ''}
              A receiver gets a message at once, and it reaches others too.
            </Text>
          </View>
          {may && online ? (
            <>
              <SectionTitle title="Send them to" />
              <ReceiverKinds onChoose={(kind) => open('receiver', { kind })} />
            </>
          ) : null}
        </View>
      ) : (
        <Text kind="secondLine" color="textQuiet" style={styles.note}>
          The machine sends these messages itself, at once.
          {tells ? ' This phone tells you on its own too, up to 15 minutes later.' : ''}
        </Text>
      )}
      {receivers.error && data ? <Says text={cleanText(receivers.error, 300)} onRetry={receivers.reload} /> : null}
      {may || !online ? null : <MayNot missing="alerts" state={state} />}
    </>
  );

  return (
    <MachinePage
      title="Receivers"
      state={state}
      scrolls={false}
      actions={
        // Without a receiver, the kinds stand on this page.
        may && online && data?.length ? (
          <IconButton icon="add" label="Add a receiver" onPress={() => open('receiver')} />
        ) : undefined
      }
    >
      <SheetList
        data={items}
        keyExtractor={(item) => ('receiver' in item ? `receiver ${item.receiver.name}` : 'end')}
        extraData={[rules.data, tells, forbids, may, online]}
        renderItem={({ item }) => ('receiver' in item ? row(item.receiver) : end)}
        empty={
          receivers.error ? (
            <Says text={cleanText(receivers.error, 300)} />
          ) : !online && state.status !== 'connecting' ? (
            <Says text={state.problem ?? 'The machine cannot be reached.'} />
          ) : (
            <>
              <WaitingRow />
              <WaitingRow />
            </>
          )
        }
      />
    </MachinePage>
  );
}

const styles = StyleSheet.create({
  nobody: { paddingHorizontal: space.margin, paddingVertical: space.inner, gap: space.inner },
  note: { paddingHorizontal: space.margin, paddingTop: space.mark },
});
