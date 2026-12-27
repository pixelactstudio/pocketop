import { Link } from "@tanstack/react-router";
import { motion, useInView } from "motion/react";
import { useRef, useState } from "react";
import { Reveal } from "#/components/motion";
import { Large, SIZE } from "#/components/Screen";
import { FACES } from "#/lib/faces";

const COUNT = FACES.length;

/** One face has the stage. The ones before and after it wait at the edges, in a circle without an end. */
export function Faces() {
  const [at, setAt] = useState(FACES.findIndex(({ name }) => name === "panels"));
  const [isLarge, setLarge] = useState(false);
  const stage = useRef<HTMLDivElement>(null);
  const isSeen = useInView(stage, { once: true });
  const { name, text, live } = FACES[at]!;
  const move = (by: number) => setAt((at) => (at + by + COUNT) % COUNT);

  return (
    <>
      <Reveal className="wrap flex flex-col items-center text-center">
        <h2 className="title">Not your taste? Take another face.</h2>
        <p className="lead mt-6">
          There are ten more interfaces, ready-made. We call them faces. They look very different, and they
          show the same data. Or make your own, in any language.
        </p>
      </Reveal>
      <Reveal className="mt-12 md:mt-16">
        <motion.div
          ref={stage}
          onPanEnd={(event, { offset }) => {
            // A mouse has the arrows, and its click after a drag would open the picture.
            if (event.pointerType === "touch" && Math.abs(offset.x) > 40) move(offset.x < 0 ? 1 : -1);
          }}
          className="grid touch-pan-y touch-pinch-zoom justify-items-center"
        >
          {FACES.map((face, index) => {
            // How far it is from the chosen one, on the shorter way around.
            const away = ((index - at + COUNT * 1.5) % COUNT) - COUNT / 2;
            const isChosen = index === at;
            return (
              <button
                key={face.name}
                type="button"
                aria-label={isChosen ? `Show ${face.name} large` : undefined}
                aria-haspopup={isChosen ? "dialog" : undefined}
                // The arrows do the same for the keyboard and for screen readers.
                aria-hidden={!isChosen}
                tabIndex={isChosen ? undefined : -1}
                onClick={() => (isChosen ? setLarge(true) : setAt(index))}
                style={{ translate: `${away * 94}%`, scale: isChosen ? 1 : 0.84 }}
                className={`col-start-1 row-start-1 w-[min(86%,64rem)] overflow-hidden rounded-xl bg-[#0b0c12] transition-[translate,scale,opacity] duration-700 ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none md:rounded-3xl ${
                  isChosen
                    ? "z-10 cursor-zoom-in"
                    : Math.abs(away) === 1
                      ? "cursor-pointer opacity-40 hover:opacity-70"
                      : "pointer-events-none opacity-0"
                }`}
              >
                {/* The next but one is cut off, so a lazy picture would only load when it slides in. */}
                {Math.abs(away) <= 2 && (
                  <img {...face.live} {...SIZE} loading={isSeen ? "eager" : "lazy"} className="w-full" />
                )}
              </button>
            );
          })}
        </motion.div>
        {/* The arrows are beside the name, and on larger screens beside the text too. */}
        <div className="wrap mt-6 grid grid-cols-[3rem_minmax(0,36rem)_3rem] items-center justify-center gap-x-4 md:mt-10 md:grid-cols-[3.5rem_minmax(0,36rem)_3.5rem] md:gap-x-10">
          <Arrow label="The face before" onClick={() => move(-1)} className="rotate-180" />
          {/* Only what is inside changes its key, or screen readers would not read the new text. */}
          <h3 aria-live="polite" className="text-center text-3xl font-semibold tracking-tight md:self-end md:text-4xl">
            <span key={name} className="swap">
              {name}
            </span>
          </h3>
          <p
            aria-live="polite"
            className="row-start-2 mt-3 min-h-21 text-center text-lg text-balance text-quiet max-md:col-span-full md:col-start-2 md:mt-2 md:min-h-15"
          >
            <span key={name} className="swap">
              {text}.
            </span>
          </p>
          <Arrow label="The next face" onClick={() => move(1)} />
        </div>
      </Reveal>
      <div className="wrap mt-6 flex flex-wrap items-center justify-center gap-x-7 gap-y-3">
        <Link to="/faces" className="button">
          See all ten
        </Link>
        <Link to="/faces" hash="make" className="link py-3">
          Make your own
        </Link>
      </div>
      <Large {...live} isOpen={isLarge} onClose={() => setLarge(false)} />
    </>
  );
}

function Arrow({ label, onClick, className }: { label: string; onClick: () => void; className?: string }) {
  return (
    <button
      type="button"
      aria-label={label}
      onClick={onClick}
      className="grid size-12 shrink-0 cursor-pointer place-items-center rounded-full bg-raised hover:opacity-75 md:row-span-2 md:size-14"
    >
      <svg viewBox="0 0 8 12" className={`h-3.5 ${className ?? ""}`} fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
        <path d="m1.5 1 5 5-5 5" />
      </svg>
    </button>
  );
}
