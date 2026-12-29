// One receiver: test, replace or remove it. Without a name, a new one: first its kind, then its
// settings. Addresses, tokens and passwords are only typed here, and nothing keeps them.
import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { ReceiverInfo } from '@pocketop/protocol';
import { rulesTo } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import type { State } from '@pocketop/client/connection.ts';
import { plural } from '@pocketop/client/format.ts';
import { kindLabel, knownKind, nameProblem, receiverOf, RECEIVERS, type Kind } from '@pocketop/client/receivers.ts';

import { copy } from '@/copy';
import { Field, ReceiverRow, Result } from '@/ui/alerts';
import { Button } from '@/ui/button';
import { useAct, useAnswer, useEntry } from '@/ui/machine';
import { NotAllowed } from '@/ui/notes';
import { MachinePage, MayNot, OLD_RULES, OldMachine, useSay } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { ReceiverKinds } from '@/ui/receiver-kinds';
import { FactRow, WaitingRow } from '@/ui/rows';
import { Question, Sheet, SheetOverPage } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';
import { Says } from '@/ui/waiting';

type Params = { name?: string; kind?: string; replace?: string };

export default function Receiver() {
  const { name, kind, replace } = useLocalSearchParams<Params>();
  const { connection } = useEntry();
  const state = useFrame(connection);
  const chosen = knownKind(kind ?? '');
  const title =
    name !== undefined
      ? replace
        ? `Replace ${clean(name)}`
        : clean(name)
      : chosen
        ? RECEIVERS[chosen].label
        : 'New receiver';
  return (
    <MachinePage title={title} state={state} form>
      {state.old ? (
        <OldMachine says={OLD_RULES} state={state} />
      ) : (
        <Contents key={`${name} ${kind}`} name={name ?? null} kind={chosen} replacing={!!replace} state={state} />
      )}
    </MachinePage>
  );
}

function Contents({
  name,
  kind,
  replacing,
  state,
}: {
  name: string | null;
  kind: Kind | null;
  replacing: boolean;
  state: State;
}) {
  const { connection } = useEntry();
  const router = useRouter();
  const { id } = useLocalSearchParams<{ id: string }>();
  const online = state.status === 'online';
  const may = state.permissions.alerts;
  const receivers = useAnswer(`receivers ${state.edits}`, online, () => connection.receivers());

  // What was typed must not go away with the receiver, the connection or the right.
  const found = receivers.data?.find((receiver) => receiver.name === name);
  const [last, setLast] = useState(found);
  if (found && found !== last) setLast(found);
  const receiver = found ?? last;
  const [mayEver, setMayEver] = useState(may);
  if (may && !mayEver) setMayEver(true);

  // A new one needs the others as well, to see whether its name is taken.
  if (!receivers.data || (name !== null && !receiver)) {
    return (
      <Sheet>
        {receivers.error ? (
          <Says text={cleanText(receivers.error, 300)} onRetry={receivers.reload} />
        ) : receivers.data && !receivers.loading ? (
          <Says text="This receiver no longer exists." />
        ) : !online && state.status !== 'connecting' ? (
          <Says text={state.problem ?? 'The machine cannot be reached.'} />
        ) : (
          <WaitingRow />
        )}
      </Sheet>
    );
  }
  const taken = receivers.data.map((one) => one.name);

  if (name === null && kind === null) {
    return (
      <Sheet>
        <View>
          {may ? (
            <ReceiverKinds
              onChoose={(kind) => router.push({ pathname: '/machine/[id]/receiver', params: { id, kind } })}
            />
          ) : (
            <MayNot missing="alerts" state={state} />
          )}
        </View>
      </Sheet>
    );
  }
  if (name === null || replacing) {
    const editable = mayEver && !receiver?.inFile;
    return (
      <Sheet>
        {editable ? <Form receiver={receiver ?? null} kind={kind} taken={taken} may={may} /> : null}
        {may ? null : <MayNot missing="alerts" state={state} />}
      </Sheet>
    );
  }
  return <One receiver={receiver!} only={taken.length < 2} state={state} />;
}

function One({ receiver, only, state }: { receiver: ReceiverInfo; only: boolean; state: State }) {
  const { machine, connection } = useEntry();
  const router = useRouter();
  const open = useOpenPage();
  const say = useSay();
  const { name, kind, inFile, problem } = receiver;
  const may = state.permissions.alerts;
  const online = state.status === 'online';
  const rules = useAnswer(`rules ${state.edits}`, online, () => connection.rules());
  const test = useAct();
  const removal = useAct();
  const [sent, setSent] = useState(false);
  const [asking, setAsking] = useState(false);
  const takes = rules.data ? rulesTo(rules.data, name).length : undefined;
  const known = knownKind(kind);

  const send = async () => {
    setSent(false);
    setSent(await test.act({ type: 'testReceiver', name }));
  };
  const remove = async () => {
    await removal.act({ type: 'removeReceiver', name }, `${clean(name)} was removed`, () => router.back());
  };

  return (
    <>
      <Sheet>
        <View>
          <ReceiverRow
            name={kind}
            title={clean(kindLabel(kind))}
            second={inFile ? 'In the config file' : 'Your own receiver'}
          />
          {problem === null ? null : <Result kind="wrong" text={`Does not work: ${cleanText(problem, 300)}`} />}
          {may ? (
            <View style={styles.button}>
              <Button
                label={test.busy ? 'Sending the test' : 'Send a test message'}
                working={test.busy}
                onPress={send}
              />
            </View>
          ) : null}
          {sent ? <Result kind="good" text="The test message was sent. Look whether it has arrived." /> : null}
          {test.problem ? <Result kind="wrong" text={`The test message was not sent: ${test.problem}`} /> : null}
          <FactRow
            name="Gets messages from"
            value={takes === undefined ? '–' : plural(takes, 'rule')}
            onPress={() => open('rules')}
          />
        </View>
        {inFile ? (
          <NotAllowed
            title="In the config file"
            text="This receiver can only be changed there. On the machine, this command shows where the file is:"
            command="pocketop config path"
            onCopy={() => copy('pocketop config path').then(() => say({ text: 'Copied' }))}
          />
        ) : may ? (
          <View style={styles.buttons}>
            {known ? (
              <Button
                kind="quiet"
                icon="rename"
                label={RECEIVERS[known].replace}
                onPress={() => open('receiver', { name, replace: '1' })}
              />
            ) : null}
            <Button kind="dangerQuiet" icon="remove" label="Remove receiver" onPress={() => setAsking(true)} />
          </View>
        ) : null}
        {may ? null : <MayNot missing="alerts" state={state} />}
      </Sheet>
      <SheetOverPage visible={asking} title={`Remove ${clean(name)}?`} onClose={() => setAsking(false)}>
        <Question
          text={
            removal.problem ??
            `On ${machine.name}. ${
              only
                ? 'It is the only receiver, so nobody gets a message any more.'
                : 'Rules that only went there go where the config file says.'
            }`
          }
          action={{ label: 'Remove', kind: 'danger', working: removal.busy, onPress: remove }}
          onCancel={() => setAsking(false)}
        />
      </SheetOverPage>
    </>
  );
}

