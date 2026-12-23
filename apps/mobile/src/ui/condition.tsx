// The condition of an alert rule, put together from choices.
import {
  AREAS,
  COMPARE,
  EMPTY,
  isState,
  meaning,
  NAMES,
  parse,
  suggest,
  unitsOf,
  watch,
  WATCHED,
  watchedBy,
  type Simple,
  type Thing,
} from '../lib/condition.ts';
import { withSimple, type RuleForm } from '../lib/rules.ts';
import { useMachineState } from '../machines.ts';
import { Button, Card, Choice, Field, Text } from './kit.tsx';
import { useEntry } from './machine.tsx';

type Condition = Pick<RuleForm, 'when' | 'simple'>;

export function ConditionFields({ when, simple, onChange }: Condition & { onChange: (next: Condition) => void }) {
  if (simple) {
    return (
      <Card title="Condition">
        <Parts simple={simple} onChange={(next) => onChange(withSimple(next))} />
        <Button label="Type it as text instead" onPress={() => onChange({ when, simple: null })} />
      </Card>
    );
  }
  const parts = when.trim() ? parse(when) : EMPTY;
  return (
    <Card title="Condition">
      <Field
        label="Condition as text"
        value={when}
        onChangeText={(when) => onChange({ when, simple: null })}
        placeholder="disk.used_percent > 90 and disk.free_bytes < 5GB"
        autoCapitalize="none"
        multiline
        submitBehavior="blurAndSubmit"
      />
      {parts ? (
        <Button label="Choose instead of typing" onPress={() => onChange({ when, simple: parts })} />
      ) : (
        <Text size="small" color="muted">
          The choices cannot show this condition, so it can only be changed as text.
        </Text>
      )}
    </Card>
  );
}

function Parts({ simple, onChange }: { simple: Simple; onChange: (simple: Simple) => void }) {
  const { what, compare, number, unit } = simple;
  const { area, label, thing } = watchedBy(simple);
  const values = WATCHED.filter((watched) => watched.area === area);
  const units = unitsOf(what);
  const compares = Object.keys(COMPARE) as (keyof typeof COMPARE)[];
  const mean = meaning(what);
  return (
    <>
      <Text size="small" color="muted">
        What to watch
      </Text>
      <Choice
        label="What to watch"
        options={AREAS}
        value={area}
        onChange={(area) => onChange(watch(simple, WATCHED.find((watched) => watched.area === area)!.name))}
      />
      {values.length > 1 ? (
        <>
          <Text size="small" color="muted">
            Which value
          </Text>
          <Choice
            label="Which value"
            options={values.map(({ label }) => label)}
            value={label}
            onChange={(label) => onChange(watch(simple, values.find((watched) => watched.label === label)!.name))}
          />
        </>
      ) : null}
      {isState(what) ? null : (
        <>
          <Text size="small" color="muted">
            Alert when it is
          </Text>
          <Choice
            label="Compare"
            options={compares}
            value={compares.find((name) => COMPARE[name] === compare) ?? null}
            onChange={(name) => onChange({ ...simple, compare: COMPARE[name] })}
          />
          <Field
            label={mean ? `Number, in ${mean}` : 'Number'}
            value={number}
            onChangeText={(number) => onChange({ ...simple, number })}
            keyboardType="numeric"
          />
          {units.length > 0 ? (
            <>
              <Text size="small" color="muted">
                {what.endsWith('rate') ? 'Unit, per second' : 'Unit'}
              </Text>
              <Choice
                label="Unit"
                options={units}
                value={unit}
                onChange={(unit) => onChange({ ...simple, unit })}
              />
            </>
          ) : null}
        </>
      )}
      {thing ? (
        <Which
          thing={thing}
          needed={what.endsWith('stopped')}
          value={simple.which}
          onChange={(which) => onChange({ ...simple, which })}
        />
      ) : null}
    </>
  );
}

/** The name can be typed, because what it stands for may not be there right now. */
function Which({
  thing,
  needed,
  value,
  onChange,
}: {
  thing: Thing;
  needed: boolean;
  value: string;
  onChange: (name: string) => void;
}) {
  const { connection } = useEntry();
  const { needs, of } = NAMES[thing];
  const names = suggest(of(useMachineState(connection, needs).live), value);
  return (
    <>
      <Field
        label={needed ? `Which ${thing}` : `Which ${thing}. Empty for each one on its own`}
        value={value}
        onChangeText={onChange}
        autoCapitalize="none"
      />
      {names.length > 0 ? (
        <Choice label="Names to choose from" options={names} value={value} onChange={onChange} />
      ) : null}
    </>
  );
}
