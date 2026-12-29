// The sheets behind the words of a rule: what to watch, which one, above or below, the number, how
// long, how bad it is and who gets a message.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Needs } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import {
  COMPARE,
  isState,
  meaning,
  NAMES,
  same,
  suggest,
  unitsOf,
  watch,
  watchable,
  WATCHED,
  watchedBy,
  type Simple,
} from '@pocketop/client/condition.ts';
import type { State } from '@pocketop/client/connection.ts';
import { periodMs } from '@pocketop/client/format.ts';
import { batteryName } from '@pocketop/client/measures.ts';
import { needsOf } from '@pocketop/client/readings.ts';
import { kindLabel } from '@pocketop/client/receivers.ts';
import { withSimple, type RuleForm } from '@pocketop/client/rules.ts';
import { capital } from '@pocketop/client/said.ts';
import { LASTING, nameOf, type Part } from '@pocketop/client/sentence.ts';
import { optionValue } from '@pocketop/client/watching.ts';

import { useMachineState } from '../machines.ts';
import { useSettings } from '../settings.ts';
import { CheckRow, Field, OptionRow } from './alerts.tsx';
import { Button, Chip, Segments } from './button.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { SheetOverPage } from './sheet.tsx';
import { space } from './theme.ts';
import { Says } from './waiting.tsx';

/** More names than this are found by typing. */
const MOST_NAMES = 20;

/** What to stream to show the values of one area. */
const AREA_NEEDS: Record<string, Partial<Needs>> = Object.fromEntries(
  WATCHED.map(({ area }) => [
    area,
    needsOf(
      WATCHED.filter((one) => one.area === area).map(({ name }) =>
        isState(name)
          ? { which: '', tests: [], state: name }
          : { which: '', tests: [{ what: name, compare: '>' as const, limit: 0 }], state: null },
      ),
    ),
  ]),
);

type Props = {
  form: RuleForm;
  state: State;
  onChange: (parts: Partial<RuleForm>) => void;
  onClose: () => void;
};

function titleOf(part: Part, { simple }: RuleForm): string {
  switch (part) {
    case 'what':
      return 'What to watch';
    case 'which':
      return `Which ${simple ? watchedBy(simple).thing : ''}`;
    case 'compare':
      return 'Above or below';
    case 'number':
      return simple ? nameOf(simple.what) : '';
    case 'lasting':
      return 'How long it must be like that';
    case 'severity':
      return 'How bad it is';
    case 'notify':
      return 'Who gets a message';
  }
}

/** Shows the sheet of one part, or none. */
export function RuleSheet({ part, ...props }: Props & { part: Part | null }) {
  // The sheet keeps what it showed while it leaves.
  const [last, setLast] = useState(part);
  if (part && part !== last) setLast(part);
  if (!last) return null;
  const { form } = props;
  const { simple } = form;
  return (
    <SheetOverPage visible={part !== null} title={titleOf(last, form)} onClose={props.onClose}>
      {last === 'lasting' ? <Lasting {...props} /> : null}
      {last === 'severity' ? <HowBad {...props} /> : null}
      {last === 'notify' ? <Who {...props} /> : null}
      {simple && last === 'what' ? <What {...props} simple={simple} /> : null}
      {simple && last === 'which' ? <Which {...props} simple={simple} /> : null}
      {simple && last === 'compare' ? <HowItCompares {...props} simple={simple} /> : null}
      {simple && last === 'number' ? <HowMuch {...props} simple={simple} /> : null}
    </SheetOverPage>
  );
}

type OfSimple = Props & { simple: Simple };

function What({ simple, state, onChange, onClose }: OfSimple) {
  const { connection } = useEntry();
  const { scale } = useSettings();
  const [area, setArea] = useState(() => watchedBy(simple).area);
  const { live } = useMachineState(connection, AREA_NEEDS[area]);
  const all = watchable(state.level);
  return (
    <View>
      <View style={styles.chips} accessibilityRole="radiogroup">
        {[...new Set(all.map((one) => one.area))].map((name) => (
          <Chip key={name} label={name} chosen={name === area} onPress={() => setArea(name)} />
        ))}
      </View>
      {all
        .filter((one) => one.area === area)
        .map(({ name, label, thing }) => (
          <OptionRow
            key={name}
            title={label}
            value={optionValue(live, name, thing === watchedBy(simple).thing ? simple.which : '', scale)}
            chosen={name === simple.what}
            onPress={() => {
              if (name !== simple.what) onChange(withSimple(watch(simple, name)));
              onClose();
            }}
          />
        ))}
    </View>
  );
}

