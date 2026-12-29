// What a machine records, for how long and how often it reads. What would delete something asks first.
import { DOCKER_ACCESS } from '@pocketop/client/admin.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { Outdated } from '@pocketop/client/connection.ts';
import { dateAndYear, partOf, size } from '@pocketop/client/format.ts';
import {
  type Amount,
  amountName,
  amountOf,
  amountText,
  choicesOf,
  containerProblem,
  deleteQuestion,
  deletes,
  isInFile,
  KEEPS,
  limitsOf,
  READS,
  recordingProblem,
  sizeBytes,
  type Thing,
  THING_WORDS,
  THINGS,
} from '@pocketop/client/recording.ts';
import type { Recording, RecordingValues } from '@pocketop/protocol';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { askFirst } from '../parts/dialog.tsx';
import { SelectField, SwitchField, TextField } from '../parts/form.tsx';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Figure, Head } from '../parts/stage.tsx';
import { Answer, Command, NotAllowed, TooOld } from '../parts/states.tsx';
import { say } from '../parts/toast.tsx';
import { useAsk } from '../use.ts';
import { Detail } from './shared.tsx';

const ANOTHER = 'another';
const CONFLICT =
  'The settings were changed a moment ago, by somebody else or in the config file. Nothing was saved. The values here are the current ones, with your changes still in: look at them and save again.';

type Draft = Partial<Record<Amount, string>>;

export default function RecordingPage() {
  const { machine, connection, state, online, permissions } = useScreen();
  const name = clean(machine.name);
  const knows = !state.tooOldFor.includes('recording');
  const recording = useAsk('recording', () => (knows ? connection.recording() : Promise.resolve(null)), { version: state.edits });
  const status = useAsk('status', () => connection.status(), { every: 60_000, version: state.edits });
  const [problem, setProblem] = useState<string | null>(null);
  const [isRefused, setRefused] = useState(false);
  const [isBusy, setBusy] = useState(false);

  if (!knows) {
    return (
      <Detail title="What it records">
        <TooOld says="The version there cannot show or change what it records from a browser. Everything else works as before." />
      </Detail>
    );
  }
  const data = recording.data;
  const there = status.data ?? null;
  const most = data && sizeBytes(data.values.maxSize);
  const [number, ...of] = there && most ? partOf(there.databaseBytes, most).split(' ') : [];
  const may = permissions.settings && !isRefused;

  /** `from` is what the change was made of: the machine refuses it when that is no longer true. */
  const send = async (from: RecordingValues, values: RecordingValues) => {
    setBusy(true);
    setProblem(null);
    try {
      await connection.setRecording(from, values);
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
      recording.reload();
      status.reload();
    }
  };

  return (
    <Detail
      title="What it records"
      second={name}
      stage={
        data ? (
          <div className="stage">
            <Head name="History">
              {!data.values.history ? (
                <>
                  <div className="state">History is off</div>
                  <div className="below">Nothing is recorded. What was recorded before is kept.</div>
                </>
              ) : number ? (
                <>
                  <Figure number={number} unit={of.join(' ')} />
                  <div className="below">{there?.oldest ? `Goes back to ${dateAndYear(there.oldest)}` : 'Nothing is recorded yet'}</div>
                </>
              ) : null}
            </Head>
          </div>
        ) : null
      }
    >
      <Answer of={recording} rows={6}>
        {(found) => {
          if (!found) return null;
          const { values } = found;
          const noAccess = values.containers && containerProblem(there?.problems ?? []) !== null;
          const why = noAccess ? containerProblem(there!.problems)! : null;
          const toggle = (field: Thing, on: boolean) => {
            if (field !== 'containers' || !on) return void send(values, { ...values, [field]: on });
            askFirst({
              title: `Record containers on ${name}?`,
              text: 'For this, Pocketop needs access to the socket of Docker or Podman. That amounts to full control of the machine.',
              action: 'Turn on',
              working: 'Turning on…',
              run: () => send(values, { ...values, containers: true }),
            });
          };
          return (
            <>
              {problem ? (
                <p className="details-problem" role="alert">
                  {problem}
                </p>
              ) : null}
              {isRefused && machine.id === 'this' ? (
                <div className="note" role="alert">
                  <h3>Only an administrator may change this</h3>
                  <p className="quiet">
                    Pocketop acts with your own rights on this computer. Change it in the config file instead. This command shows where
                    the file is:
                  </p>
                  <Command text="pocketop config path" />
                </div>
              ) : may ? null : (
                <NotAllowed right="settings" />
              )}
              <div className="details-two">
                <Section title="What is recorded">
                  <div className="form">
                    <SwitchField
                      label="History"
                      hint="The values of the past, which all recorded graphs show."
                      checked={values.history}
                      disabled={!may || !online || isBusy || isInFile(found, 'history')}
                      onChange={(on) =>
                        on
                          ? void send(values, { ...values, history: true })
                          : askFirst({
                              title: `Stop recording on ${name}?`,
                              text: 'Nothing is recorded until you turn it on again. What was recorded before is kept, but cannot be seen until then.',
                              action: 'Stop recording',
                              working: 'Stopping…',
                              run: () => send(values, { ...values, history: false }),
                            })
                      }
                    />
                    {THINGS.map(([field]) => (
                      <SwitchField
                        key={field}
                        label={THING_WORDS[field].title}
                        hint={isInFile(found, field) ? 'In the config file, and can only be changed there.' : THING_WORDS[field].second}
                        checked={values[field]}
                        disabled={!may || !online || isBusy || isInFile(found, field)}
                        onChange={(on) => toggle(field, on)}
                      />
                    ))}
                  </div>
                  <p className="quiet">
                    CPU, memory, disks, network and batteries are always recorded. A rule that comes with Pocketop is off when it is
                    about something that is off here.
                  </p>
                  {why === null ? null : why.includes('runs here') ? (
                    <p className="quiet">{cleanText(why, 300)}</p>
                  ) : (
                    <div className="note">
                      <h3>No access to containers yet</h3>
                      <p className="quiet">
                        Pocketop may not open the socket of Docker or Podman. For Docker, run this on {name}. It gives Pocketop full
                        control of the machine.
                      </p>
                      <Command text={DOCKER_ACCESS} />
                    </div>
                  )}
                </Section>
                <Amounts
                  recording={found}
                  there={there}
                  name={name}
                  may={may}
                  isBusy={isBusy || !online}
                  onProblem={setProblem}
                  send={send}
                />
              </div>
              {found.inFile.length > 0 ? (
                <div className="note">
                  <p className="quiet">
                    What is in the config file can only be changed there, on {name}. This command shows where the file is:
                  </p>
                  <Command text="pocketop config path" />
                </div>
              ) : null}
            </>
          );
        }}
      </Answer>
    </Detail>
  );
}

