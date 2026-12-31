// The form of one alert rule, new or changed: what is watched, the limit, how long, how bad it is and
// who gets a message.
import { SEVERITIES, SOURCES } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import {
  asksFailing,
  COMPARE,
  type Compare,
  limitOf,
  meaning,
  NAMES,
  parse,
  same,
  type Simple,
  unitsOf,
  watch,
  watchable,
  watchedBy,
} from '@pocketop/client/condition.ts';
import { batteryName } from '@pocketop/client/measures.ts';
import { formOf, isChanged, type RuleForm, settingsOf, withSimple } from '@pocketop/client/rules.ts';
import { capital } from '@pocketop/client/said.ts';
import { LASTING, sentenceOf } from '@pocketop/client/sentence.ts';
import { optionValue, typedNumber, withLimit } from '@pocketop/client/watching.ts';
import type { AlertRule, RuleSettings } from '@pocketop/protocol';
import { useNavigate } from '@tanstack/react-router';
import { useId, useState } from 'react';

import { useScreen } from '../context.ts';
import { Icon } from '../parts.tsx';
import { Chips } from '../parts/controls.tsx';
import { DetailHead } from '../parts/detail.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { NumberField, SelectField, TextField } from '../parts/form.tsx';
import { Facts } from '../parts/rows.tsx';
import { Command, NotAllowed, useMay } from '../parts/states.tsx';
import { say } from '../parts/toast.tsx';
import { type Scale, useScale } from '../prefs.ts';
import { useWatch } from '../use.ts';
import { said, useReceivers } from './data.ts';
import { RuleHistory } from './rule-history.tsx';

/** A name that is not in the list. No thing has it. */
const OTHER = '\u0001';

/** The rule in one sentence, as the app reads it back. */
const readBack = (form: RuleForm, scale: Scale) => {
  const words = sentenceOf(form, scale)
    // What is not filled in yet is left open, and does not read as a word of the sentence.
    .map(({ text, part }) =>
      (part === 'number' && text === 'number') || (part === 'which' && text === 'name') ? '…' : part === 'severity' ? `${text} message` : text,
    )
    .join(' ')
    .replace(/ send (an?) /, ', send $1 ');
  // A written condition has no words of its own.
  return form.simple ? words : `When ${form.when.trim() || '…'} ${words}`;
};

const sameSettings = (a: RuleSettings | null, b: RuleSettings | null) => JSON.stringify(a) === JSON.stringify(b);

/** Which disk, process and so on. */
function Which({ simple, onChange }: { simple: Simple; onChange: (which: string) => void }) {
  const { state } = useScreen();
  const id = useId();
  const thing = watchedBy(simple).thing!;
  useWatch(NAMES[thing].needs);
  const { what, which, compare } = simple;
  const names = [...new Set(NAMES[thing].of(state.live))].filter(Boolean).sort();
  // `same` takes `/` for the empty name.
  const known = which ? names.find((name) => same(name, which)) : undefined;
  const [isTyped, setTyped] = useState(false);
  // A rule about something that stopped needs to say which, and so does "below" for processes.
  const mayBeAny = !what.endsWith('stopped') && !(thing === 'process' && compare.startsWith('<'));
  const label = (name: string) => (thing === 'battery' ? batteryName(name) || 'Battery' : clean(name));
  const chosen = isTyped ? OTHER : (known ?? (which || ''));
  return (
    <>
      <div className="form-field">
        <label htmlFor={id}>{`Which ${thing}`}</label>
        <select
          id={id}
          className="input"
          value={chosen}
          onChange={(event) => {
            setTyped(event.target.value === OTHER);
            onChange(event.target.value === OTHER ? '' : event.target.value);
          }}
        >
          {mayBeAny ? <option value="">Each one on its own</option> : <option value="" disabled>{`Choose a ${thing}`}</option>}
          {which && !known && !isTyped ? <option value={which}>{`${clean(which)}, not there now`}</option> : null}
          {names.map((name) => (
            <option key={name} value={name}>
              {label(name)}
            </option>
          ))}
          <option value={OTHER}>Another name…</option>
        </select>
      </div>
      {isTyped ? (
        <TextField label={`Name of the ${thing}`} value={which} onChange={onChange} maxLength={200} autoFocus />
      ) : null}
    </>
  );
}