/** What is typed here stays in this component. Nothing of it is saved or logged. */
function Form({
  receiver,
  kind: first,
  taken,
  may,
}: {
  /** The one that is typed again, or null for a new one. */
  receiver: ReceiverInfo | null;
  kind: Kind | null;
  taken: string[];
  may: boolean;
}) {
  const router = useRouter();
  const { id } = useLocalSearchParams<{ id: string }>();
  const { busy, problem, setProblem, act } = useAct();
  const [name, setName] = useState('');
  const [wrongName, setWrongName] = useState<string | null>(null);
  const [kind, setKind] = useState<Kind>(() => first ?? knownKind(receiver?.kind ?? '') ?? 'ntfy');
  const [values, setValues] = useState<Record<string, string>>({});
  const [choosing, setChoosing] = useState(false);
  const { fields } = RECEIVERS[kind];
  const isFilled = fields.every(({ key, optional }) => optional || values[key]?.trim());

  const save = async () => {
    const wrong = receiver ? null : nameProblem(name, taken);
    setWrongName(wrong);
    if (wrong) return;
    const settings = receiverOf(kind, values);
    if (typeof settings === 'string') return setProblem(settings);
    const target = receiver?.name ?? name.trim();
    const done = `${clean(target)} was ${receiver ? 'replaced' : 'added'}`;
    if (!(await act({ type: 'setReceiver', name: target, replace: receiver !== null, receiver: settings }, done))) return;
    setValues({});
    if (receiver) return router.back();
    // To where it can be tested, with the list below it.
    router.dismissTo({ pathname: '/machine/[id]/receivers', params: { id } });
    router.push({ pathname: '/machine/[id]/receiver', params: { id, name: target } });
  };

  return (
    <View>
      {receiver ? (
        <>
          <Text kind="paragraph" color="textQuiet" style={styles.why}>
            The machine never sends addresses, tokens or passwords back, so the fields are empty. To change something,
            fill in all of them again.
          </Text>
          <FactRow name="Kind" value={RECEIVERS[kind].label} onPress={() => setChoosing(true)} />
        </>
      ) : (
        <Field
          label="Name"
          value={name}
          onChangeText={(text) => {
            setName(text);
            setWrongName(null);
          }}
          maxLength={60}
          autoCapitalize="none"
          wrong={wrongName ?? undefined}
        />
      )}
      {fields.map(({ key, label, placeholder, secret, input, lines }) => (
        <Field
          // A field that turns into another one would keep how the keyboard was.
          key={`${kind} ${key}`}
          label={label}
          value={values[key] ?? ''}
          onChangeText={(text) => {
            setValues((values) => ({ ...values, [key]: text }));
            setProblem(null);
          }}
          placeholder={placeholder}
          secureTextEntry={secret}
          multiline={lines}
          // The agent keeps addresses secret. This keyboard neither suggests nor learns them.
          inputMode={input === 'url' ? undefined : input}
          keyboardType={input === 'url' ? 'visible-password' : undefined}
          autoCapitalize="none"
          spellCheck={false}
          autoComplete="off"
          textContentType="none"
          importantForAutofill="no"
        />
      ))}
      {problem ? <Result kind="wrong" text={problem} /> : null}
      {may ? (
        <View style={styles.button}>
          <Button
            label={receiver ? 'Replace' : 'Add'}
            working={busy}
            off={receiver !== null && !isFilled}
            onPress={save}
          />
        </View>
      ) : null}
      <SheetOverPage visible={choosing} title="Kind" onClose={() => setChoosing(false)}>
        <ReceiverKinds
          onChoose={(next) => {
            setChoosing(false);
            if (next === kind) return;
            setKind(next);
            // A token for one service must not go to another.
            setValues({});
            setProblem(null);
          }}
        />
      </SheetOverPage>
    </View>
  );
}

const styles = StyleSheet.create({
  button: { paddingHorizontal: space.margin, paddingTop: space.inner, paddingBottom: space.inner },
  buttons: { paddingHorizontal: space.margin, gap: space.inner },
  why: { paddingHorizontal: space.margin, paddingBottom: space.inner },
});