/** The times and sizes. Several can be changed, and are saved together. */
function Amounts({
  recording,
  there,
  name,
  may,
  isBusy,
  onProblem,
  send,
}: {
  recording: Recording;
  there: { oldest: number | null; databaseBytes: number } | null;
  name: string;
  may: boolean;
  isBusy: boolean;
  onProblem: (problem: string | null) => void;
  send: (from: RecordingValues, values: RecordingValues) => Promise<'done' | 'outdated' | 'failed'>;
}) {
  const { values, before } = recording;
  const [draft, setDraft] = useState<Draft>({});
  /** Which are typed instead of chosen. */
  const [typed, setTyped] = useState<Partial<Record<Amount, boolean>>>({});
  /** The values when the first change was made. */
  const [base, setBase] = useState<RecordingValues | null>(null);
  const change = (field: Amount, text: string) => {
    onProblem(null);
    setBase(base ?? values);
    setDraft({ ...draft, [field]: text });
  };
  const textOf = (field: Amount, text: string) => (field === 'maxSize' ? text.trim().toUpperCase() : text.trim().toLowerCase());
  const changes = [...KEEPS, ...READS].filter(
    (field) => !!draft[field] && amountOf(field, textOf(field, draft[field])) !== amountOf(field, values[field]),
  );

  function save() {
    const from = base ?? values;
    const after = { ...from };
    for (const field of changes) after[field] = textOf(field, draft[field]!);
    const wrong = recordingProblem(after);
    if (wrong) return onProblem(wrong);
    const run = async () => {
      const result = await send(from, after);
      if (result === 'failed') return;
      // After a conflict the changes stay, now over the current values.
      setBase(null);
      if (result === 'outdated') return;
      setDraft({});
      setTyped({});
    };
    const losses = KEEPS.filter((field) => changes.includes(field) && deletes(field, from, after[field], there, Date.now())).map(
      (field) => ({ field, ...deleteQuestion(field, after[field], from, there, name) }),
    );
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
    const choices = choicesOf(one, recording);
    const chosen = choices.find((step) => amountOf(one, step) === amountOf(one, current));
    const inFile = isInFile(recording, one);
    const hint = inFile
      ? 'In the config file, and can only be changed there.'
      : values[one] !== before[one]
        ? `Comes with Pocketop: ${amountText(one, before[one])}`
        : undefined;
    return (
      <div key={one}>
        <SelectField
          label={amountName(one, values)}
          hint={hint}
          disabled={inFile}
          value={typed[one] ? ANOTHER : (chosen ?? values[one])}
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
            hint={limitsOf(one, { ...values, ...draft })}
            value={draft[one] ?? ''}
            maxLength={12}
            autoFocus
            onChange={(text) => change(one, text)}
          />
        ) : null}
      </div>
    );
  };

  if (!may) {
    const rows = (fields: Amount[]) =>
      fields.map((one) => [amountName(one, values), amountText(one, values[one])] as const);
    return (
      <div className="details-stack">
        <Section title="What it keeps">
          <Facts rows={rows(KEEPS)} />
        </Section>
        <Section title="How often it reads">
          <Facts rows={rows(READS)} />
        </Section>
      </div>
    );
  }
  return (
    <form
      className="details-stack"
      onSubmit={(event) => {
        event.preventDefault();
        if (changes.length > 0 && !isBusy) save();
      }}
    >
      <Section title="What it keeps">
        <div className="form">{KEEPS.map(field)}</div>
        <p className="quiet">
          {there?.databaseBytes ? `${name} keeps ${size(there.databaseBytes)} now. ` : ''}When it is full, details go first. A long
          history stays.
        </p>
      </Section>
      <Section title="How often it reads">
        <div className="form">{READS.map(field)}</div>
        <p className="quiet">
          While nobody is watching. An open page always reads what it shows, a rule what it needs. Shorter is finer, but costs more
          CPU time and space.
        </p>
      </Section>
      <div className="actions">
        <button className="button primary" disabled={changes.length === 0 || isBusy}>
          Save
        </button>
        {changes.length > 0 ? (
          <button
            type="button"
            className="button"
            onClick={() => {
              setDraft({});
              setTyped({});
              setBase(null);
              onProblem(null);
            }}
          >
            Undo changes
          </button>
        ) : null}
      </div>
    </form>
  );
}
