import { Link } from "@tanstack/react-router";
import { motion } from "motion/react";
import { EASE, Reveal } from "#/components/motion";
import { BOTH, COSTS, FEATURES, TOOLS } from "#/lib/compare";

const HEAVIEST = Math.max(...COSTS.flatMap(({ of }) => Object.values(of).map(({ memory }) => memory)));

/** The area says how much it is, so the width is its root. */
const ball = (memory: number) => ({ width: `calc(var(--heaviest) * ${Math.sqrt(memory / HEAVIEST).toFixed(3)})` });

const UP = {
  below: { opacity: 0, y: "100%" },
  there: (delay: number) => ({ opacity: 1, y: 0, transition: { duration: 0.6, delay, ease: EASE } }),
};

/** On a small screen the name of a row is above it, because six tools need the whole width. */
const ROW = "col-span-full grid grid-cols-subgrid items-center";
const NAME = "max-lg:col-span-full text-pretty";

/** What each tool can do, as a column of blocks, and how much memory it takes, as a ball. */
export function Compare() {
  return (
    <>
      <Reveal>
        <h2 className="title">More than a viewer, and it weighs next to nothing</h2>
      </Reveal>
      <div
        role="table"
        aria-label="Pocketop and other monitors"
        className="mt-10 grid [--heaviest:3.1rem] sm:[--heaviest:5rem] grid-cols-[1.35fr_repeat(5,minmax(0,1fr))] gap-x-1.5 lg:mt-12 lg:[--heaviest:6.5rem] lg:grid-cols-[minmax(0,2.3fr)_minmax(0,1.5fr)_repeat(5,minmax(0,1fr))] lg:gap-x-2"
      >
        <div role="row" className={`${ROW} pb-3 text-center text-xs font-medium text-quiet sm:text-base lg:text-lg`}>
          <span role="columnheader" className="sr-only">
            What it can do
          </span>
          <span aria-hidden="true" className="max-lg:hidden" />
          {TOOLS.map((tool, index) => (
            <span
              key={tool}
              role="columnheader"
              className={index ? "" : "font-semibold text-accent sm:text-xl lg:text-2xl lg:tracking-tight"}
            >
              {tool}
            </span>
          ))}
        </div>
        {FEATURES.map(({ name, can }, row) => (
          <div key={name} role="row" className={`${ROW} mb-3 lg:mb-1.5`}>
            <span role="rowheader" className={`${NAME} max-lg:mb-1 lg:pr-6 lg:text-xl lg:font-medium`}>
              {name}
            </span>
            {TOOLS.map((tool, index) => {
              const it = can[tool];
              const partly = typeof it === "string";
              return (
                <motion.span
                  key={tool}
                  role="cell"
                  title={partly ? `${tool}: ${it}` : undefined}
                  initial="below"
                  whileInView="there"
                  viewport={{ once: true }}
                  className="relative h-10 overflow-hidden rounded-lg lg:h-11 lg:rounded-xl"
                >
                  <span className="sr-only">{partly ? `Partly: ${it}` : it ? "Yes" : "No"}</span>
                  <span className="absolute inset-0 rounded-[inherit] border border-line" />
                  {it && (
                    <motion.span
                      data-reveal
                      variants={UP}
                      custom={(FEATURES.length - row) * 0.06 + index * 0.05}
                      className={`absolute inset-x-0 bottom-0 grid place-items-center ${partly ? "h-1/2" : "h-full"} ${
                        index ? "bg-text/18 text-text/70" : "bg-accent text-fd-primary-foreground"
                      }`}
                    >
                      {!partly && <Check />}
                    </motion.span>
                  )}
                </motion.span>
              );
            })}
          </div>
        ))}
        {COSTS.map(({ when, of }, row) => (
          <div key={when} role="row" className={`${ROW} mt-6 items-end! ${row ? "" : "pb-4"}`}>
            <span role="rowheader" className={`${NAME} max-lg:mb-2 lg:pr-6 lg:text-xl lg:font-medium`}>
              <span className="lg:block lg:leading-8">Memory {when}</span>{" "}
              <span className="text-quiet lg:block lg:text-base lg:font-normal">
                <span className="lg:hidden">and </span>
                <span className="lg:capitalize">processor</span>
              </span>
            </span>
            {TOOLS.map((tool, index) => {
              const cost = of[tool];
              const both = !row && !index;
              return (
                <span key={tool} role="cell" className="flex flex-col items-center">
                  {cost && (
                    <motion.span
                      data-reveal
                      initial={{ opacity: 0, y: -40 }}
                      whileInView={{ opacity: 1, y: 0 }}
                      viewport={{ once: true }}
                      transition={{ duration: 0.7, delay: 0.1 + index * 0.06, ease: EASE }}
                      style={ball(both ? BOTH.memory : cost.memory)}
                      className={`flex aspect-square items-end justify-center rounded-full ${
                        index ? "bg-text/18" : both ? "bg-accent/35" : "bg-accent"
                      }`}
                    >
                      {both && <span style={ball(cost.memory)} className="aspect-square shrink-0 rounded-full bg-accent" />}
                    </motion.span>
                  )}
                  <span
                    className={`relative mt-1.5 w-full border-t border-line pt-2 text-center text-sm whitespace-nowrap tabular-nums ${index ? "" : "text-accent"}`}
                  >
                    <strong className="block font-semibold tracking-tight max-[22rem]:text-xs sm:text-xl lg:text-2xl">
                      {cost ? `${cost.memory} MB` : <span className="text-quiet"><span aria-hidden="true">–</span><span className="sr-only">does not</span></span>}
                    </strong>
                    <span className="block min-h-[1lh] text-xs text-quiet sm:text-base">
                      {cost && `${cost.cpu.toFixed(cost.cpu < 0.1 ? 3 : cost.cpu < 1 ? 2 : 1)}%`}
                    </span>
                    {both && (
                      <span className="absolute top-full left-0 text-xs text-text sm:left-1/2 sm:-translate-x-1/2 sm:text-base">
                        {BOTH.memory} MB with history
                      </span>
                    )}
                  </span>
                </span>
              );
            })}
          </div>
        ))}
      </div>
      <p className="mt-10 max-w-[96ch] text-pretty text-quiet">
        Half a block means{" "}
        <Link to="/docs/$" params={{ _splat: "performance" }} hash="half-a-block-on-the-home-page" className="link">
          partly
        </Link>
        . We measured all of them on one Linux machine on 28 December 2026, with the Pocketop of that day. The
        processor is in percent of one core. Memory is what a tool holds itself in the first minutes, without its
        program file and its part in the kernel. The service of Pocketop grows to about 4 MB within hours. To
        watch, each one looks every second. While it records, Pocketop looks every 10 seconds and at processes
        every 30, Beszel every minute, atop every 10 minutes and Netdata every second.{" "}
        <Link to="/docs/$" params={{ _splat: "performance" }} className="link">
          How we measured, and where others are better
        </Link>
      </p>
    </>
  );
}

function Check() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true" className="size-4 lg:size-5">
      <path d="m3 8.5 3.5 3.5L13 4.5" fill="none" stroke="currentColor" strokeWidth="2.25" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
