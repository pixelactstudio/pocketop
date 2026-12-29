// The fields of a form, each with its label and why its value will not do. The browser's own
// elements do the work: put the fields in `<form className="form">`.
import { type InputHTMLAttributes, type ReactNode, useId } from 'react';

type About = {
  label: string;
  /** Why the value will not do. */
  error?: string | null;
  /** What helps to fill it in. */
  hint?: ReactNode;
};

type Ids = { id: string; 'aria-invalid'?: true; 'aria-describedby'?: string };

function Field({ label, error, hint, children }: About & { children: (ids: Ids) => ReactNode }) {
  const id = useId();
  const said = error ? `${id}-error` : hint ? `${id}-hint` : undefined;
  return (
    <div className="form-field">
      <label htmlFor={id}>{label}</label>
      {children({ id, 'aria-invalid': error ? true : undefined, 'aria-describedby': said })}
      {error ? (
        <p id={said} className="problem">
          {error}
        </p>
      ) : hint ? (
        <p id={said} className="quiet">
          {hint}
        </p>
      ) : null}
    </div>
  );
}

type Value = { value: string; onChange: (value: string) => void };

type Input = Omit<InputHTMLAttributes<HTMLInputElement>, keyof Value | 'id' | 'className'>;

export const TextField = ({ label, error, hint, value, onChange, ...input }: About & Value & Input) => (
  <Field label={label} error={error} hint={hint}>
    {(ids) => (
      <input
        type="text"
        autoComplete="off"
        spellCheck={false}
        {...input}
        {...ids}
        className="input"
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    )}
  </Field>
);

/**
 * A number as typed, with what it counts behind it. With `units`, the unit is chosen too, such as
 * "MB" and "GB".
 */
export const NumberField = ({
  label,
  error,
  hint,
  value,
  onChange,
  unit,
  units,
  onUnit,
  ...input
}: About & Value & Input & { unit?: string; units?: readonly string[]; onUnit?: (unit: string) => void }) => (
  <Field label={label} error={error} hint={hint}>
    {(ids) => (
      <span className="with-unit">
        <input
          type="text"
          inputMode="decimal"
          autoComplete="off"
          {...input}
          {...ids}
          className="input number-input"
          value={value}
          onChange={(event) => onChange(event.target.value)}
        />
        {units && onUnit ? (
          <select className="input" aria-label={`Unit of ${label}`} value={unit} onChange={(event) => onUnit(event.target.value)}>
            {units.map((one) => (
              <option key={one}>{one}</option>
            ))}
          </select>
        ) : (
          <span className="quiet">{unit}</span>
        )}
      </span>
    )}
  </Field>
);

export const SelectField = <K extends string>({
  label,
  error,
  hint,
  value,
  onChange,
  options,
  disabled,
}: About & {
  value: K;
  onChange: (value: NoInfer<K>) => void;
  /** The values and their words, in this order. */
  options: Record<K, string>;
  disabled?: boolean;
}) => (
  <Field label={label} error={error} hint={hint}>
    {(ids) => (
      <select {...ids} className="input" disabled={disabled} value={value} onChange={(event) => onChange(event.target.value as K)}>
        {(Object.keys(options) as K[]).map((one) => (
          <option key={one} value={one}>
            {options[one]}
          </option>
        ))}
      </select>
    )}
  </Field>
);

/** On or off, the whole line is the label. */
export function SwitchField({
  label,
  hint,
  checked,
  onChange,
  disabled,
}: {
  label: string;
  hint?: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}) {
  const id = useId();
  return (
    <div className="form-field">
      <label className="switch-line">
        <span>{label}</span>
        <input
          type="checkbox"
          role="switch"
          className="toggle"
          disabled={disabled}
          aria-describedby={hint ? id : undefined}
          checked={checked}
          onChange={(event) => onChange(event.target.checked)}
        />
      </label>
      {hint ? (
        <p id={id} className="quiet">
          {hint}
        </p>
      ) : null}
    </div>
  );
}

/** A time of day as `HH:MM`. */
export const TimeField = ({ label, error, hint, value, onChange, disabled }: About & Value & { disabled?: boolean }) => (
  <Field label={label} error={error} hint={hint}>
    {(ids) => (
      <input {...ids} type="time" className="input time-input" disabled={disabled} value={value} onChange={(event) => onChange(event.target.value)} />
    )}
  </Field>
);
