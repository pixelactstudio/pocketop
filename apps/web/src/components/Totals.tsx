import { motion } from "motion/react";
import { useState } from "react";
import { EASE, Count, Reveal } from "#/components/motion";
import { type Group, TOTAL, USAGE } from "#/lib/usage";

/** Who used the network this month. */
export function Totals() {
  const [group, setGroup] = useState<Group>("App");
  const rows = USAGE[group];
  const most = Math.max(...rows.map(([, , used]) => used));
  return (
    <div className="grid gap-x-24 gap-y-12 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
      <Reveal>
        <h2 className="title">
          Where did <Count to={TOTAL} /> GB go?
        </h2>
        <p className="lead mt-6">
          Your provider only sends the bill. Pocketop knows which app, which user, which service, and which
          address on the other end. For the network, and for processor, memory and disks too.
        </p>
      </Reveal>
      <Reveal delay={0.1}>
        <div role="group" aria-label="Add up by" className="-ml-1 flex">
          {(Object.keys(USAGE) as Group[]).map((name) => (
            <button
              key={name}
              type="button"
              aria-pressed={group === name}
              onClick={() => setGroup(name)}
              className="chip"
            >
              {name}
            </button>
          ))}
        </div>
        <ul className="mt-4 min-h-108">
          {rows.map(([name, of, used], index) => (
            <li key={`${group} ${name}`} className="py-3">
              <div className="flex items-baseline gap-3">
                <span className="text-lg font-medium">{name}</span>
                <span className="min-w-0 flex-1 truncate text-quiet">{of}</span>
                <span className="text-lg font-semibold tabular-nums">{used} GB</span>
              </div>
              <motion.div
                initial={{ scaleX: 0 }}
                whileInView={{ scaleX: 1 }}
                viewport={{ once: true }}
                transition={{ duration: 0.8, delay: index * 0.06, ease: EASE }}
                style={{ width: `${(used / most) * 100}%` }}
                className="mt-2.5 h-2.5 origin-left rounded-full bg-accent"
              />
            </li>
          ))}
        </ul>
      </Reveal>
    </div>
  );
}
