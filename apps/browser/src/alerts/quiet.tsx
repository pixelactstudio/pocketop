// The quiet hours, in which only critical alerts are sent. The times are those of the machine.
import { quietText } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { Outdated } from '@pocketop/client/connection.ts';
import { clock } from '@pocketop/client/format.ts';
import { isInFile, minutesAhead, quietHoursOf } from '@pocketop/client/recording.ts';
import type { RecordingValues } from '@pocketop/protocol';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { TimeField } from '../parts/form.tsx';
import { Item } from '../parts/rows.tsx';
import { Command, Failed, NotAllowed, Nothing, useMay, Waiting } from '../parts/states.tsx';
import { say } from '../parts/toast.tsx';
import { useStatus } from '../use.ts';
import { said, useRecording } from './data.ts';

/** What Pocketop proposes. */
const PROPOSED = { from: '22:00', until: '07:00' };

export function QuietHours() {
  const { machine, connection, online, now } = useScreen();
  const may = useMay('alerts');
  const recording = useRecording();
  const ahead = minutesAhead(useStatus(connection, online)?.utcOffset, now);
  /** The values as they were when the form opened: the machine refuses a change over another one. */
  const [base, setBase] = useState<RecordingValues | null>(null);
  const [draft, setDraft] = useState(PROPOSED);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  if (!recording.data) {
    return recording.failed ? (
      <Failed text={`Quiet hours could not be read: ${said(recording.failed)}`} onRetry={recording.reload} />
    ) : online ? (
      <Waiting />
    ) : (
      <Nothing>Shows when the machine is back.</Nothing>
    );
  }
  const { values } = recording.data;
  const set = values.quietHours;
  const inFile = isInFile(recording.data, 'quietHours');

  const open = (from: RecordingValues) => {
    setBase(from);
    setDraft(quietHoursOf(from.quietHours) ?? PROPOSED);
  };
  const send = async (quietHours: string | null) => {
    if (busy || !base) return;
    setBusy(true);
    setProblem(null);
    try {
      await connection.setRecording(base, { ...base, quietHours });
      setBase(null);
      say(quietHours ? 'The quiet hours are saved' : 'No quiet hours any more');
    } catch (error) {
      if (error instanceof Outdated) {
        // The form shows what counts now.
        const next = await connection.recording().catch(() => null);
        if (next) open(next.values);
        setProblem(error.message);
      } else {
        const why = cleanText(error instanceof Error ? error.message : String(error), 300);
        setProblem(`${clean(machine.name)} did not accept it: ${why}`);
      }
    } finally {
      setBusy(false);
      recording.reload();
    }
  };

  const where = `In the time of ${clean(machine.name)}${ahead ? `, where it is ${clock(now + ahead * 60_000)}` : ''}.`;
  return (
    <div className="alerts-quiet">
      <Item
        icon="asleep"
        name="Quiet hours"
        second={quietText(set)}
        label={`Quiet hours, ${quietText(set)}`}
        onClick={() => {
          setProblem(null);
          if (base) setBase(null);
          else open(values);
        }}
        value={<span className="quiet">{base ? 'Close' : may && !inFile ? 'Change' : 'Show'}</span>}
      />
      {base ? (
        <form
          className="form"
          onSubmit={(event) => {
            event.preventDefault();
            if (draft.from === draft.until) return setProblem('From and until have to differ.');
            void send(`${draft.from}-${draft.until}`);
          }}
        >
          <p className="quiet">
            Critical alerts are sent anyway. All others wait: at the end you get a message for those that still fire. {where}
          </p>
          {inFile ? (
            <>
              <p>These hours are in the config file, and can only be changed there. This shows where the file is:</p>
              <Command text="pocketop config path" />
            </>
          ) : may ? (
            <>
              <div className="alerts-times">
                <TimeField label="From" value={draft.from} onChange={(from) => setDraft({ ...draft, from })} />
                <TimeField label="Until" value={draft.until} onChange={(until) => setDraft({ ...draft, until })} />
              </div>
              <div className="actions">
                <button className="button primary" disabled={!online || !draft.from || !draft.until} aria-disabled={busy}>
                  {busy ? 'Saving…' : set === null ? 'Turn on' : 'Save'}
                </button>
                {set === null ? null : (
                  <button type="button" className="button" disabled={!online || busy} onClick={() => void send(null)}>
                    No quiet hours
                  </button>
                )}
              </div>
            </>
          ) : (
            <NotAllowed right="alerts" />
          )}
          {problem ? (
            <p className="alerts-problem" role="alert">
              {problem}
            </p>
          ) : null}
        </form>
      ) : null}
    </div>
  );
}
