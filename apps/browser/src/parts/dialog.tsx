// The question before something is changed. It stays open while the machine works, and says why
// when the machine does not do it.
import { readable } from '@pocketop/client/rules.ts';
import { type ReactNode, useEffect, useRef, useState } from 'react';

import { say } from './toast.tsx';

export type Question = {
  title: string;
  /** What happens then, in a sentence or two. */
  text: ReactNode;
  /** The words of the button, such as "End the process". */
  action: string;
  /** The words of the button while the machine works, such as "Ending…". */
  working?: string;
  /** Something is lost or stops: the button is red. */
  danger?: boolean;
  /** Said when it is done. */
  done?: string;
  run: () => Promise<unknown>;
};

let open: ((question: Question) => void) | null = null;
/** Asks, and does it when the answer is yes. */
export const askFirst = (question: Question): void => open?.(question);

/** Once, in the shell. */
export function ConfirmHost() {
  const [question, setQuestion] = useState<Question | null>(null);
  const [isBusy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    open = (next) => {
      setBusy(false);
      setProblem(null);
      setQuestion(next);
    };
    return () => {
      open = null;
    };
  }, []);
  useEffect(() => {
    if (question && !dialog.current!.open) dialog.current!.showModal();
  }, [question]);

  async function run(one: Question) {
    if (isBusy) return;
    setBusy(true);
    setProblem(null);
    try {
      await one.run();
      dialog.current?.close();
      if (one.done) say(one.done);
    } catch (error) {
      const why = readable(error instanceof Error ? error.message : String(error));
      // A browser can close a dialog over our wish, and then the words are said below.
      if (dialog.current?.open) setProblem(why);
      else say(why);
    } finally {
      setBusy(false);
    }
  }

  return (
    <dialog
      ref={dialog}
      className="ask"
      aria-labelledby="ask-title"
      aria-describedby="ask-text"
      onCancel={(event) => isBusy && event.preventDefault()}
      onClose={() => setQuestion(null)}
    >
      {question ? (
        <>
          <h2 id="ask-title">{question.title}</h2>
          <p id="ask-text" className="quiet">
            {question.text}
          </p>
          {problem ? (
            <p className="problem" role="alert">
              {problem}
            </p>
          ) : null}
          <div className="choices">
            <button className="button" disabled={isBusy} onClick={() => dialog.current?.close()}>
              Cancel
            </button>
            <button
              className={question.danger ? 'button danger' : 'button primary'}
              aria-disabled={isBusy}
              onClick={() => void run(question)}
            >
              {isBusy ? (question.working ?? question.action) : question.action}
            </button>
          </div>
        </>
      ) : null}
    </dialog>
  );
}
