// What was done, said at the foot of the page for a moment.
import { useEffect, useState } from 'react';

let show: ((text: string) => void) | null = null;
/** Says that something was done, such as "nginx was restarted". */
export const say = (text: string): void => show?.(text);

/** Once, in the shell. `first` is said as soon as there is something to say. */
export function Toasts({ first }: { first: string | null }) {
  const [note, setNote] = useState<{ text: string; turn: number } | null>(null);
  useEffect(() => {
    show = (text) => setNote((before) => ({ text, turn: (before?.turn ?? 0) + 1 }));
    return () => {
      show = null;
    };
  }, []);
  useEffect(() => {
    if (first) say(first);
  }, [first]);
  useEffect(() => {
    if (!note) return;
    // A sentence takes longer to read than a word or two.
    const timer = setTimeout(() => setNote(null), note.text.length > 40 ? 8000 : 4000);
    return () => clearTimeout(timer);
  }, [note]);
  return <div role="status">{note ? <div className="toast">{note.text}</div> : null}</div>;
}
