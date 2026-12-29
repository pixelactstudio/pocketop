import { motion } from "motion/react";
import { type ReactNode, useId } from "react";
import { EASE } from "#/components/motion";

/** One of several, such as CPU or Memory above a graph. The mark slides to the chosen one. */
export function Chips<Id extends string>({
  label,
  options,
  value,
  onChange,
  className = "-ml-1",
}: {
  label: string;
  options: readonly (readonly [Id, ReactNode])[];
  value: Id;
  onChange: (id: Id) => void;
  className?: string;
}) {
  const mark = useId();
  return (
    <div role="group" aria-label={label} className={`flex ${className}`}>
      {options.map(([id, text]) => (
        <button
          key={id}
          type="button"
          aria-pressed={value === id}
          onClick={() => onChange(id)}
          className="relative isolate flex min-h-11 cursor-pointer items-center gap-2 rounded-full px-4 text-sm font-medium whitespace-nowrap text-quiet duration-300 hover:text-text aria-pressed:text-on-chosen"
        >
          {value === id && (
            <motion.span
              data-mark=""
              layoutId={mark}
              transition={{ duration: 0.45, ease: EASE }}
              className="absolute inset-0 -z-10 rounded-full bg-chosen"
            />
          )}
          {text}
        </button>
      ))}
    </div>
  );
}
