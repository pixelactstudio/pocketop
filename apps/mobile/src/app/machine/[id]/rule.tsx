// One alert rule: how often it would have fired, the rule as a sentence whose words can be tapped,
// and what is seldom needed. Without a name, a new one.
import { useRouter } from 'expo-router';
import { use, useEffect, useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { AlertRule } from '@pocketop/protocol';
import { filledIn } from '@pocketop/client/alert-me.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { parse, problemOf } from '@pocketop/client/condition.ts';
import type { State } from '@pocketop/client/connection.ts';
import { period } from '@pocketop/client/format.ts';
import { formOf, isChanged, settingsOf, withSimple, type RuleForm } from '@pocketop/client/rules.ts';
import { capital } from '@pocketop/client/said.ts';
import { moreLine, ruleSentence, sentenceOf, type Part } from '@pocketop/client/sentence.ts';
import { typedNumber, withLimit } from '@pocketop/client/watching.ts';

import { copy } from '@/copy';
import { useSettings } from '@/settings';
import { Field, FoldRow, Result, Sentence } from '@/ui/alerts';
import { Button } from '@/ui/button';
import { Beside, useParams } from '@/ui/choosing';
import { Switch } from '@/ui/controls';
import { Stage } from '@/ui/fold';
import { useKept } from '@/ui/kept';
import { useAct, useAnswer, useEntry } from '@/ui/machine';
import { NotAllowed } from '@/ui/notes';
import { MachinePage, MayNot, OLD_RULES, OldMachine, useSay } from '@/ui/page';
import { RuleStage, useRecorded } from '@/ui/rule-graph';
import { RuleSheet } from '@/ui/rule-sheets';
import { FactRow, WaitingRow } from '@/ui/rows';
import { Question, Sheet, SheetOverPage } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';
import { Says } from '@/ui/waiting';

export default function Rule() {
  const { name, what, which, number, unit } = useParams<Record<string, string>>();
  // From "Alert me about this", else empty.
  const [filled] = useState(() => filledIn({ what, which, number, unit }));
  return <Found key={name} name={name ?? null} filled={filled} />;
}

function Found({ name, filled }: { name: string | null; filled: RuleForm | null }) {
  const { connection } = useEntry();
  const state = useFrame(connection);
  const online = state.status === 'online';
  const rules = useAnswer(name === null || state.old ? null : `rules ${state.edits}`, online, () => connection.rules());

  // What was typed must not go away with the rule, the connection or the right.
  const found = rules.data?.find(({ settings }) => settings.name === name);
  const [last, setLast] = useState(found);
  if (found && found !== last) setLast(found);
  const rule = found ?? last ?? null;
  const may = state.permissions.alerts;
  const [mayEver, setMayEver] = useState(may);
  if (may && !mayEver) setMayEver(true);

  if (state.old) {
    return (
      <MachinePage title="Rules" state={state}>
        <OldMachine says={OLD_RULES} state={state} />
      </MachinePage>
    );
  }
  if (name !== null && !rule) {
    return (
      <MachinePage title={capital(clean(name))} state={state}>
        <Sheet>
          {rules.error ? (
            <Says text={cleanText(rules.error, 300)} onRetry={rules.reload} />
          ) : rules.data && !rules.loading ? (
            <Says text="This rule no longer exists." />
          ) : !online && state.status !== 'connecting' ? (
            <Says text={state.problem ?? 'The machine cannot be reached.'} />
          ) : (
            <WaitingRow />
          )}
        </Sheet>
      </MachinePage>
    );
  }
  if (rule?.source === 'file' || !mayEver) {
    return rule ? <ReadOnly rule={rule} state={state} /> : <NoNewRule state={state} />;
  }
  return <Editor rule={rule} filled={filled} state={state} />;
}

function NoNewRule({ state }: { state: State }) {
  return (
    <MachinePage title="New rule" state={state}>
      <Sheet>
        <MayNot missing="alerts" state={state} />
      </Sheet>
    </MachinePage>
  );
}

/** A rule from the config file, or one that this phone may not change. */
function ReadOnly({ rule, state }: { rule: AlertRule; state: State }) {
  const recorded = useRecorded(formOf(rule.settings), state);
  return (
    <MachinePage title={capital(clean(rule.settings.name))} state={state}>
      <Stage>
        <RuleStage form={formOf(rule.settings)} rule={rule} recorded={recorded} />
      </Stage>
      <Sheet>
        <View>
          <Facts rule={rule} state={state} />
          {recorded ? null : <NotRecorded when={rule.settings.when} />}
        </View>
      </Sheet>
    </MachinePage>
  );
}

/** Why the page says nothing about the last days. */
function NotRecorded({ when }: { when: string }) {
  const { machine } = useEntry();
  const what = when.trim().startsWith('service') ? 'services' : 'containers';
  return (
    <Text kind="secondLine" color="textQuiet" style={styles.note}>
      {`${machine.name} does not record when ${what} start and stop, so it cannot say how often this rule would have fired. The rule works all the same.`}
    </Text>
  );
}

/** Marks the parts of the sentence that stand out. No name has it. */
const MARK = '\u0001';

function Facts({ rule, state }: { rule: AlertRule; state: State }) {
  const { scale } = useSettings();
  const say = useSay();
  const { when, severity, lasting, cooldown, except, message } = rule.settings;
  const goesTo = rule.goesTo.map(clean);
  const sentence = ruleSentence({ ...rule, goesTo }, scale, (text) => `${MARK}${text}${MARK}`);
  return (
    <View>
      {sentence ? (
        <Text kind="paragraph" color="textQuiet" style={styles.sentence}>
          {sentence.split(MARK).map((part, index) =>
            index % 2 ? (
              <Text key={index} kind="paragraph">
                {part}
              </Text>
            ) : (
              part
            ),
          )}
        </Text>
      ) : (
        // This app does not understand the condition, so it shows what it says.
        <>
          <FactRow name="Condition" value={cleanText(when, 500)} />
          <FactRow name="For" value={lasting ? period(lasting) : 'As usual'} />
          <FactRow name="How bad" value={capital(clean(severity))} />
          <FactRow name="Message to" value={goesTo.join(', ') || 'Nobody'} />
        </>
      )}
      <FactRow name="Time between messages" value={period(cooldown ?? '1h')} />
      <FactRow name="Leaves out" value={except.map(clean).join(', ') || 'Nothing'} />
      {message ? <FactRow name="Own text" value={cleanText(message, 200)} /> : null}
      {rule.source === 'file' ? (
        <NotAllowed
          title="In the config file"
          text="This rule can only be changed there. On the machine, this command shows where the file is:"
          command="pocketop config path"
          onCopy={() => copy('pocketop config path').then(() => say({ text: 'Copied' }))}
        />
      ) : (
        <MayNot missing="alerts" state={state} />
      )}
    </View>
  );
}

function Editor({ rule, filled, state }: { rule: AlertRule | null; filled: RuleForm | null; state: State }) {
  const { machine } = useEntry();
  const router = useRouter();
  const { scale } = useSettings();
  const [first] = useState(() => (rule === null && filled) || formOf(rule?.settings ?? null));
  // Beside the list, what was typed stays while another rule is looked at. A page of its own has it
  // again after another density.
  const beside = use(Beside);
  const [own] = useKept('draft', () => new Map<string, unknown>());
  const drafts = beside?.drafts ?? own;
  const key = rule?.settings.name ?? '';
  const [form, setForm] = useState(() => (drafts.get(key) as RuleForm | undefined) ?? first);
  useEffect(() => {
    if (isChanged(form, first)) drafts.set(key, form);
    else drafts.delete(key);
  }, [drafts, key, form, first]);
  const [part, setPart] = useState<Part | null>(null);
  const [more, setMore] = useState(false);
  const [missing, setMissing] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const [moving, setMoving] = useState(false);
  const [switched, setSwitched] = useState<{ of: AlertRule; on: boolean } | null>(null);
  const saving = useAct();
  const removal = useAct();
  const toggle = useAct();
  const recorded = useRecorded(form, state);

  const change = (parts: Partial<RuleForm>) => {
    setForm((form) => ({ ...form, ...parts }));
    setMissing(null);
    saving.setProblem(null);
  };

  const name = rule?.settings.name ?? null;
  const shown = name === null ? 'New rule' : capital(clean(name));
  const may = state.permissions.alerts;
  const { simple } = form;
  const changed = rule === null || isChanged(form, first);
  // Only an own rule can be removed, and a preset that was changed can be as it came.
  const undoes = rule?.source === 'changed';
  const removes = rule?.source === 'own' || undoes;

  /** Leaves a page that has nothing more to show. Beside the list it starts anew, or under the new name. */
  const leave = (renamed?: string) => {
    if (!beside) return router.back();
    beside.drafts.delete(key);
    beside.done(renamed === undefined ? undefined : { page: 'rule', params: { name: renamed } });
  };

  const save = async () => {
    const settings = settingsOf(form, rule?.settings.when);
    if (typeof settings === 'string') return setMissing(settings);
    const done = `${clean(settings.name)} was saved`;
    await saving.act({ type: 'setRule', before: name, rule: settings }, done, () => leave(settings.name));
  };
  const remove = async () => {
    if (name === null) return;
    const done = undoes ? `${shown} is as before` : `${shown} was removed`;
    await removal.act({ type: 'removeRule', name }, done, () => leave());
  };
  const switchIt = async (on: boolean) => {
    if (!rule || name === null) return;
    setSwitched({ of: rule, on });
    if (!(await toggle.act({ type: 'switchRule', name, on }))) setSwitched(null);
  };
  const moveLimit = (value: number) => {
    if (!simple) return change({ when: withLimit(form.when, value) });
    change(withSimple({ ...simple, number: typedNumber(simple.what, value, simple.unit) }));
  };

  const words = sentenceOf(form, scale);
  const wrong: Part[] =
    missing && simple && missing === problemOf(simple) ? [missing.startsWith('Say which') ? 'which' : 'number'] : [];
  const nameField = (
    <Field label="Name" value={form.name} onChangeText={(name) => change({ name })} maxLength={60} autoCapitalize="none" />
  );

  return (
    <MachinePage
      title={shown}
      state={state}
      form
      actions={
        // Beside the list the switch of its row is there.
        rule && may && !beside ? (
          <Switch on={switched?.of === rule ? switched.on : rule.on} label={`${shown}, rule`} onChange={switchIt} />
        ) : undefined
      }
    >
      <Stage>
        <RuleStage
          form={form}
          rule={rule}
          recorded={recorded}
          onLimit={may ? moveLimit : undefined}
          onHold={setMoving}
        />
      </Stage>
      <Sheet style={styles.sheet}>
        <View>
          {toggle.problem ? <Result kind="wrong" text={toggle.problem} /> : null}
          {simple ? null : (
            <View>
              <Field
                label="Condition as text"
                value={form.when}
                onChangeText={(when) => change({ when })}
                code
                multiline
                maxLength={2000}
                wrong={saving.problem ?? undefined}
              />
              {parse(form.when) ? null : (
                <Text kind="secondLine" color="textQuiet" style={styles.note}>
                  The choices cannot show this condition, so it can only be changed as text.
                </Text>
              )}
            </View>
          )}
          <Sentence
            words={simple ? words : [{ text: 'When it holds', part: null }, ...words]}
            open={moving ? 'number' : part}
            wrong={wrong}
            severity={form.severity}
            onPress={setPart}
          />
          {missing ? <Result kind="wrong" text={missing} /> : null}
          {name === null ? nameField : null}
          <FoldRow title="More" second={moreLine(form)} open={more} onPress={() => setMore(!more)} />
          {more ? (
            <View>
              {rule?.source === 'own' ? nameField : null}
              <Field
                label="Time between two messages about the same thing"
                value={form.cooldown}
                onChangeText={(cooldown) => change({ cooldown })}
                placeholder="1h"
                autoCapitalize="none"
                maxLength={20}
              />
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
                maxLength={500}
              />
              {simple ? (
                <View style={styles.button}>
                  <Button kind="quiet" label="Type it as text instead" onPress={() => change({ simple: null })} />
                </View>
              ) : null}
            </View>
          ) : null}
          {saving.problem && simple ? <Result kind="wrong" text={saving.problem} /> : null}
          {may ? (
            <View style={styles.buttons}>
              <Button label="Save" off={!changed} working={saving.busy} onPress={save} />
              {removes ? (
                <Button
                  kind="dangerQuiet"
                  icon={undoes ? 'restart' : 'remove'}
                  label={undoes ? 'Undo the changes' : 'Remove rule'}
                  onPress={() => setAsking(true)}
                />
              ) : null}
            </View>
          ) : (
            <MayNot missing="alerts" state={state} />
          )}
          {recorded ? null : <NotRecorded when={form.when} />}
          {rule === null && simple?.what.startsWith('process') ? (
            <Text kind="secondLine" color="textQuiet" style={styles.note}>
              The history has no numbers for processes, so it cannot say how often this rule would have fired. The rule
              works all the same.
            </Text>
          ) : null}
        </View>
      </Sheet>
      <RuleSheet part={part} form={form} state={state} onChange={change} onClose={() => setPart(null)} />
      <SheetOverPage
        visible={asking}
        title={undoes ? `Undo the changes of ${shown}?` : `Remove ${shown}?`}
        onClose={() => setAsking(false)}
      >
        <Question
          text={
            removal.problem ??
            `On ${machine.name}. ${
              undoes
                ? 'The rule is then the one that comes with Pocketop, and it is on.'
                : 'To only pause the rule, switch it off instead.'
            }`
          }
          action={{
            label: undoes ? 'Undo the changes' : 'Remove',
            kind: 'danger',
            working: removal.busy,
            onPress: remove,
          }}
          onCancel={() => setAsking(false)}
        />
      </SheetOverPage>
    </MachinePage>
  );
}

const styles = StyleSheet.create({
  sheet: { marginTop: space.inner },
  sentence: { paddingHorizontal: space.margin, paddingBottom: space.margin },
  note: { paddingHorizontal: space.margin, paddingTop: space.inner },
  button: { paddingHorizontal: space.margin, paddingTop: space.inner },
  buttons: { paddingHorizontal: space.margin, paddingTop: space.margin, gap: space.inner },
});
