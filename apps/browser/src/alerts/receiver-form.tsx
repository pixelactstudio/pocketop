// The settings of a receiver, of a new one or typed again. Addresses, tokens and passwords are only
// typed here: nothing keeps them, and the machine never sends them back.
import { clean } from '@pocketop/client/check.ts';
import { kindLabel, KINDS, knownKind, nameProblem, receiverOf, RECEIVERS, type Kind, type ReceiverField } from '@pocketop/client/receivers.ts';
import type { ReceiverInfo } from '@pocketop/protocol';
import { useNavigate } from '@tanstack/react-router';
import { useId, useState } from 'react';

import { useScreen } from '../context.ts';
import { SelectField, TextField } from '../parts/form.tsx';
import { say } from '../parts/toast.tsx';
import { said, useReceivers } from './data.ts';

function Field({ field, value, onChange }: { field: ReceiverField; value: string; onChange: (value: string) => void }) {
  const id = useId();
  const { label, placeholder, secret, input, lines } = field;
  if (lines) {
    return (
      <div className="form-field">
        <label htmlFor={id}>{label}</label>
        <textarea
          id={id}
          className="input alerts-text"
          placeholder={placeholder}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          rows={3}
          spellCheck={false}
          autoComplete="off"
        />
      </div>
    );
  }
  return (
    <TextField
      label={label}
      value={value}
      onChange={onChange}
      placeholder={placeholder}
      type={secret ? 'password' : 'text'}
      // So that the browser does not fill in the login of another page.
      autoComplete={secret ? 'new-password' : 'off'}
      inputMode={input}
      autoCapitalize="none"
    />
  );
}

export function ReceiverForm({ receiver, onDone }: { receiver: ReceiverInfo | null; onDone?: () => void }) {
  const { machine, connection, online } = useScreen();
  const navigate = useNavigate();
  const taken = useReceivers().data?.map(({ name }) => name) ?? [];
  const [name, setName] = useState('');
  const [wrongName, setWrongName] = useState<string | null>(null);
  const [kind, setKind] = useState<Kind>(() => knownKind(receiver?.kind ?? '') ?? 'ntfy');
  const [values, setValues] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const { fields } = RECEIVERS[kind];
  const isFilled = fields.every(({ key, optional }) => optional || values[key]?.trim());

  const save = async () => {
    const wrong = receiver ? null : nameProblem(name, taken);
    setWrongName(wrong);
    if (wrong || busy) return;
    const settings = receiverOf(kind, values);
    if (typeof settings === 'string') return setProblem(settings);
    const target = receiver?.name ?? name.trim();
    setBusy(true);
    setProblem(null);
    try {
      if (receiver) {
        // The protocol has no version for receivers, and the kind is all that can be compared.
        const current = (await connection.receivers()).find((one) => one.name === target);
        if (!current) return setProblem('Somebody removed this receiver meanwhile. Make it anew under Receivers.');
        if (current.kind !== receiver.kind) {
          return setProblem(`Somebody else changed this receiver meanwhile. It is a ${kindLabel(current.kind)} receiver now.`);
        }
      }
      await connection.act({ type: 'setReceiver', name: target, replace: receiver !== null, receiver: settings });
      setValues({});
      say(`${clean(target)} was ${receiver ? 'replaced' : 'added'}`);
      if (receiver) onDone?.();
      // To where it can be tested.
      else await navigate({ to: '/machines/$id/alerts/receivers/$name', params: { id: machine.id, name: target }, replace: true });
    } catch (error) {
      setProblem(`${clean(machine.name)} did not accept it: ${said(error)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <form
      className="form"
      autoComplete="off"
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      {receiver ? (
        <p className="quiet">
          The machine never sends addresses, tokens or passwords back, so the fields are empty. To change something, fill
          in all of them again: what you leave empty is removed.
        </p>
      ) : null}
      <SelectField<Kind>
        label="Kind"
        value={kind}
        onChange={(next) => {
          // A token for one service must not go to another.
          setKind(next);
          setValues({});
          setProblem(null);
        }}
        options={Object.fromEntries(KINDS.map((one) => [one, `${RECEIVERS[one].label}: ${RECEIVERS[one].about.toLowerCase()}`])) as Record<Kind, string>}
      />
      {receiver ? null : (
        <TextField
          label="Name"
          value={name}
          onChange={(text) => {
            setName(text);
            setWrongName(null);
          }}
          error={wrongName}
          maxLength={60}
          autoCapitalize="none"
        />
      )}
      {fields.map((field) => (
        <Field
          // A field that turns into another one would keep what the browser knows about it.
          key={`${kind} ${field.key}`}
          field={field}
          value={values[field.key] ?? ''}
          onChange={(text) => {
            setValues((values) => ({ ...values, [field.key]: text }));
            setProblem(null);
          }}
        />
      ))}
      {problem ? (
        <p className="alerts-problem" role="alert">
          {problem}
        </p>
      ) : null}
      <div className="actions">
        <button className="button primary" disabled={!online || (receiver !== null && !isFilled)} aria-disabled={busy}>
          {busy ? 'Saving…' : receiver ? 'Replace' : 'Add'}
        </button>
        {onDone ? (
          <button type="button" className="button" onClick={onDone}>
            Cancel
          </button>
        ) : null}
      </div>
    </form>
  );
}
