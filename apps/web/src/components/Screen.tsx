import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { EASE } from "#/components/motion";

export const SIZE = { width: 1584, height: 988 };

/** A picture of an interface. Another one fades in as soon as it is loaded, and a click shows it large. */
export function Screen({ src, alt }: { src: string; alt: string }) {
  const [shown, setShown] = useState({ src, alt });
  const [isLarge, setLarge] = useState(false);

  useEffect(() => {
    if (src === shown.src) return;
    let isWanted = true;
    const next = new Image();
    next.src = src;
    next
      .decode()
      .catch(() => {})
      .then(() => isWanted && setShown({ src, alt }));
    return () => {
      isWanted = false;
    };
  }, [src, alt, shown.src]);

  return (
    <>
      {/* Small screens scroll sideways, because the text would be too small to read. */}
      <div className="overflow-x-auto rounded-2xl bg-[#0b0c12]">
        <button
          type="button"
          aria-haspopup="dialog"
          onClick={() => setLarge(true)}
          className="relative block w-full min-w-[42rem] cursor-zoom-in -outline-offset-2"
        >
          <AnimatePresence initial={false} mode="popLayout">
            <motion.img
              key={shown.src}
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.45, ease: EASE }}
              {...shown}
              {...SIZE}
              loading="lazy"
              className="w-full"
            />
          </AnimatePresence>
        </button>
      </div>
      <Large {...shown} isOpen={isLarge} onClose={() => setLarge(false)} />
    </>
  );
}

/** The picture over the whole window. */
export function Large({
  src,
  alt,
  isOpen,
  onClose,
}: {
  src: string;
  alt: string;
  isOpen: boolean;
  onClose: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (isOpen) dialog.current!.showModal();
  }, [isOpen]);
  return (
    <dialog
      ref={dialog}
      aria-label={alt}
      onClose={onClose}
      onClick={() => dialog.current!.close()}
      className="m-0 size-full max-h-none max-w-none cursor-zoom-out overflow-auto bg-[#0b0c12] opacity-0 transition-[opacity,display,overlay] transition-discrete duration-300 open:flex open:opacity-100 starting:open:opacity-0 motion-reduce:transition-none"
    >
      {isOpen && <img src={src} alt={alt} {...SIZE} className="m-auto w-full max-w-[1584px] min-w-[60rem]" />}
      <button
        type="button"
        className="fixed top-3 right-3 min-h-11 cursor-pointer rounded-full bg-white px-5 text-sm font-semibold text-black"
      >
        Close
      </button>
    </dialog>
  );
}
