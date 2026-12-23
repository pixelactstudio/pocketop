import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { Alert, ScrollView } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import type { AlertRule } from '@pocketop/protocol';

import type { State } from '@/lib/connection';
import { describe, formOf, isChanged, settingsOf, type RuleForm } from '@/lib/rules';
import { useMachineState } from '@/machines';
import { ConditionFields } from '@/ui/condition';
import { Button, Card, Check, Choice, Fact, Field, Notice, Problem, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, MachineRoute, OldNote, PermitNote, useAct, useAnswer, useEntry } from '@/ui/machine';

const SEVERITIES = ['info', 'warning', 'critical'] as const;
const WHO = ['As the config file says', 'Only these'] as const;

/** Without a name, for a new rule. */
export default function Route() {
  const { name } = useLocalSearchParams<{ name?: string }>();
  return (
    <MachineRoute>
      <Rule key={name} name={name ?? null} />
    </MachineRoute>
  );
}

function Rule({ name }: { name: string | null }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const insets = useSafeAreaInsets();
  const online = state.status === 'online';
  const key = state.old ? null : `rules ${state.edits}`;
  const rules = useAnswer(key, online && name !== null, () => connection.rules());

  // What was typed must not go away with the rule, the connection or the permission.
  const found = rules.data?.find(({ settings }) => settings.name === name);
  const [last, setLast] = useState(found);
  if (found && found !== last) setLast(found);
  const rule = found ?? last;
  const may = state.permissions.alerts;
  const [mayEver, setMayEver] = useState(may);
  if (may && !mayEver) setMayEver(true);

  if (state.old) return <OldNote />;
  if (name !== null && !rule) {
    if (!online) return <ConnectionNote state={state} empty />;
    if (rules.error) return <Notice icon="error" title="The rule did not arrive" text={rules.error} />;
    if (rules.data && !rules.loading) return <Notice icon="search" title="This rule no longer exists" />;
    return <Notice busy title="Reading the rule…" />;
  }

  const isFile = rule?.source === 'file';
  return (
    <ScrollView
      keyboardShouldPersistTaps="handled"
      contentContainerStyle={[shared.content, { paddingBottom: insets.bottom + 16 }]}
    >
      {online ? null : <ConnectionNote state={state} empty={false} />}
      {rule ? (
        <>
          <Text size="headline" accessibilityRole="header">
            {rule.settings.name}
          </Text>
          <Text color="muted">{describe(rule)}</Text>
        </>
      ) : null}
      {isFile ? (
        <Text>
          This rule is in the config file of Pocketop on the machine, so it can only be changed there. “pocketop
          config path” shows where the file is.
        </Text>
      ) : null}
      {mayEver && !isFile ? <Form rule={rule ?? null} state={state} /> : rule ? <Facts rule={rule} /> : null}
      {online && !may && !isFile ? <PermitNote missing="alerts" state={state} /> : null}
    </ScrollView>
  );
}

function Facts({ rule: { settings, goesTo } }: { rule: AlertRule }) {
  const { when, severity, lasting, cooldown, except, message } = settings;
  return (
    <Card>
      <Fact name="Condition" value={when} />
      <Fact name="For" value={lasting ?? 'As usual'} />
      <Fact name="Severity" value={severity} />
      <Fact name="Time between messages" value={cooldown ?? 'As usual, 1h'} />
      <Fact name="Goes to" value={goesTo.join(', ') || 'Nobody'} />
      {except.length > 0 ? <Fact name="Leaves out" value={except.join('\n')} /> : null}
      {message ? <Fact name="Own text" value={message} /> : null}
    </Card>
  );
}

