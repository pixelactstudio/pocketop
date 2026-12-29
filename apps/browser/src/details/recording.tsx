// The page "Recording" of the tab Settings: what a machine records, for how long and how often it
// reads. What would delete something asks first. Where this page may not save it, the fields can
// still be filled in, and it shows the lines for the config file that do the same.
import { DOCKER_ACCESS } from '@pocketop/client/admin.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { Outdated } from '@pocketop/client/connection.ts';
import { dateAndYear, size } from '@pocketop/client/format.ts';
import {
  type Amount,
  amountName,
  amountOf,
  amountText,
  choicesOf,
  type ConfigField,
  configFile,
  configLines,
  containerProblem,
  deleteQuestion,
  deletes,
  isInFile,
  KEEPS,
  limitsOf,
  READS,
  recordingProblem,
  type Thing,
  THING_WORDS,
  THINGS,
} from '@pocketop/client/recording.ts';
import type { Recording, RecordingValues, Status } from '@pocketop/protocol';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { askFirst } from '../parts/dialog.tsx';
import { SelectField, SwitchField, TextField } from '../parts/form.tsx';
import { Section } from '../parts/page.tsx';
import { Answer, Command, NotAllowed, TooOld } from '../parts/states.tsx';
import { say } from '../parts/toast.tsx';
import { SettingsNav } from '../settings/nav.tsx';
import '../settings/settings.css';
import { useAsk } from '../use.ts';
import './details.css';
import { LINK_COMMAND } from '../words.ts';

const ANOTHER = 'another';
const CONFLICT =
  'The settings were changed a moment ago, by somebody else or in the config file. Nothing was saved. The values here are the current ones, with your changes still in: look at them and save again.';

type Toggle = 'history' | Thing;
const TOGGLES: Toggle[] = ['history', ...THINGS.map(([field]) => field)];
const AMOUNTS: Amount[] = [...KEEPS, ...READS];

type Draft = Partial<Record<Amount, string> & Record<Toggle, boolean>>;

const textOf = (field: Amount, text: string) => (field === 'maxSize' ? text.trim().toUpperCase() : text.trim().toLowerCase());

const wordOf = (field: ConfigField, values: RecordingValues) =>
  field === 'history' ? 'History' : field in THING_WORDS ? THING_WORDS[field as Thing].title : amountName(field as Amount, values);

export default function RecordingPage() {
  const { machine, connection, state } = useScreen();
  const knows = !state.tooOldFor.includes('recording');
  // Again and again: an administrator may be changing the config file right now.
  const recording = useAsk('recording', () => (knows ? connection.recording() : Promise.resolve(null)), {
    every: 10_000,
    version: state.edits,
  });
  const status = useAsk('status', () => connection.status(), { every: 60_000, version: state.edits });
  return (
    <div className="sheet page">
      <SettingsNav at="recording" />
      {!knows ? (
        <TooOld says="The version there cannot show or change what it records from a browser. Everything else works as before." />
      ) : (
        <Answer of={recording} rows={6}>
          {(found) =>
            found ? (
              <Form
                key={machine.id}
                found={found}
                there={status.data ?? null}
                reload={() => {
                  recording.reload();
                  status.reload();
                }}
              />
            ) : null
          }
        </Answer>
      )}
    </div>
  );
}