/** What is watched and compared with what. */
function Condition({ simple, onChange }: { simple: Simple; onChange: (simple: Simple) => void }) {
  const { state } = useScreen();
  const scale = useScale();
  const id = useId();
  const all = watchable(state.level);
  const { what, which, compare, number, unit } = simple;
  const isState = what.includes(' ') || asksFailing({ what, compare, limit: limitOf(simple) });
  const units = unitsOf(what);
  const shown = (one: string) => (what.endsWith('rate') ? `${one}/s` : one);
  const now = !isState && !watchedBy(simple).thing ? optionValue(state.live, what, which, scale) : undefined;
  return (
    <>
      <div className="form-field">
        <label htmlFor={id}>What to watch</label>
        <select id={id} className="input" value={what} onChange={(event) => onChange(watch(simple, event.target.value))}>
          {[...new Set(all.map((one) => one.area))].map((area) => (
            <optgroup key={area} label={area}>
              {all
                .filter((one) => one.area === area)
                .map((one) => (
                  <option key={one.name} value={one.name}>
                    {`${area}: ${one.label}`}
                  </option>
                ))}
            </optgroup>
          ))}
        </select>
      </div>
      {watchedBy(simple).thing ? <Which key={what} simple={simple} onChange={(which) => onChange({ ...simple, which })} /> : null}
      {isState ? null : (
        <>
          <SelectField<Compare>
            label="When it is"
            value={compare}
            onChange={(compare) => onChange({ ...simple, compare })}
            options={Object.fromEntries(Object.entries(COMPARE).map(([words, sign]) => [sign, words])) as Record<Compare, string>}
          />
          <NumberField
            label="Limit"
            value={number}
            onChange={(number) => onChange({ ...simple, number })}
            unit={units.length ? shown(unit) : meaning(what)}
            units={units.length ? units.map(shown) : undefined}
            onUnit={units.length ? (next) => onChange({ ...simple, unit: next.replace('/s', '') }) : undefined}
            hint={now ? `Now ${now}` : undefined}
            maxLength={12}
          />
        </>
      )}
    </>
  );
}

function Who({ notify, onChange }: { notify: string[] | null; onChange: (notify: string[] | null) => void }) {
  const receivers = useReceivers();
  const known = receivers.data?.map(({ name }) => name) ?? [];
  const names = [...new Set([...known, ...(notify ?? [])])];
  return (
    <>
      <SelectField
        label="Message to"
        value={notify === null ? 'usual' : 'these'}
        onChange={(next) => onChange(next === 'usual' ? null : known)}
        options={{ usual: 'The usual receivers', these: 'Only these' }}
        hint={notify === null ? 'As the config file says, or all when it says nothing.' : undefined}
      />
      {notify === null ? null : (
        <fieldset className="alerts-checks">
          <legend className="sr">Receivers of this rule</legend>
          {names.map((name) => (
            <label key={name}>
              <input
                type="checkbox"
                checked={notify.includes(name)}
                onChange={(event) =>
                  onChange(event.target.checked ? [...notify, name] : notify.filter((other) => other !== name))
                }
              />
              <span>{clean(name)}</span>
            </label>
          ))}
        </fieldset>
      )}
      {receivers.data?.length === 0 ? (
        <p className="quiet">There is no receiver yet, so nobody gets a message.</p>
      ) : notify?.length === 0 ? (
        <p className="quiet">None is chosen, so nobody gets a message.</p>
      ) : null}
    </>
  );
}

/** A rule from the config file, or one that this browser may not change. */
export function ReadOnly({ rule }: { rule: AlertRule }) {
  const { when, severity, lasting, cooldown, except, message } = rule.settings;
  const scale = useScale();
  const name = capital(clean(rule.settings.name));
  return (
    <>
      <DetailHead title={name} second={[SOURCES[rule.source], !rule.on && 'off'].filter(Boolean).join(', ')} />
      <p className="alerts-sentence">{readBack(formOf(rule.settings), scale)}</p>
      <RuleHistory form={formOf(rule.settings)} rule={rule} />
      <Facts
        rows={[
          ['Condition', cleanText(when, 500)],
          ['How long', lasting ?? 'As usual'],
          ['Severity', capital(severity)],
          ['Message to', rule.goesTo.map(clean).join(', ') || 'Nobody'],
          ['Time between messages', cooldown ?? '1h'],
          ['Leaves out', except.map(clean).join(', ') || 'Nothing'],
          message ? (['Own text', cleanText(message, 200)] as const) : null,
        ]}
      />
      {rule.source === 'file' ? (
        <div className="note">
          <p>This rule is in the config file and can only be changed there. This shows where the file is:</p>
          <Command text="pocketop config path" />
        </div>
      ) : (
        <NotAllowed right="alerts" />
      )}
    </>
  );
}

