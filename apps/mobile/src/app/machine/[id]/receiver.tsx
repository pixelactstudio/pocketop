import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { Alert, ScrollView, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import type { ReceiverInfo } from '@pocketop/protocol';

import { kindLabel, KINDS, knownKind, nameProblem, receiverOf, RECEIVERS } from '@/lib/receivers';
import { useMachineState } from '@/machines';
import { Button, Card, Choice, Field, Notice, Problem, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, MachineRoute, OldNote, PermitNote, useAct, useAnswer, useEntry } from '@/ui/machine';

/** Without a name, for a new receiver. */
export default function Route() {
  const { name } = useLocalSearchParams<{ name?: string }>();
  return (
    <MachineRoute>
      <Receiver key={name} name={name ?? null} />
    </MachineRoute>
  );
}

function Receiver({ name }: { name: string | null }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const insets = useSafeAreaInsets();
  const online = state.status === 'online';
  const key = state.old ? null : `receivers ${state.edits}`;
  const receivers = useAnswer(key, online, () => connection.receivers());

  // What was typed must not go away with the receiver, the connection or the permission.
  const found = receivers.data?.find((receiver) => receiver.name === name);
  const [last, setLast] = useState(found);
  if (found && found !== last) setLast(found);
  const receiver = found ?? last;
  const may = state.permissions.alerts;
  const [mayEver, setMayEver] = useState(may);
  if (may && !mayEver) setMayEver(true);

  if (state.old) return <OldNote />;
  // A new one needs them as well, to see whether its name is taken.
  if (!receivers.data || (name !== null && !receiver)) {
    if (!online) return <ConnectionNote state={state} empty />;
    if (receivers.error) return <Notice icon="error" title="The receivers did not arrive" text={receivers.error} />;
    if (receivers.data && !receivers.loading) return <Notice icon="search" title="This receiver no longer exists" />;
    return <Notice busy title="Reading the receivers…" />;
  }

  return (
    <ScrollView
      keyboardShouldPersistTaps="handled"
      contentContainerStyle={[shared.content, { paddingBottom: insets.bottom + 16 }]}
    >
      {online ? null : <ConnectionNote state={state} empty={false} />}
      {receiver ? (
        <>
          <Text size="headline" accessibilityRole="header">
            {receiver.name}
          </Text>
          <Text color="muted">{kindLabel(receiver.kind)}</Text>
          {may ? <Test name={receiver.name} /> : null}
        </>
      ) : null}
      {receiver?.inFile ? (
        <Text>
          This receiver is in the config file of Pocketop on the machine, so it can only be changed there.
          “pocketop config path” shows where the file is.
        </Text>
      ) : mayEver ? (
        <Form receiver={receiver ?? null} taken={receivers.data.map(({ name }) => name)} may={may} />
      ) : null}
      {online && !may ? <PermitNote missing="alerts" state={state} /> : null}
    </ScrollView>
  );
}

function Test({ name }: { name: string }) {
  const { busy, problem, act } = useAct();
  const [sent, setSent] = useState(false);
  const test = async () => {
    setSent(false);
    setSent(await act({ type: 'testReceiver', name }));
  };
  return (
    <Card>
      <Button icon="send" label={busy ? 'Sending…' : 'Send a test message'} busy={busy} onPress={test} />
      <View accessibilityLiveRegion="polite">
        {sent ? <Text>The test message was sent. Look whether it has arrived.</Text> : null}
      </View>
      {problem ? <Problem text={`The test message was not sent: ${problem}`} /> : null}
    </Card>
  );
}

/** What is typed here stays in this component. Nothing of it is saved or logged. */
function Form({ receiver, taken, may }: { receiver: ReceiverInfo | null; taken: string[]; may: boolean }) {
  const { machine } = useEntry();
  const router = useRouter();
  const { busy, problem, setProblem, act } = useAct();
  const [name, setName] = useState('');
  const [kind, setKind] = useState(() => knownKind(receiver?.kind ?? '') ?? 'ntfy');
  const [values, setValues] = useState<Record<string, string>>({});

  const save = async () => {
    const wrong = receiver ? null : nameProblem(name, taken);
    if (wrong) return setProblem(wrong);
    const settings = receiverOf(kind, values);
    if (typeof settings === 'string') return setProblem(settings);
    const target = receiver?.name ?? name.trim();
    const done = `${target} was ${receiver ? 'replaced' : 'added'}`;
    if (!(await act({ type: 'setReceiver', name: target, replace: receiver !== null, receiver: settings }, done))) return;
    setValues({});
    // Where it can be tested.
    if (!receiver) {
      router.replace({ pathname: '/machine/[id]/receiver', params: { id: machine.fingerprint, name: target } });
    }
  };
  const remove = async (name: string) => {
    if (await act({ type: 'removeReceiver', name }, `${name} was removed`)) router.back();
  };
  const askToRemove = (name: string) =>
    Alert.alert(
      `Remove ${name}?`,
      `On ${machine.name}. ${
        taken.length > 1
          ? 'Rules that only went there go where the config file says.'
          : 'It is the only receiver, so nobody gets a message any more.'
      }`,
      [
        { text: 'Cancel', style: 'cancel' },
        { text: 'Remove', style: 'destructive', onPress: () => remove(name) },
      ],
    );

  return (
    <>
      {receiver ? (
        <>
          <Text strong accessibilityRole="header">
            Replace
          </Text>
          <Text color="muted">
            The machine never sends addresses, tokens or passwords back, so the fields are empty. To change
            something, fill in all of them again.
          </Text>
        </>
      ) : (
        <Field label="Name" value={name} onChangeText={setName} placeholder="phone" maxLength={60} />
      )}
      <Text size="small" color="muted">
        Type
      </Text>
      <Choice
        label="Type"
        options={KINDS.map((kind) => RECEIVERS[kind].label)}
        value={RECEIVERS[kind].label}
        onChange={(label) => {
          setKind(KINDS.find((kind) => RECEIVERS[kind].label === label)!);
          // A token for one service must not go to another.
          setValues({});
        }}
      />
      {RECEIVERS[kind].fields.map(({ key, label, placeholder, secret, input, lines }) => (
        <Field
          // A field that turns into another one would keep how the keyboard was.
          key={`${kind} ${key}`}
          label={label}
          value={values[key] ?? ''}
          onChangeText={(text) => setValues((values) => ({ ...values, [key]: text }))}
          placeholder={placeholder}
          secureTextEntry={secret}
          multiline={lines}
          inputMode={input}
          autoCapitalize="none"
          autoComplete="off"
          importantForAutofill="no"
        />
      ))}
      {problem ? <Problem text={problem} /> : null}
      {may ? (
        <>
          <Button kind="filled" label={receiver ? 'Replace' : 'Add'} busy={busy} onPress={save} />
          {receiver ? (
            <Button
              kind="danger"
              icon="delete"
              label="Remove receiver"
              busy={busy}
              onPress={() => askToRemove(receiver.name)}
            />
          ) : null}
        </>
      ) : null}
    </>
  );
}