function Form({ found, there, reload }: { found: Recording; there: Status | null; reload: () => void }) {
  const { machine, connection, online, permissions } = useScreen();
  const name = clean(machine.name);
  const isThis = machine.id === 'this';
  const system = there ? clean(there.system) : '';
  const [problem, setProblem] = useState<string | null>(null);
  const [isRefused, setRefused] = useState(false);
  const [isBusy, setBusy] = useState(false);
  const [draft, setDraft] = useState<Draft>({});
  /** Which are typed instead of chosen. */
  const [typed, setTyped] = useState<Partial<Record<Amount, boolean>>>({});
  /** The values when the first change was made. */
  const [base, setBase] = useState<RecordingValues | null>(null);

  // Only an administrator may change what this computer records, and on Linux and macOS the page
  // never runs as one: `pocketop web` refuses to run as root.
  const isNever = isThis && !!there && !/^windows/i.test(system);
  const may = permissions.settings && !isRefused && !isNever;
  const { values, before } = found;
  const where = isThis ? 'this computer' : name;

  // What the fields show. A field that is open for typing and still empty changes nothing.
  const wanted: RecordingValues = { ...values };
  for (const field of TOGGLES) wanted[field] = draft[field] ?? values[field];
  for (const field of AMOUNTS) if (draft[field]) wanted[field] = textOf(field, draft[field]);
  const amounts = AMOUNTS.filter((field) => amountOf(field, wanted[field]) !== amountOf(field, values[field]));
  const isChanged = amounts.length > 0 || TOGGLES.some((field) => wanted[field] !== values[field]);

  const reset = () => {
    setDraft({});
    setTyped({});
    setBase(null);
    setProblem(null);
  };
  const change = (field: Amount, text: string) => {
    setProblem(null);
    setBase(base ?? values);
    setDraft({ ...draft, [field]: text });
  };

  /** `from` is what the change was made of: the machine refuses it when that is no longer true. */
  const send = async (from: RecordingValues, next: RecordingValues) => {
    setBusy(true);
    setProblem(null);
    try {
      await connection.setRecording(from, next);
      say('Saved');
      return 'done';
    } catch (error) {
      const why = error instanceof Error ? error.message : String(error);
      if (error instanceof Outdated) {
        setProblem(CONFLICT);
        return 'outdated';
      }
      if (/does not permit/.test(why)) setRefused(true);
      else setProblem(`${name} did not accept it: ${cleanText(why, 300)}`);
      return 'failed';
    } finally {
      setBusy(false);
      reload();
    }
  };

  function toggle(field: Toggle, on: boolean) {
    if (!may) return setDraft({ ...draft, [field]: on });
    const run = () => send(values, { ...values, [field]: on });
    if (field === 'history' && !on) {
      return askFirst({
        title: `Stop recording on ${name}?`,
        text: 'Nothing is recorded until you turn it on again. What was recorded before is kept, but cannot be seen until then.',
        action: 'Stop recording',
        working: 'Stopping…',
        run,
      });
    }
    if (field === 'containers' && on) {
      return askFirst({
        title: `Record containers on ${name}?`,
        text: 'For this, Pocketop needs access to the socket of Docker or Podman. That amounts to full control of the machine.',
        action: 'Turn on',
        working: 'Turning on…',
        run,
      });
    }
    void run();
  }

  /** What these changes of the times and sizes would delete, in words. */
  const lossesOf = (from: RecordingValues) =>
    KEEPS.filter((field) => amounts.includes(field) && deletes(field, from, wanted[field], there, Date.now())).map((field) => ({
      field,
      ...deleteQuestion(field, wanted[field], from, there, name),
    }));

  function save() {
    const from = base ?? values;
    const after = { ...from };
    for (const field of amounts) after[field] = wanted[field];
    const wrong = recordingProblem(after);
    if (wrong) return setProblem(wrong);
    const run = async () => {
      const result = await send(from, after);
      if (result === 'failed') return;
      // After a conflict the changes stay, now over the current values.
      setBase(null);
      if (result === 'outdated') return;
      setDraft({});
      setTyped({});
    };
    const losses = lossesOf(from);
    const [first] = losses;
    if (!first) return void run();
    askFirst({
      title: losses.length === 1 ? first.title : 'Delete older history?',
      // With several, each says which values it is about.
      text: losses.map((loss) => (
        <span key={loss.field} className="details-loss">
          {losses.length > 1 ? <b>{amountName(loss.field, from)}: </b> : null}
          {loss.text}
        </span>
      )),
      action: losses.length === 1 ? first.action : 'Delete older history',
      working: 'Saving…',
      danger: true,
      run,
    });
  }

  const field = (one: Amount) => {
    const current = draft[one] ?? values[one];
    const choices = choicesOf(one, found);
    const chosen = choices.find((step) => amountOf(one, step) === amountOf(one, current));
    const inFile = isInFile(found, one);
    const hint = inFile
      ? may
        ? 'In the config file, and can only be changed there.'
        : 'Set in the config file.'
      : values[one] !== before[one]
        ? `Comes with Pocketop: ${amountText(one, before[one])}`
        : undefined;
    return (
      <div key={one}>
        <SelectField
          label={amountName(one, values)}
          hint={hint}
          disabled={may && inFile}
          value={typed[one] ? ANOTHER : (chosen ?? current)}
          options={{
            ...Object.fromEntries(choices.map((step) => [step, amountText(one, step)])),
            [ANOTHER]: one === 'maxSize' ? 'Another size…' : 'Another time…',
          }}
          onChange={(next) => {
            setTyped({ ...typed, [one]: next === ANOTHER });
            change(one, next === ANOTHER ? '' : next);
          }}
        />
        {typed[one] ? (
          <TextField
            label={one === 'maxSize' ? 'Size, such as 800MB or 3GB' : 'Time, such as 36h or 45d'}
            hint={limitsOf(one, wanted)}
            value={draft[one] ?? ''}
            maxLength={12}
            autoFocus
            onChange={(text) => change(one, text)}
          />
        ) : null}
      </div>
    );
  };

  const noAccess = values.containers ? containerProblem(there?.problems ?? []) : null;
  const kept = there?.databaseBytes
    ? `${name} keeps ${size(there.databaseBytes)} now${there.oldest ? `, back to ${dateAndYear(there.oldest)}` : ''}. `
    : '';

  return (
    <>
      {problem ? (
        <p className="details-problem" role="alert">
          {problem}
        </p>
      ) : null}
      {may ? null : isThis ? (
        <div className="note">
          <h3>Only an administrator may change this</h3>
          <p className="quiet">
            What this computer records takes an administrator, and this page runs with your own rights. Fill in what you want below:
            it shows the lines for the config file that do the same.
          </p>
          {permissions.settings || isRefused ? null : (
            <p className="quiet">
              This sign-in only looks. A link from <code>{LINK_COMMAND} --control</code> may change things, such as alerts and quiet hours.
            </p>
          )}
        </div>
      ) : (
        <>
          <NotAllowed right="settings" />
          <p className="quiet">You can fill it in all the same: it shows the lines for the config file of {name}.</p>
        </>
      )}
      <div className={may ? 'settings-recording' : 'settings-recording with-file'}>
        <Section title="What is recorded" className="settings-what">
          <div className="form">
            {TOGGLES.map((one) => {
              const inFile = isInFile(found, one);
              const words = one === 'history' ? null : THING_WORDS[one];
              return (
                <SwitchField
                  key={one}
                  label={words?.title ?? 'History'}
                  hint={
                    inFile
                      ? may
                        ? 'In the config file, and can only be changed there.'
                        : 'Set in the config file.'
                      : (words?.second ?? 'The values of the past, which all recorded graphs show.')
                  }
                  checked={wanted[one]}
                  disabled={may && (!online || isBusy || inFile)}
                  onChange={(on) => toggle(one, on)}
                />
              );
            })}
          </div>
          <p className="quiet">
            CPU, memory, disks, network and batteries are always recorded. A rule that comes with Pocketop is off when it is about
            something that is off here.
          </p>
          {noAccess === null ? null : noAccess.includes('runs here') ? (
            <p className="quiet">{cleanText(noAccess, 300)}</p>
          ) : (
            <div className="note">
              <h3>No access to containers yet</h3>
              <p className="quiet">
                Pocketop may not open the socket of Docker or Podman. For Docker, run this on {name}. It gives Pocketop full control
                of the machine.
              </p>
              <Command text={DOCKER_ACCESS} />
            </div>
          )}
        </Section>
        <form
          className="details-stack settings-times"
          onSubmit={(event) => {
            event.preventDefault();
            if (may && amounts.length > 0 && online && !isBusy) save();
          }}
        >
          <Section title="What it keeps">
            <div className="form">{KEEPS.map(field)}</div>
            <p className="quiet">{kept}When it is full, details go first. A long history stays.</p>
          </Section>
          <Section title="How often it reads">
            <div className="form">{READS.map(field)}</div>
            <p className="quiet">
              While nobody is watching. An open page always reads what it shows, a rule what it needs. Shorter is finer, but costs
              more CPU time and space.
            </p>
          </Section>
          {may ? (
            <div className="actions">
              <button className="button primary" disabled={amounts.length === 0 || !online || isBusy}>
                Save
              </button>
              {amounts.length > 0 ? (
                <button type="button" className="button" onClick={reset}>
                  Undo changes
                </button>
              ) : null}
            </div>
          ) : null}
        </form>
        {may ? null : (
          <Lines
            found={found}
            wanted={wanted}
            isChanged={isChanged}
            losses={lossesOf(values)}
            system={system}
            where={where}
            onReset={reset}
          />
        )}
      </div>
      {may && found.inFile.length > 0 ? (
        <div className="note">
          <p className="quiet">What is in the config file can only be changed there, on {name}. This command shows where the file is:</p>
          <Command text="pocketop config path" />
        </div>
      ) : null}
    </>
  );
}

