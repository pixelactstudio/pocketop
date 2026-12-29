// The sheet for the quiet hours, in which only critical alerts are sent. The times are those of the
// machine.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Recording } from '@pocketop/protocol';
import { cleanText } from '@pocketop/client/check.ts';
import { Outdated, type State } from '@pocketop/client/connection.ts';
import { clock } from '@pocketop/client/format.ts';
import { clockOf, eveningFirst, isInFile, minutesAhead, quietHoursOf } from '@pocketop/client/recording.ts';

import { copy } from '../copy.ts';
import { Field, OptionRow, Result } from './alerts.tsx';
import { Button } from './button.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { NotAllowed } from './notes.tsx';
import { useNow } from './now.ts';
import { MayNot, useSay } from './page.tsx';
import { FactRow } from './rows.tsx';
import { SheetOverPage } from './sheet.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';

/** What Pocketop proposes, and the hours that are offered for each end. */
const PROPOSED = { from: '22:00', until: '07:00' };
const HOURS = {
  from: ['20:00', '21:00', '22:00', '23:00', '00:00'],
  until: ['05:00', '06:00', '07:00', '08:00', '09:00'],
};
type End = keyof typeof PROPOSED;

/** `22:00 to 07:00`, or `None`. */
export function quietText(hours: string | null): string {
  const found = quietHoursOf(hours);
  return found ? `${found.from} to ${found.until}` : (hours ?? 'None');
}

export function QuietHours({
  visible,
  recording,
  state,
  onClose,
  onChanged,
}: {
  visible: boolean;
  recording: Recording;
  state: State;
  onClose: () => void;
  onChanged: () => void;
}) {
  const { machine, connection } = useEntry();
  const say = useSay();
  const [draft, setDraft] = useState(PROPOSED);
  const [picking, setPicking] = useState<End | null>(null);
  const [typing, setTyping] = useState(false);
  const [text, setText] = useState('');
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const now = useNow();
  const status = useAnswer('status', state.status === 'online', () => connection.status());
  const ahead = minutesAhead(status.data?.utcOffset, now);

  const set = recording.values.quietHours;
  const on = quietHoursOf(set);
  const hours = on ?? draft;
  const inFile = isInFile(recording, 'quietHours');
  const may = state.permissions.alerts;

  const show = (next: End | null) => {
    setPicking(next);
    setTyping(false);
    setText('');
    setProblem(null);
  };
  const close = () => {
    show(null);
    onClose();
  };
  const send = async (quietHours: string | null) => {
    setBusy(true);
    setProblem(null);
    try {
      await connection.setRecording(recording.values, { ...recording.values, quietHours });
      show(null);
      onChanged();
    } catch (error) {
      if (error instanceof Outdated) {
        // Back to the hours, which are the new ones then.
        show(null);
        onChanged();
        return setProblem(error.message);
      }
      const why = cleanText(error instanceof Error ? error.message : String(error), 300);
      setProblem(`${machine.name} did not accept it: ${why}`);
    } finally {
      setBusy(false);
    }
  };
  /** A new time counts at once when the quiet hours are on. */
  const choose = (end: End, time: string) => {
    const next = { ...hours, [end]: time };
    if (next.from === next.until) return setProblem('From and until have to differ.');
    if (busy) return;
    if (on) return send(`${next.from}-${next.until}`);
    setDraft(next);
    show(null);
  };
  const save = (end: End) => {
    const time = clockOf(text);
    if (!time) return setProblem('Write the time like 22:00.');
    return choose(end, time);
  };

  const rows = (change: boolean) => (
    <View>
      <FactRow name="From" value={hours.from} onPress={change ? () => show('from') : undefined} />
      <FactRow name="Until" value={hours.until} onPress={change ? () => show('until') : undefined} />
    </View>
  );

  let content;
  if (picking) {
    content = (
      <View>
        {eveningFirst([...HOURS[picking], hours[picking]]).map((time) => (
          <OptionRow key={time} title={time} chosen={time === hours[picking] && !typing} onPress={() => choose(picking, time)} />
        ))}
        {typing ? (
          <View>
            <Field
              label="Another time, such as 22:30"
              value={text}
              onChangeText={(next) => {
                setText(next);
                setProblem(null);
              }}
              code
              autoFocus
              maxLength={5}
              onSubmitEditing={() => save(picking)}
              wrong={problem ?? undefined}
            />
            <View style={styles.button}>
              <Button label="Save" working={busy} off={!text.trim()} onPress={() => save(picking)} />
            </View>
          </View>
        ) : (
          <>
            <OptionRow title="Another time" chosen={false} onPress={() => setTyping(true)} />
            {problem ? <Result kind="wrong" text={problem} /> : null}
          </>
        )}
        <View style={styles.button}>
          <Button kind="quiet" label="Back" onPress={() => show(null)} />
        </View>
      </View>
    );
  } else if (!may) {
    content = (
      <View>
        <FactRow name="Now" value={quietText(set)} />
        <MayNot missing="alerts" state={state} title="This phone may not change quiet hours" />
      </View>
    );
  } else {
    content = (
      <View>
        <Text kind="paragraph" color="textQuiet" style={styles.why}>
          Critical alerts are sent anyway. All others wait: at the end you get a message for those that still fire.
        </Text>
        {rows(!inFile)}
        {problem ? <Result kind="wrong" text={problem} /> : null}
        {inFile ? (
          <NotAllowed
            title="In the config file"
            text="This value can only be changed there. On the machine, this command shows where the file is:"
            command="pocketop config path"
            onCopy={() => copy('pocketop config path').then(() => say({ text: 'Copied' }))}
          />
        ) : (
          <View style={styles.button}>
            {set === null ? (
              <Button label="Turn on" working={busy} onPress={() => send(`${hours.from}-${hours.until}`)} />
            ) : (
              <Button kind="quiet" label="No quiet hours" working={busy} onPress={() => send(null)} />
            )}
          </View>
        )}
      </View>
    );
  }

  return (
    <SheetOverPage
      visible={visible}
      title={picking === 'from' ? 'From' : picking === 'until' ? 'Until' : 'Quiet hours'}
      sub={ahead ? `In the time of ${machine.name}, where it is ${clock(now + ahead * 60_000)}` : `In the time of ${machine.name}`}
      onClose={close}
    >
      {content}
    </SheetOverPage>
  );
}

const styles = StyleSheet.create({
  why: { paddingHorizontal: space.margin, paddingBottom: space.inner },
  button: { paddingHorizontal: space.margin, paddingTop: space.inner },
});
