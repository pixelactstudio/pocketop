import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import { Chips } from "#/components/Chips";
import { EASE, Count, Reveal } from "#/components/motion";
import { type Group, TOTAL, USAGE } from "#/lib/usage";

const GROUPS = (Object.keys(USAGE) as Group[]).map((name) => [name, name] as const);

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
        <Chips label="Add up by" options={GROUPS} value={group} onChange={setGroup} />
        <ul className="mt-4 min-h-108">
          <AnimatePresence initial={false}>
            {rows.map(([name, of, used], index) => (
              // By place and not by name, so that a bar grows or shrinks to the next one.
              <motion.li
                key={index}
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                transition={{ duration: 0.4 }}
                className="py-3"
              >
                <div key={group} className="swap flex items-baseline gap-3">
                  <span className="text-lg font-medium">{name}</span>
                  <span className="min-w-0 flex-1 truncate text-quiet">{of}</span>
                  <span className="text-lg font-semibold tabular-nums">{used} GB</span>
                </div>
                <motion.div
                  initial={{ width: 0 }}
                  whileInView={{ width: `${(used / most) * 100}%` }}
                  viewport={{ once: true }}
                  transition={{ duration: 0.8, delay: index * 0.04, ease: EASE }}
                  className="mt-2.5 h-2.5 rounded-full bg-accent"
                />
              </motion.li>
            ))}
          </AnimatePresence>
        </ul>
      </Reveal>
    </div>
  );
}
