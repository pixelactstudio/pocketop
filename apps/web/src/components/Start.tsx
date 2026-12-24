import { Link } from "@tanstack/react-router";
import { motion, useReducedMotion, useScroll, useTransform } from "motion/react";
import { useRef } from "react";
import { Command } from "#/components/Command";
import { Reveal } from "#/components/motion";
import { LAST, METRICS, trace } from "#/lib/day";

const { max } = METRICS.cpu;
const line = METRICS.cpu.lines[0]!;

/** The end of the page. Below it, a day records itself while the page scrolls. */
export function Start() {
  const ref = useRef<HTMLElement>(null);
  const still = useReducedMotion();
  const { scrollYProgress } = useScroll({ target: ref, offset: ["start 60%", "end end"] });
  const now = useTransform(scrollYProgress, (part) => (still ? 1 : 0.06 + part * 0.88));
  const clipPath = useTransform(now, (part) => `inset(-1rem ${(1 - part) * 100}% 0 0)`);
  const left = useTransform(now, (part) => `${part * 100}%`);
  const top = useTransform(now, (part) => `${100 - (line[Math.round(part * LAST)]! / max) * 100}%`);

  return (
    <section ref={ref} className="relative overflow-hidden bg-sheet">
      <div className="wrap flex flex-col items-center pt-20 pb-72 text-center md:pt-32 md:pb-96">
        <Reveal>
          <h2 className="title max-w-[20ch]">Tomorrow you will ask what happened today</h2>
          <p className="lead mx-auto mt-6">
            Start recording now, and tomorrow has the answer. It takes one command.
          </p>
        </Reveal>
        <Reveal delay={0.1} className="mt-10 w-full max-w-xl">
          <Command center />
        </Reveal>
        <Reveal delay={0.2} className="mt-8 flex flex-wrap items-center justify-center gap-x-7 gap-y-2">
          <Link to="/download" className="button">
            All downloads
          </Link>
          <Link to="/download" hash="phone" className="link py-3">
            Get the Android app
          </Link>
        </Reveal>
      </div>
      <div aria-hidden="true" className="absolute inset-x-0 bottom-0 h-56 md:h-72">
        <motion.svg
          viewBox={`0 0 ${LAST} 100`}
          preserveAspectRatio="none"
          style={{ clipPath }}
          className="absolute inset-0 size-full"
          fill="none"
        >
          <linearGradient id="today" x2="0" y2="1">
            <stop stopColor="var(--color-accent)" stopOpacity="0.35" />
            <stop offset="1" stopColor="var(--color-accent)" stopOpacity="0" />
          </linearGradient>
          <path d={`${trace(line, max)}V100H0Z`} fill="url(#today)" />
          <path
            d={trace(line, max)}
            className="stroke-accent"
            strokeWidth="2.5"
            strokeLinejoin="round"
            vectorEffect="non-scaling-stroke"
          />
        </motion.svg>
        <motion.span
          style={{ left, top }}
          className="absolute size-3.5 -translate-1/2 rounded-full border-3 border-chosen bg-accent"
        />
      </div>
    </section>
  );
}
