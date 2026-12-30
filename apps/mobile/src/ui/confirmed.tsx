// What ends or restarts something: asks first, does it once, and shows what the machine answered.
import { useEffect, useState } from 'react';
import { readable } from '@pocketop/client/rules.ts';

import phone from '../../modules/pocketop-phone/index.ts';
import { useSay } from './page.tsx';
import { Question, SheetOverPage } from './sheet.tsx';

/** What the machine is doing now, so that leaving the page and coming back does not do it twice. */
const flights = new Map<string, Promise<void>>();

function once(key: string, run: () => Promise<void>): Promise<void> {
  let flight = flights.get(key);
  if (!flight) flights.set(key, (flight = run().finally(() => flights.delete(key))));
  return flight;
}

type Asked = {
  /** Such as "End ffmpeg?". */
  title: string;
  text: string;
  /** `danger` when something is lost, `main` when the thing comes back. */
  action: { label: string; kind: 'danger' | 'main' };
  /** While the machine works, such as "Ending ffmpeg". */
  working: string;
  /** Such as "ffmpeg was not ended". */
  failed: string;
  /** Such as "ffmpeg was ended". */
  done: string;
  run: () => Promise<void>;
  /** A way on from a failure, such as to the log. */
  onward?: { label: string; onPress: () => void };
};

/** `key` names the thing, so that the same one is not asked for again while it is under way. */
export function useConfirmed(key: string) {
  const say = useSay();
  const [asked, setAsked] = useState<Asked | null>(null);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(() => flights.has(key));
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    // Under way from before.
    const flight = flights.get(key);
    const done = () => setBusy(false);
    flight?.then(done, done);
  }, [key]);

  const run = ({ run, done }: Asked) => {
    setBusy(true);
    once(key, run).then(
      () => {
        setBusy(false);
        setOpen(false);
        phone.tick().catch(console.warn);
        say({ text: done });
      },
      (error: Error) => {
        setBusy(false);
        setProblem(readable(error.message));
        setOpen(true);
      },
    );
  };

  const ask = (next: Asked) => {
    setAsked(next);
    setProblem(null);
    setOpen(true);
  };
  const close = () => setOpen(false);
  const onward = asked?.onward;

  const sheet = asked ? (
    <SheetOverPage visible={open} title={problem === null ? asked.title : asked.failed} onClose={close}>
      <Question
        text={problem ?? asked.text}
        action={
          problem !== null
            ? onward && {
                label: onward.label,
                kind: 'main',
                onPress: () => {
                  close();
                  onward.onPress();
                },
              }
            : {
                label: busy ? asked.working : asked.action.label,
                kind: asked.action.kind,
                working: busy,
                onPress: () => run(asked),
              }
        }
        cancel={busy || problem !== null ? 'Close' : 'Cancel'}
        onCancel={close}
      />
    </SheetOverPage>
  ) : null;

  return { busy, ask, sheet };
}
