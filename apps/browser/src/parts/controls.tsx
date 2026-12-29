// Choosing what is shown: segments, chips and a search field.
import { RANGES, type Range } from '../graph.ts';
import { Icon } from '../parts.tsx';

type Choice<K extends string> = {
  /** For screen readers, such as "Time shown". */
  label: string;
  /** The values and their words, in this order. */
  options: Partial<Record<K, string>>;
  value: NoInfer<K>;
  onChange: (value: K) => void;
};

function Buttons<K extends string>({ label, options, value, onChange, className }: Choice<K> & { className: string }) {
  return (
    <div className={className} role="group" aria-label={label}>
      {(Object.keys(options) as K[]).map((one) => (
        <button key={one} aria-pressed={one === value} onClick={() => onChange(one)}>
          {options[one]}
        </button>
      ))}
    </div>
  );
}

/** A choice between a few that belong together, in one pill. */
export const Segmented = <K extends string>(choice: Choice<K>) => <Buttons {...choice} className="segment" />;

/** A choice of what a screen shows, the chosen one white. Links in `<nav className="chips">` look the same. */
export const Chips = <K extends string>(choice: Choice<K>) => <Buttons {...choice} className="chips" />;

/** The time that a recorded graph shows. */
export function Ranges({
  value,
  onChange,
  ranges = ['1h', '24h', '7d'],
}: {
  value: Range;
  onChange: (value: Range) => void;
  ranges?: Range[];
}) {
  const options = Object.fromEntries(ranges.map((range) => [range, RANGES[range].button])) as Partial<Record<Range, string>>;
  return <Segmented label="Time shown" options={options} value={value} onChange={onChange} />;
}

export const SearchField = ({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => void }) => (
  <label className="field small">
    <Icon name="search" size={16} />
    <input
      type="search"
      placeholder={label}
      aria-label={label}
      autoComplete="off"
      spellCheck={false}
      value={value}
      onChange={(event) => onChange(event.target.value)}
    />
  </label>
);