function Which({ simple, onChange, onClose }: OfSimple) {
  const { connection } = useEntry();
  const { scale } = useSettings();
  const { thing } = watchedBy(simple);
  const { live } = useMachineState(connection, thing ? NAMES[thing].needs : undefined);
  const [typed, setTyped] = useState('');
  if (!thing) return null;
  const { what, which, compare } = simple;
  const names = suggest(NAMES[thing].of(live), typed, MOST_NAMES);
  // A rule about something that stopped needs to say which, and so does "below" for processes.
  const mayBeAny = !what.endsWith('stopped') && !(thing === 'process' && compare.startsWith('<'));
  const choose = (name: string) => {
    onChange(withSimple({ ...simple, which: name }));
    onClose();
  };
  const now = (name: string) => {
    if (!isState(what)) return optionValue(live, what, name, scale);
    if (thing === 'container') return live.containers.find((one) => one.name === name)?.running ? 'Running' : 'Stopped';
    if (thing !== 'service') return undefined;
    return capital(clean(live.services.find((one) => same(one.name, name))?.state ?? ''));
  };
  return (
    <View>
      {mayBeAny ? (
        <OptionRow
          title="Each one on its own"
          second={`Every ${thing} gets its own alert`}
          chosen={!which}
          onPress={() => choose('')}
        />
      ) : null}
      {names.map((name) => (
        <OptionRow
          key={name}
          title={thing === 'battery' ? batteryName(name) || 'Battery' : clean(name)}
          value={now(name)}
          chosen={which !== '' && same(name, which)}
          onPress={() => choose(name)}
        />
      ))}
      <Field
        label="Or a name that is not there right now"
        value={typed}
        onChangeText={setTyped}
        placeholder={thing === 'disk' ? '/mnt/backup' : undefined}
        autoCapitalize="none"
        maxLength={200}
        onSubmitEditing={() => (typed.trim() ? choose(typed.trim()) : onClose())}
      />
      {typed.trim() ? (
        <View style={styles.button}>
          <Button label="Done" onPress={() => choose(typed.trim())} />
        </View>
      ) : null}
    </View>
  );
}

function HowItCompares({ simple, onChange, onClose }: OfSimple) {
  return (Object.keys(COMPARE) as (keyof typeof COMPARE)[]).map((words) => (
    <OptionRow
      key={words}
      title={words}
      chosen={COMPARE[words] === simple.compare}
      onPress={() => {
        onChange(withSimple({ ...simple, compare: COMPARE[words] }));
        onClose();
      }}
    />
  ));
}

function HowMuch({ simple, onChange, onClose }: OfSimple) {
  const [number, setNumber] = useState(simple.number);
  const [unit, setUnit] = useState(simple.unit);
  const units = unitsOf(simple.what);
  const done = () => {
    onChange(withSimple({ ...simple, number, unit }));
    onClose();
  };
  return (
    <View>
      {units.length > 0 ? (
        <View style={styles.units}>
          <Segments
            label="Unit"
            options={units.map((one) => (simple.what.endsWith('rate') ? `${one}/s` : one))}
            value={simple.what.endsWith('rate') ? `${unit}/s` : unit}
            onChange={(next) => setUnit(next.replace('/s', ''))}
          />
        </View>
      ) : null}
      <Field
        label={meaning(simple.what) ? `Number, in ${meaning(simple.what)}` : 'Number'}
        value={number}
        onChangeText={setNumber}
        inputMode="decimal"
        autoFocus
        maxLength={12}
        onSubmitEditing={done}
      />
      <View style={styles.button}>
        <Button label="Done" onPress={done} />
      </View>
    </View>
  );
}