/** What an administrator writes into the config file to get what the fields show. */
function Lines({
  found,
  wanted,
  isChanged,
  losses,
  system,
  where,
  onReset,
}: {
  found: Recording;
  wanted: RecordingValues;
  isChanged: boolean;
  losses: { field: Amount; text: string }[];
  system: string;
  where: string;
  onReset: () => void;
}) {
  const file = configFile(system);
  const wrong = isChanged ? recordingProblem(wanted) : null;
  const lines = isChanged && !wrong ? configLines(found, wanted) : null;
  return (
    <Section title="In the config file" className="settings-file">
      {!isChanged ? (
        <p className="quiet">Nothing changed yet. The lines that make your changes show here.</p>
      ) : wrong ? (
        <p className="details-problem" role="alert">
          {wrong}
        </p>
      ) : null}
      {lines?.text ? (
        <>
          <p>
            {/^windows/i.test(system)
              ? `On ${where}, open the file in a terminal as administrator:`
              : `On ${where}, open the file as administrator:`}
          </p>
          <Command text={file.edit} />
          <p>
            Change these lines. Each table, such as <code>{lines.text.slice(0, lines.text.indexOf(']') + 1)}</code>, is in the file
            once already: do not add it a second time.
          </p>
          <Command text={lines.text} what="the lines" />
          {losses.map((loss) => (
            <p key={loss.field} className="settings-warning">
              {losses.length > 1 ? <b>{amountName(loss.field, found.values)}: </b> : null}
              {loss.text}
            </p>
          ))}
          {wanted.containers && !found.values.containers ? (
            <p className="settings-warning">
              For containers, Pocketop needs access to the socket of Docker or Podman. That amounts to full control of the machine.
            </p>
          ) : null}
          <p>Then check the file. Pocketop reads it by itself within seconds, without a restart.</p>
          <Command text={file.check} />
        </>
      ) : null}
      {lines && lines.held.length > 0 ? (
        <p className="quiet">
          {lines.held.map((one) => wordOf(one, found.values)).join(', ')}: the file cannot set this back. A device chose another value,
          and in the file the value that comes with Pocketop counts as not set. Change it back from that device, or delete{' '}
          <code>{file.changes}</code> as administrator and restart Pocketop, which undoes all that devices changed.
        </p>
      ) : null}
      {isChanged ? (
        <div className="actions">
          <button type="button" className="button" onClick={onReset}>
            Undo changes
          </button>
        </div>
      ) : null}
    </Section>
  );
}
