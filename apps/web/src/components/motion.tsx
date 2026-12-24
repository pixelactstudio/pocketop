import { animate, motion, useInView, useReducedMotion } from "motion/react";
import { type ReactNode, useEffect, useRef, useState } from "react";

export const EASE = [0.22, 1, 0.36, 1] as const;

/** Rises into place when it comes into view. */
export function Reveal({
  children,
  delay = 0,
  className,
}: {
  children: ReactNode;
  delay?: number;
  className?: string;
}) {
  return (
    <motion.div
      data-reveal
      initial={{ opacity: 0, y: 32 }}
      whileInView={{ opacity: 1, y: 0 }}
      viewport={{ once: true, margin: "0px 0px -12% 0px" }}
      transition={{ duration: 0.8, delay, ease: EASE }}
      className={className}
    >
      {children}
    </motion.div>
  );
}

/** A number that counts up when it comes into view. The page has the real one until then. */
export function Count({ to, digits = 0 }: { to: number; digits?: number }) {
  const ref = useRef<HTMLSpanElement>(null);
  const seen = useInView(ref, { once: true, margin: "0px 0px -12% 0px" });
  const still = useReducedMotion();
  const [value, setValue] = useState(to);
  useEffect(() => {
    if (!seen || still) return;
    const run = animate(0, to, { duration: 1.4, ease: EASE, onUpdate: setValue });
    return () => run.stop();
  }, [seen, still, to]);
  return (
    <span ref={ref} className="tabular-nums">
      {value.toFixed(digits)}
    </span>
  );
}
