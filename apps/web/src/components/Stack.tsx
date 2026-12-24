import { type MotionValue, motion, useReducedMotion, useScroll, useTransform } from "motion/react";
import { useRef } from "react";
import history from "../../../../docs/images/history.png";
import light from "../../../../docs/images/light.png";
import overview from "../../../../docs/images/overview.png";
import processes from "../../../../docs/images/processes.png";

const CARDS = [
  {
    name: "Everything, live",
    src: overview,
    alt: "Overview in the terminal: cores, memory, network, disks, graphics card and temperatures",
    text: "Processor, memory, disks, network, graphics card, temperatures and battery on one screen.",
    press: "1",
  },
  {
    name: "Every process",
    src: processes,
    alt: "Processes in the terminal, with their use of processor, memory, disk and network",
    text: "With its disk and network use too. Search, sort, look inside, or end one.",
    press: "2",
  },
  {
    name: "Every moment",
    src: history,
    alt: "A day of history in the terminal, with the cursor on a peak and the processes of that moment below",
    text: "Move the cursor to a peak. The table below shows what ran right then, and what it used.",
    press: "6",
  },
  {
    name: "In your colors",
    src: light,
    alt: "The history in the terminal with a light theme",
    text: "Light and dark themes are built in, and you can make your own.",
    press: ":",
  },
];

/** Cards that pile up while the page scrolls. */
export function Stack() {
  const ref = useRef<HTMLDivElement>(null);
  const { scrollYProgress } = useScroll({ target: ref, offset: ["start start", "end end"] });
  return (
    <div ref={ref} className="mt-14 flow-root">
      {CARDS.map((card, index) => (
        <Card key={card.name} {...card} index={index} progress={scrollYProgress} />
      ))}
    </div>
  );
}

function Card({
  name,
  src,
  alt,
  text,
  press,
  index,
  progress,
}: (typeof CARDS)[number] & { index: number; progress: MotionValue<number> }) {
  const still = useReducedMotion();
  // Steps back a little with each card that comes to lie on it.
  const scale = useTransform(progress, [index / CARDS.length, 1], [1, 1 - (CARDS.length - 1 - index) * 0.035]);
  return (
    // The last one has the same space below, so that all of them leave together.
    <div
      className="mb-[12vh] [@media(height>=40rem)]:sticky"
      style={{ top: `${5.5 + index * 1.25}rem` }}
    >
      <motion.article
        style={{ scale: still ? 1 : scale }}
        className="grid origin-top gap-x-12 gap-y-6 rounded-[1.75rem] border border-line bg-sheet p-4 shadow-[0_-1rem_3rem_rgb(0_0_0/0.12)] md:p-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,2.2fr)]"
      >
        <div className="flex flex-col px-2 pt-2 md:px-4 md:pt-4 lg:pb-4">
          <h3 className="text-3xl font-semibold tracking-[-0.03em] md:text-4xl">{name}</h3>
          <p className="mt-4 max-w-[36ch] text-lg text-pretty text-quiet">{text}</p>
          <p className="mt-auto pt-6 text-quiet max-lg:hidden">
            Press{" "}
            <kbd className="ml-1 rounded-lg bg-raised px-3 py-1.5 font-mono text-text">{press}</kbd>
          </p>
        </div>
        <img
          src={src}
          alt={alt}
          width={1084}
          height={646}
          loading="lazy"
          className="w-full rounded-2xl object-cover object-left-top max-md:aspect-5/4"
        />
      </motion.article>
    </div>
  );
}