function Lasting({ form, onChange, onClose }: Props) {
  // Nothing said means a minute for what stopped, so "At once" has to be said there.
  const atOnce = (form.simple?.what ?? form.when).trim().endsWith('stopped') ? '0s' : '';
  const chips = LASTING.map(({ label, value }) => ({ label, value: value || atOnce }));
  const known = chips.some(({ value }) => value === form.lasting);
  const [typed, setTyped] = useState(known ? '' : form.lasting);
  const [wrong, setWrong] = useState<string | null>(null);
  const choose = (lasting: string) => {
    onChange({ lasting });
    onClose();
  };
  const done = () => {
    const text = typed.trim();
    if (!text) return onClose();
    if (periodMs(text) === null) return setWrong(`“${text}” is no time. Write it like 30s, 5m, 2h or 1d.`);
    choose(text);
  };
  return (
    <View>
      <View style={styles.chips} accessibilityRole="radiogroup">
        {chips.map(({ label, value }) => (
          <Chip key={label} label={label} chosen={!typed && value === form.lasting} onPress={() => choose(value)} />
        ))}
      </View>
      <Field
        label="Or write it, such as 30s, 5m or 2h"
        value={typed}
        onChangeText={(text) => {
          setTyped(text);
          setWrong(null);
        }}
        autoCapitalize="none"
        maxLength={20}
        onSubmitEditing={done}
        wrong={wrong ?? undefined}
      />
      <View style={styles.button}>
        <Button label="Done" onPress={done} />
      </View>
    </View>
  );
}

const SEVERITIES = [
  ['info', 'Listed last, waits for the end of the quiet hours'],
  ['warning', 'The usual one, waits for the end of the quiet hours'],
  ['critical', 'Listed first, is sent during the quiet hours too'],
] as const;

function HowBad({ form, onChange, onClose }: Props) {
  return SEVERITIES.map(([severity, second]) => (
    <OptionRow
      key={severity}
      title={severity}
      second={second}
      severity={severity}
      chosen={form.severity === severity}
      onPress={() => {
        onChange({ severity });
        onClose();
      }}
    />
  ));
}

function Who({ form, state, onChange, onClose }: Props) {
  const { connection } = useEntry();
  const online = state.status === 'online';
  const receivers = useAnswer(`receivers ${state.edits}`, online, () => connection.receivers());
  const { notify } = form;
  const known = receivers.data?.map(({ name }) => name) ?? [];
  const names = [...new Set([...known, ...(notify ?? [])])];
  return (
    <View>
      <OptionRow
        title="The usual receivers"
        second="As the config file says, or all when it says nothing"
        chosen={notify === null}
        onPress={() => onChange({ notify: null })}
      />
      <OptionRow title="Only these" chosen={notify !== null} onPress={() => onChange({ notify: notify ?? known })} />
      {notify
        ? names.map((name) => {
            const kind = receivers.data?.find((one) => one.name === name)?.kind;
            return (
              <CheckRow
                key={name}
                name={kind ?? name}
                title={clean(name)}
                second={kind ? clean(kindLabel(kind)) : undefined}
                checked={notify.includes(name)}
                onChange={(on) => onChange({ notify: on ? [...notify, name] : notify.filter((other) => other !== name) })}
              />
            );
          })
        : null}
      {receivers.error ? <Says text={cleanText(receivers.error, 300)} /> : null}
      {receivers.data?.length === 0 ? (
        <Says text="There is no receiver yet, so nobody gets a message. Add one under Receivers." />
      ) : notify?.length === 0 ? (
        <Says text="None is chosen, so nobody gets a message." />
      ) : null}
      <View style={styles.button}>
        <Button label="Done" onPress={onClose} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  chips: { flexDirection: 'row', flexWrap: 'wrap', gap: 3, rowGap: space.inner, paddingHorizontal: space.margin, paddingBottom: space.mark },
  units: { paddingHorizontal: space.margin, paddingBottom: space.inner },
  button: { paddingHorizontal: space.margin, paddingTop: space.inner },
});