export function RuleEditor({
  rule,
  isRemoved = false,
  filled,
}: {
  /** Null for a new one. */
  rule: AlertRule | null;
  /** Somebody removed it while it was open. */
  isRemoved?: boolean;
  /** What a page that offers "Alert me" filled in. */
  filled?: RuleForm | null;
}) {
  const { machine, connection, online } = useScreen();
  const scale = useScale();
  const may = useMay('alerts');
  const navigate = useNavigate();
  /** The settings that the form began with, to see what somebody else did meanwhile. */
  const [base, setBase] = useState(rule?.settings ?? null);
  const [form, setForm] = useState<RuleForm>(() => filled ?? formOf(base));
  const [theirs, setTheirs] = useState<RuleSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [isMissed, setMissed] = useState(false);
  const isGone = isRemoved || isMissed;
  const [switched, setSwitched] = useState<{ of: AlertRule; on: boolean } | null>(null);
  const isNew = !base;
  const dirty = isNew || isChanged(form, formOf(base));

  const adopt = (settings: RuleSettings) => {
    setBase(settings);
    setForm(formOf(settings));
    setTheirs(null);
  };
  const [seen, setSeen] = useState(rule?.settings ?? null);
  if (rule && !sameSettings(rule.settings, seen)) {
    setSeen(rule.settings);
    if (sameSettings(rule.settings, base)) setTheirs(null);
    else if (dirty) setTheirs(rule.settings);
    else adopt(rule.settings);
  }

  const change = (parts: Partial<RuleForm>) => {
    setForm((form) => ({ ...form, ...parts }));
    setProblem(null);
  };
  const moveLimit = (value: number) => {
    const { simple } = form;
    if (!simple) return change({ when: withLimit(form.when, value) });
    change(withSimple({ ...simple, number: typedNumber(simple.what, value, simple.unit) }));
  };
  const open = (name: string) =>
    navigate({ to: '/machines/$id/alerts/rules/$name', params: { id: machine.id, name }, replace: true, resetScroll: false });

  /** `force` saves over what somebody else did. */
  const save = async (force = false) => {
    const settings = settingsOf(form, base?.when);
    if (typeof settings === 'string') return setProblem(settings);
    if (busy) return;
    setBusy(true);
    setProblem(null);
    try {
      // The protocol has no version for rules, so this looks again right before it saves.
      const before = base && !isGone ? base.name : null;
      if (before !== null && !force) {
        const current = (await connection.rules()).find((one) => one.settings.name === before);
        if (!current) return setMissed(true);
        if (!sameSettings(current.settings, base)) return setTheirs(current.settings);
      }
      await connection.act({ type: 'setRule', before, rule: settings });
      adopt(settings);
      setMissed(false);
      say(`${clean(settings.name)} was saved`);
      await open(settings.name);
    } catch (error) {
      setProblem(`${clean(machine.name)} did not accept it: ${said(error)}`);
    } finally {
      setBusy(false);
    }
  };

  const name = base?.name ?? '';
  const title = isNew ? 'New rule' : capital(clean(name));
  const { simple } = form;
  const undoes = rule?.source === 'changed';
  const removes = !isGone && (rule?.source === 'own' || undoes);
  const remove = () =>
    askFirst({
      title: undoes ? `Undo the changes of ${clean(name)}?` : `Remove ${clean(name)}?`,
      text: `On ${clean(machine.name)}. ${undoes ? 'The rule is then the one that comes with Pocketop, and it is on.' : 'To only pause the rule, switch it off instead.'}`,
      action: undoes ? 'Undo the changes' : 'Remove',
      working: undoes ? 'Undoing…' : 'Removing…',
      danger: true,
      done: undoes ? `${clean(name)} is as before` : `${clean(name)} was removed`,
      run: async () => {
        await connection.act({ type: 'removeRule', name });
        // As it comes with Pocketop, it stays under its name.
        if (undoes) {
          const back = (await connection.rules()).find((one) => one.settings.name === name);
          if (back) adopt(back.settings);
        } else await navigate({ to: '/machines/$id/alerts/rules', params: { id: machine.id }, replace: true });
      },
    });
  const isOn = switched && switched.of === rule ? switched.on : !!rule?.on;
  const switchIt = (on: boolean) => {
    if (!rule) return;
    setSwitched({ of: rule, on });
    connection.act({ type: 'switchRule', name, on }).catch((error: unknown) => {
      setSwitched(null);
      setProblem(`${clean(machine.name)} did not accept it: ${said(error)}`);
    });
  };

  const atOnce = (simple?.what ?? form.when).trim().endsWith('stopped') ? '0s' : '';
  const lasting = Object.fromEntries(LASTING.map(({ label, value }) => [value || atOnce, label]));
  const nameField = <TextField label="Name" value={form.name} onChange={(name) => change({ name })} maxLength={60} />;

  return (
    <>
      <DetailHead
        title={title}
        second={rule ? SOURCES[rule.source] : undefined}
        actions={
          rule && may && !isGone ? (
            <label className="alerts-on">
              <span className="quiet">{isOn ? 'On' : 'Off'}</span>
              <input
                type="checkbox"
                role="switch"
                className="toggle"
                aria-label={`${title}, rule`}
                disabled={!online}
                checked={isOn}
                onChange={(event) => switchIt(event.target.checked)}
              />
            </label>
          ) : undefined
        }
      />
      {isGone && base ? (
        <p className="alerts-problem" role="alert">
          Somebody removed this rule meanwhile. Saving makes it anew.
        </p>
      ) : null}
      {theirs ? (
        <div className="note" role="alert">
          <h3>Somebody else changed this rule</h3>
          <p className="quiet">
            Theirs: {readBack(formOf(theirs), scale)}
          </p>
          <div className="actions">
            <button className="button" onClick={() => adopt(theirs)}>
              Show theirs
            </button>
            <button className="button" disabled={!online} onClick={() => void save(true)}>
              Save mine over it
            </button>
          </div>
        </div>
      ) : null}
      <RuleHistory form={form} rule={rule} onLimit={may ? moveLimit : undefined} />
      <p className="alerts-sentence">{readBack(form, scale)}</p>
      <form
        className="form"
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        {isNew ? nameField : null}
        {simple ? (
          <Condition simple={simple} onChange={(simple) => change(withSimple(simple))} />
        ) : (
          <div className="form-field">
            <label htmlFor="alerts-when">Condition as text</label>
            <textarea
              id="alerts-when"
              className="input alerts-text"
              value={form.when}
              onChange={(event) => change({ when: event.target.value })}
              maxLength={2000}
              rows={3}
              spellCheck={false}
            />
            {parse(form.when) ? (
              <button type="button" className="button alerts-own" onClick={() => change({ simple: parse(form.when) })}>
                Show as choices
              </button>
            ) : (
              <p className="quiet">The choices cannot show this condition, so it can only be changed as text.</p>
            )}
          </div>
        )}
        <div className="form-field">
          <span className="alerts-label" aria-hidden="true">
            How long it must be like that
          </span>
          <Chips label="How long it must be like that" options={lasting} value={form.lasting} onChange={(lasting) => change({ lasting })} />
          <TextField
            label="Or write it, such as 30s, 5m or 2h"
            value={form.lasting}
            onChange={(lasting) => change({ lasting })}
            maxLength={20}
          />
        </div>
        <div className="form-field">
          <span className="alerts-label" aria-hidden="true">
            How bad it is
          </span>
          <Chips
            label="How bad it is"
            options={{ info: 'Info', warning: 'Warning', critical: 'Critical' }}
            value={form.severity}
            onChange={(severity) => change({ severity })}
          />
          <p className="quiet">{SEVERITIES.find(([one]) => one === form.severity)![1]}</p>
        </div>
        <Who notify={form.notify} onChange={(notify) => change({ notify })} />
        <details className="alerts-more">
          <summary>
            More <Icon name="unfold" size={16} />
          </summary>
          {!isNew && rule?.source === 'own' ? nameField : null}
          <TextField
            label="Time between two messages about the same thing"
            value={form.cooldown}
            onChange={(cooldown) => change({ cooldown })}
            placeholder="1h"
            maxLength={20}
          />
          <div className="form-field">
            <label htmlFor="alerts-except">Names to leave out, such as /mnt/backup. One per line</label>
            <textarea
              id="alerts-except"
              className="input alerts-text"
              value={form.except}
              onChange={(event) => change({ except: event.target.value })}
              rows={2}
              spellCheck={false}
            />
          </div>
          <TextField
            label="Own text of the message. {subject} and {value} are filled in"
            value={form.message}
            onChange={(message) => change({ message })}
            placeholder="The usual text"
            maxLength={500}
          />
          {simple ? (
            <button type="button" className="button alerts-own" onClick={() => change({ simple: null })}>
              Type the condition as text
            </button>
          ) : null}
        </details>
        {problem ? (
          <p className="alerts-problem" role="alert">
            {problem}
          </p>
        ) : null}
        {may ? (
          <div className="actions">
            <button className="button primary" disabled={!online || !dirty || !!theirs} aria-disabled={busy}>
              {busy ? 'Saving…' : 'Save'}
            </button>
            {removes ? (
              <button type="button" className="button danger" disabled={!online} onClick={remove}>
                {undoes ? 'Undo the changes' : 'Remove rule'}
              </button>
            ) : null}
          </div>
        ) : (
          <NotAllowed right="alerts" />
        )}
      </form>
    </>
  );
}
