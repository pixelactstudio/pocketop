import { useState } from "react";
import { Chips } from "#/components/Chips";
import { Icon } from "#/components/Icon";
import { Count, Reveal } from "#/components/motion";
import { ANSWER, type Group, TOTAL, USAGE } from "#/lib/usage";

const GROUPS = (Object.keys(USAGE) as Group[]).map((name) => [name, name] as const);

/** An address or the name of a service may break before a dot, where a narrow phone has no room for it. */
const breakable = (text: string) => text.replace(/\.(?=\d|service)/g, "\u200b.");

/** An address has the mark of its app. What is no service was started by hand. */
const mark = (group: Group, name: string, of: string) =>
  group === "Address" ? of.replace("For ", "") : name === "no service" ? "terminal" : name;

/** Who used the network this month. One bar is all of it, and each piece is as large as what it took. */
export function Totals() {
  const [group, setGroup] = useState<Group>("App");
  const [chosen, setChosen] = useState(0);
  const rows = USAGE[group];
  const [name, of, used] = rows[chosen]!;
  return (
    <>
      <Reveal>
        <h2 className="title">
          Where did <Count to={TOTAL} /> GB go?{" "}
          {/* Room for two lines on a phone, so that the buttons below stay under the finger. */}
          <span key={group} className="swap block text-accent max-sm:min-h-[2.06em]">
            {ANSWER[group]}
          </span>
        </h2>
        <div className="mt-6 flex flex-wrap items-end justify-between gap-x-16 gap-y-6">
          <p className="lead">
            Your provider only sends the bill. Pocketop knows who ran it up. For the network, and for processor,
            memory and disks too.
          </p>
          <Chips
            label="Add up by"
            options={GROUPS}
            value={group}
            onChange={(group) => {
              setGroup(group);
              setChosen(0);
            }}
          />
        </div>
      </Reveal>
      {/* On a phone the bar stands, and what is chosen is beside it. */}
      <Reveal delay={0.1} className="mt-10 grid grid-cols-[minmax(0,3fr)_minmax(0,2fr)] gap-x-5 gap-y-7 md:mt-12 md:block">
        <div role="group" aria-label="Who used how much" className="flex h-136 flex-col gap-1.5 md:h-56 md:flex-row">
          {rows.map(([name, of, used], index) => (
            <button
              // By place and not by name, so that a piece grows or shrinks to the next one.
              key={index}
              type="button"
              aria-label={`${name}, ${used} GB`}
              aria-pressed={index === chosen}
              onClick={() => setChosen(index)}
              onPointerEnter={(event) => event.pointerType === "mouse" && setChosen(index)}
              style={{ flexGrow: used }}
              className="piece cursor-pointer rounded-2xl bg-raised transition-[flex-grow,background-color,color] duration-500 ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none aria-pressed:bg-accent aria-pressed:text-fd-primary-foreground md:rounded-3xl"
            >
              <span className="piece-inside">
                {name === "others" ? "+" : <Icon name={mark(group, name, of)} className="size-[1em]" />}
                <span className="piece-number">{used} GB</span>
              </span>
            </button>
          ))}
        </div>
        <p aria-live="polite" className="text-xl max-md:sticky max-md:top-20 max-md:self-start md:mt-7 md:text-2xl">
          <span key={`${group} ${name}`} className="swap">
            <strong className="font-semibold max-md:block">{breakable(name)}</strong> {used} GB,{" "}
            {Math.round((used / TOTAL) * 100)}% of all.{" "}
            <span className="text-pretty text-quiet max-md:mt-3 max-md:block max-md:text-lg">{breakable(of)}</span>
          </span>
        </p>
      </Reveal>
    </>
  );
}