function Form({ rule, state }: { rule: AlertRule | null; state: State }) {
  const { machine } = useEntry();
  const router = useRouter();
  const { busy, problem, setProblem, act } = useAct();
  const [first] = useState(() => formOf(rule?.settings ?? null));
  const [form, setForm] = useState(first);
  const change = (parts: Partial<RuleForm>) => setForm((form) => ({ ...form, ...parts }));

  const name = rule?.settings.name ?? null;
  const isPreset = rule?.source === 'preset' || rule?.source === 'changed';
  const may = state.permissions.alerts;

  const save = async () => {
    // Otherwise a preset that was only looked at becomes a changed one.
    if (rule && !isChanged(form, first)) return router.back();
    const settings = settingsOf(form);
    if (typeof settings === 'string') return setProblem(settings);
    if (await act({ type: 'setRule', before: name, rule: settings }, `${settings.name} was saved`)) router.back();
  };
  const remove = async (name: string) => {
    if (await act({ type: 'removeRule', name }, isPreset ? `${name} is as before` : `${name} was removed`)) {
      router.back();
    }
  };
  const askToRemove = (name: string) =>
    Alert.alert(
      isPreset ? `Undo the changes of ${name}?` : `Remove ${name}?`,
      isPreset
        ? `On ${machine.name}. The rule is then the one that comes with Pocketop, and it is on.`
        : `On ${machine.name}. To only pause the rule, switch it off instead.`,
      [
        { text: 'Cancel', style: 'cancel' },
        { text: isPreset ? 'Undo' : 'Remove', style: 'destructive', onPress: () => remove(name) },
      ],
    );

  return (
    <>
      {isPreset ? null : (
        <Field label="Name" value={form.name} onChangeText={(name) => change({ name })} maxLength={60} />
      )}
      <ConditionFields when={form.when} simple={form.simple} onChange={change} />
      <Field
        label="How long it must be like that, such as 30s, 5m or 2h"
        value={form.lasting}
        onChangeText={(lasting) => change({ lasting })}
        placeholder="At once, or 1m for something that stopped"
        autoCapitalize="none"
      />
      <Text size="small" color="muted">
        Severity
      </Text>
      <Choice
        label="Severity"
        options={SEVERITIES}
        value={form.severity}
        onChange={(severity) => change({ severity })}
      />
      <Field
        label="Time between two messages about the same thing"
        value={form.cooldown}
        onChangeText={(cooldown) => change({ cooldown })}
        placeholder="1h"
        autoCapitalize="none"
      />
      <Who state={state} notify={form.notify} onChange={(notify) => change({ notify })} />
      <Field
        label="Names to leave out, such as /mnt/backup. One per line"
        value={form.except}
        onChangeText={(except) => change({ except })}
        autoCapitalize="none"
        multiline
      />
      <Field
        label="Own text of the message. {subject} and {value} are filled in"
        value={form.message}
        onChangeText={(message) => change({ message })}
        placeholder="The usual text"
      />
      {problem ? <Problem text={problem} /> : null}
      {may ? (
        <>
          <Button kind="filled" label="Save" busy={busy} onPress={save} />
          {rule && name ? (
            <Button
              icon={rule.on ? 'notifications_off' : 'notifications'}
              label={rule.on ? 'Switch off' : 'Switch on'}
              busy={busy}
              onPress={() =>
                act({ type: 'switchRule', name, on: !rule.on }, `${name} is ${rule.on ? 'off' : 'on'}`)
              }
            />
          ) : null}
          {name && rule?.source === 'preset' ? (
            <Text size="small" color="muted" style={shared.center}>
              This rule comes with Pocketop, so it can be switched off but not removed.
            </Text>
          ) : name ? (
            <Button
              kind="danger"
              icon={isPreset ? 'undo' : 'delete'}
              label={isPreset ? 'Undo all changes' : 'Remove rule'}
              busy={busy}
              onPress={() => askToRemove(name)}
            />
          ) : null}
        </>
      ) : null}
    </>
  );
}

function Who({
  state,
  notify,
  onChange,
}: {
  state: State;
  notify: string[] | null;
  onChange: (notify: string[] | null) => void;
}) {
  const { connection } = useEntry();
  const online = state.status === 'online';
  const receivers = useAnswer(`receivers ${state.edits}`, online, () => connection.receivers());
  const known = receivers.data?.map(({ name }) => name) ?? [];
  const names = [...new Set([...known, ...(notify ?? [])])];
  return (
    <Card title="Who gets a message">
      <Choice
        label="Who gets a message"
        options={WHO}
        value={WHO[notify ? 1 : 0]}
        onChange={(who) => onChange(who === WHO[0] ? null : (notify ?? []))}
      />
      {notify ? (
        names.map((name) => (
          <Check
            key={name}
            label={name}
            checked={notify.includes(name)}
            onChange={(on) => onChange(on ? [...notify, name] : notify.filter((other) => other !== name))}
          />
        ))
      ) : (
        <Text size="small" color="muted">
          When the config file says nothing about this severity, all receivers get it.
        </Text>
      )}
      {receivers.error ? <Problem text={`The receivers did not arrive. ${receivers.error}`} /> : null}
      {receivers.data?.length === 0 ? (
        <Text>There is no receiver yet, so nobody gets a message. Add one under Receivers.</Text>
      ) : notify?.length === 0 ? (
        <Text>None is chosen, so nobody gets a message.</Text>
      ) : null}
    </Card>
  );
}
