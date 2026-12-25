// What a machine records, for how long and how often it reads. What would delete something asks first.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Recording, RecordingValues, Status } from '@pocketop/protocol';

import { copy } from '@/copy';
import { clean, cleanText } from '@/lib/check';
import { Outdated } from '@/lib/connection';
import { capacity, date, dateAndYear, partOf, period, periodMs, size } from '@/lib/format';
import {
  COMES_WITH,
  containerProblem,
  deletes,
  isInFile,
  recordedName,
  recordingProblem,
  sizeBytes,
  THINGS,
} from '@/lib/recording';
import { useMachineState } from '@/machines';
import { AlertLine, Field, OptionRow, Result } from '@/ui/alerts';
import { Button } from '@/ui/button';
import { Switch } from '@/ui/controls';
import { Stage } from '@/ui/fold';
import type { IconName } from '@/ui/icon';
import { useAnswer, useEntry } from '@/ui/machine';
import { NotAllowed } from '@/ui/notes';
import { StateWord } from '@/ui/notifications';
import { lostText, MachinePage, MayNot, OldMachine, useSay } from '@/ui/page';
import { FactRow, ListRow, SectionTitle, WaitingRow } from '@/ui/rows';
import { Question, Sheet, SheetOverPage } from '@/ui/sheet';
import { Headline } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { Waiting } from '@/ui/waiting';

type Kept = 'maxSize' | 'keepRaw' | 'keepMinute' | 'keepQuarterHour' | 'keepEvents' | 'keepAlerts';
type Amount = Kept | 'everySystem' | 'everyProcesses';
type Thing = (typeof THINGS)[number][0];

const KEEPS: Kept[] = ['maxSize', 'keepRaw', 'keepMinute', 'keepQuarterHour', 'keepEvents', 'keepAlerts'];
const READS: Amount[] = ['everySystem', 'everyProcesses'];

const STEPS: Record<Amount, string[]> = {
  maxSize: ['200MB', '500MB', '1GB', '2GB', '5GB'],
  keepRaw: ['1d', '2d', '7d', '14d'],
  keepMinute: ['7d', '14d', '30d', '90d', '1y'],
  keepQuarterHour: ['90d', '1y', '2y', '5y', '10y'],
  keepEvents: ['30d', '90d', '1y', '2y', '5y'],
  keepAlerts: ['30d', '90d', '1y', '2y', '5y'],
  everySystem: ['1s', '5s', '10s', '30s', '1m'],
  everyProcesses: ['10s', '30s', '1m', '5m'],
};

const amountOf = (field: Amount, text: string) => (field === 'maxSize' ? sizeBytes(text) : periodMs(text));
const shown = (field: Amount, text: string) => {
  const bytes = field === 'maxSize' ? sizeBytes(text) : null;
  return bytes === null ? period(clean(text)) : capacity(bytes);
};

function nameOf(field: Amount, { everySystem }: RecordingValues): string {
  return {
    maxSize: 'Largest size',
    keepRaw: `Every ${period(everySystem)}`,
    keepMinute: 'Every minute',
    keepQuarterHour: 'Every 15 minutes',
    keepEvents: 'Events',
    keepAlerts: 'Alerts',
    everySystem: 'CPU, memory, disks, network',
    everyProcesses: 'Processes, services, ports',
  }[field];
}

/** Title of its sheet, and what stands below it. */
function headOf(field: Amount, values: RecordingValues, bytes: number | null, machine: string): [string, string?] {
  switch (field) {
    case 'maxSize':
      return ['Largest size', bytes === null ? undefined : `${machine} keeps ${size(bytes)} now`];
    case 'everySystem':
      return ['Read every', 'CPU, memory, disks and network'];
    case 'everyProcesses':
      return ['Read every', 'Processes, services and ports'];
    case 'keepEvents':
      return ['Keep events for'];
    case 'keepAlerts':
      return ['Keep alerts for'];
    default:
      return [`Keep ${nameOf(field, values).toLowerCase()} for`];
  }
}

/** The limits of what can be typed, as the agent has them. */
function limitsOf(field: Amount, values: RecordingValues): string {
  const { everySystem, keepRaw, keepMinute, keepQuarterHour } = values;
  return {
    maxSize: 'At least 10 MB',
    keepRaw: `Up to ${period(keepMinute)} (every minute)`,
    keepMinute: `From ${period(keepRaw)} (every ${period(everySystem)}) to ${period(keepQuarterHour)} (every 15 minutes)`,
    keepQuarterHour: `From ${period(keepMinute)} (every minute) to 100 years`,
    keepEvents: 'Up to 100 years',
    keepAlerts: 'Up to 100 years',
    everySystem: 'From 1 s to 10 min',
    everyProcesses: 'From 1 s to 1 h',
  }[field];
}

const SHOWN_THINGS: Record<Thing, { icon: IconName; title: string; second: string }> = {
  containers: { icon: 'container', title: 'Containers', second: 'When one starts or stops' },
  processes: { icon: 'running', title: 'Processes', second: 'Every process and what it used' },
  traffic: { icon: 'network', title: 'Network use per program', second: 'And with which address' },
  services: { icon: 'service', title: 'Services', second: 'When one starts, stops or fails' },
  ports: { icon: 'ports', title: 'Open ports', second: 'When one opens or closes' },
  temperatures: { icon: 'heat', title: 'Temperatures', second: 'Of all sensors' },
  gpus: { icon: 'graphics', title: 'Graphics cards', second: 'Use, memory, temperature and power' },
};

const COUNTS = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven'];

type Open =
  | { sheet: 'things' }
  | { sheet: 'containers' }
  | { sheet: 'field'; field: Amount }
  | { sheet: 'stop' }
  | { sheet: 'record containers' }
  | { sheet: 'delete'; field: Kept; next: string };

export default function Route() {
  return <Records />;
}

/** With `things`, the sheet of the seven switches is open. */
export function Records({ things = false }: { things?: boolean }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  if (state.tooOldFor.includes('recording')) {
    return (
      <MachinePage title="What it records" state={state}>
        <OldMachine
          says="The version there cannot show or change what it records in this app. Everything else works as before."
          state={state}
        />
      </MachinePage>
    );
  }
  return <Current state={state} things={things} />;
}

function Current({ state, things }: { state: ReturnType<typeof useMachineState>; things: boolean }) {
  const { machine, connection } = useEntry();
  const online = state.status === 'online';
  const recording = useAnswer('recording', online, () => connection.recording());
  const status = useAnswer('status', online, () => connection.status());
  const [open, setOpen] = useState<Open | null>(things ? { sheet: 'things' } : null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // The sheet keeps what it showed while it leaves.
  const [last, setLast] = useState(open);
  if (open && open !== last) setLast(open);

  const data = recording.data;
  const may = state.permissions.settings;
  const show = (next: Open | null) => {
    setProblem(null);
    setOpen(next);
  };

  const send = async (values: RecordingValues, then: Open | null = null) => {
    // A second tap would be about values that the first one has just changed.
    if (!data || busy) return;
    setBusy(true);
    setProblem(null);
    try {
      await connection.setRecording(data.values, values);
      recording.reload();
      status.reload();
      setOpen(then);
    } catch (error) {
      if (error instanceof Outdated) {
        // What the sheet says is old now, so the page takes over.
        recording.reload();
        setOpen(null);
        return setProblem(error.message);
      }
      setProblem(`${machine.name} did not accept it: ${cleanText(error instanceof Error ? error.message : String(error), 300)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <MachinePage
      title="What it records"
      state={state}
      actions={
        data && may ? (
          <Switch
            on={data.values.history}
            label="History"
            onChange={(on) => (on ? send({ ...data.values, history: true }) : show({ sheet: 'stop' }))}
          />
        ) : undefined
      }
    >
      {data && !online && state.status !== 'connecting' ? <AlertLine severity="connection" text={lostText(state)} /> : null}
      {/* A failed switch of the bar has no sheet to say it. */}
      {problem && !open ? <Result kind="wrong" text={problem} /> : null}
      {data ? (
        <Contents recording={data} status={status.data} may={may} state={state} onOpen={show} />
      ) : state.status === 'offline' || state.status === 'refused' ? (
        <Waiting state={state} />
      ) : (
        <Sheet>
          <View>
            {recording.error ? (
              <Result kind="wrong" text={cleanText(recording.error, 300)} />
            ) : (
              [0, 1, 2, 3].map((row) => <WaitingRow key={row} />)
            )}
          </View>
        </Sheet>
      )}
      {data && last ? (
        <Over
          open={last}
          visible={open !== null}
          recording={data}
          status={status.data}
          may={may}
          busy={busy}
          problem={problem}
          onProblem={setProblem}
          onOpen={show}
          onSend={send}
        />
      ) : null}
    </MachinePage>
  );
}

function Contents({
  recording,
  status,
  may,
  state,
  onOpen,
}: {
  recording: Recording;
  status: Status | null;
  may: boolean;
  state: ReturnType<typeof useMachineState>;
  onOpen: (open: Open) => void;
}) {
  const { values, before } = recording;
  const noAccess = values.containers && containerProblem(status?.problems ?? []) !== null;
  const on = THINGS.filter(([field]) => values[field]).length;
  const most = sizeBytes(values.maxSize);
  const [number, ...of] = status && most ? partOf(status.databaseBytes, most).split(' ') : [];

  const row = (field: Amount) => (
    <FactRow
      key={field}
      name={nameOf(field, values)}
      second={
        isInFile(recording, field)
          ? 'In the config file'
          : values[field] !== before[field]
            ? `Changed, comes with ${shown(field, before[field])}`
            : undefined
      }
      value={shown(field, values[field])}
      onPress={may ? () => onOpen({ sheet: 'field', field }) : undefined}
    />
  );

  return (
    <>
      <Stage>
        {!values.history ? (
          <StateWord state="off" word="History is off" second="Nothing is recorded. What was recorded before is kept." />
        ) : number ? (
          <Headline
            value={number}
            unit={of.join(' ')}
            below={status?.oldest ? `Goes back to ${dateAndYear(status.oldest)}` : undefined}
          />
        ) : null}
      </Stage>
      <Sheet>
        <ListRow
          icon="running"
          title={recordedName(values)}
          second={
            noAccess
              ? 'Containers: no access yet'
              : may
                ? 'Turn single things on or off'
                : `${COUNTS[on]} ${on === 1 ? 'thing is' : 'things are'} on`
          }
          sign={noAccess ? 'warning' : undefined}
          onPress={() => onOpen({ sheet: 'things' })}
        />
        <View>
          <SectionTitle title="What it keeps" />
          {KEEPS.map(row)}
          <Text kind="secondLine" color="textQuiet" style={styles.note}>
            When it is full, details go first. A long history stays.
          </Text>
        </View>
        <View>
          <SectionTitle title="How often it reads" />
          {READS.map(row)}
          <Text kind="secondLine" color="textQuiet" style={styles.note}>
            While nobody is watching. An open page always reads what it shows, a rule what it needs.
          </Text>
        </View>
        {may ? null : <MayNot missing="settings" state={state} />}
      </Sheet>
    </>
  );
}

function Over({
  open,
  visible,
  recording,
  status,
  may,
  busy,
  problem,
  onProblem,
  onOpen,
  onSend,
}: {
  open: Open;
  visible: boolean;
  recording: Recording;
  status: Status | null;
  may: boolean;
  busy: boolean;
  problem: string | null;
  onProblem: (problem: string | null) => void;
  onOpen: (open: Open | null) => void;
  onSend: (values: RecordingValues, then?: Open | null) => void;
}) {
  const { machine } = useEntry();
  const say = useSay();
  const { values } = recording;
  const name = machine.name;
  const close = () => onOpen(null);
  const copyIt = (command: string) => copy(command).then(() => say({ text: 'Copied' }));

  const things = { sheet: 'things' } as const;
  const change = (field: Thing, on: boolean) => {
    if (field === 'containers' && on) return onOpen({ sheet: 'record containers' });
    onSend({ ...values, [field]: on }, open.sheet === 'containers' ? things : open);
  };

  /** A tap on a time or a size. It works at once, except where something would be deleted. */
  const choose = (field: Amount, next: string) => {
    if (amountOf(field, next) === amountOf(field, values[field])) return close();
    const after = { ...values, [field]: next };
    const wrong = recordingProblem(after);
    if (wrong) return onProblem(wrong);
    if (field !== 'everySystem' && field !== 'everyProcesses' && deletes(field, values, next, status, Date.now())) {
      return onOpen({ sheet: 'delete', field, next });
    }
    onSend(after);
  };

  let title = 'What is recorded';
  let sub: string | undefined;
  let content;
  if (open.sheet === 'things') {
    const noAccess = values.containers && containerProblem(status?.problems ?? []) !== null;
    content = (
      <>
        {THINGS.map(([field]) => {
          const { icon, title, second } = SHOWN_THINGS[field];
          const inFile = isInFile(recording, field);
          return (
            <ListRow
              key={field}
              icon={icon}
              title={title}
              second={inFile ? 'In the config file' : second}
              value={may ? undefined : values[field] ? 'On' : 'Off'}
              sign={field === 'containers' && noAccess ? 'warning' : undefined}
              toggle={may ? { on: values[field], disabled: inFile || busy, onChange: (on) => change(field, on) } : undefined}
              onPress={may && field === 'containers' && noAccess ? () => onOpen({ sheet: 'containers' }) : undefined}
            />
          );
        })}
        <Text kind="secondLine" color="textQuiet" style={styles.note}>
          CPU, memory, disks, network and batteries are always recorded. A rule that comes with Pocketop is off when it
          is about something that is off here.
        </Text>
      </>
    );
  } else if (open.sheet === 'containers') {
    title = 'Containers';
    const why = containerProblem(status?.problems ?? []);
    content = (
      <>
        <ListRow
          icon="container"
          title="Record containers"
          second="When one starts or stops"
          toggle={{
            on: values.containers,
            disabled: isInFile(recording, 'containers') || busy,
            onChange: (on) => change('containers', on),
          }}
        />
        {/* Without an engine there is no socket to permit. */}
        {why === null ? null : why.includes('runs here') ? (
          <Text kind="paragraph" color="textQuiet" style={styles.note}>
            {cleanText(why, 300)}
          </Text>
        ) : (
          <NotAllowed
            title="No access yet"
            text={`Pocketop may not open the socket of Docker or Podman. For Docker, run this on ${name}. It gives Pocketop full control of the machine.`}
            command={ACCESS}
            onCopy={() => copyIt(ACCESS)}
          />
        )}
      </>
    );
  } else if (open.sheet === 'stop') {
    title = `Stop recording on ${name}?`;
    content = (
      <Question
        text="Nothing is recorded until you turn it on again. What was recorded before is kept, but cannot be seen until then."
        action={{
          label: 'Stop recording',
          kind: 'main',
          working: busy,
          onPress: () => onSend({ ...values, history: false }),
        }}
        onCancel={close}
      />
    );
  } else if (open.sheet === 'record containers') {
    title = `Record containers on ${name}?`;
    content = (
      <Question
        text="For this, Pocketop needs access to the socket of Docker or Podman. That amounts to full control of the machine."
        action={{ label: 'Turn on', kind: 'main', working: busy, onPress: () => onSend({ ...values, containers: true }, things) }}
        onCancel={() => onOpen(things)}
      />
    );
  } else if (open.sheet === 'delete') {
    const { field, next } = open;
    const question = questionOf(field, next, values, status, name);
    title = question.title;
    content = (
      <Question
        text={question.text}
        action={{ label: question.action, kind: 'danger', working: busy, onPress: () => onSend({ ...values, [field]: next }) }}
        onCancel={close}
      />
    );
  } else {
    const { field } = open;
    [title, sub] = headOf(field, values, status?.databaseBytes ?? null, name);
    if (isInFile(recording, field)) {
      title = nameOf(field, values);
      sub = undefined;
      content = (
        <>
          <FactRow name="Now" value={shown(field, values[field])} />
          <FactRow name="Comes with Pocketop" value={shown(field, COMES_WITH[field])} />
          <NotAllowed
            title="In the config file"
            text="This value can only be changed there. On the machine, this command shows where the file is:"
            command="pocketop config path"
            onCopy={() => copyIt('pocketop config path')}
          />
        </>
      );
    } else {
      content = (
        <Choice
          key={field}
          field={field}
          recording={recording}
          busy={busy}
          problem={problem}
          onTyping={() => onProblem(null)}
          onChoose={(next) => choose(field, next)}
        />
      );
    }
  }

  return (
    <SheetOverPage visible={visible} title={title} sub={sub} onClose={close}>
      {content}
      {/* A choice says it below its field. */}
      {problem && open.sheet !== 'field' ? <Result kind="wrong" text={problem} /> : null}
    </SheetOverPage>
  );
}

const ACCESS = 'sudo usermod -aG docker pocketop\nsudo systemctl restart pocketop';

/** The red question, with what is lost. */
function questionOf(field: Kept, next: string, values: RecordingValues, status: Status | null, name: string) {
  if (field === 'maxSize') {
    return {
      title: `At most ${shown(field, next)}?`,
      text: `${status?.databaseBytes ? `${name} keeps ${size(status.databaseBytes)} now. ` : ''}What does not fit is deleted for good, details first: every ${period(values.everySystem)} older than 6 hours, then every minute older than 2 days, then every 15 minutes older than 30 days. A long history stays, with less detail.`,
      action: 'Delete what does not fit',
    };
  }
  const cut = Date.now() - periodMs(next)!;
  const day = new Date(cut).getFullYear() === new Date().getFullYear() ? date(cut) : dateAndYear(cut);
  const back = status?.oldest ? `, back to ${dateAndYear(status.oldest)}` : '';
  const older = `On ${name}, only what is from ${day} on is kept. What is older is deleted for good.`;
  const questions = {
    keepRaw: {
      title: `Keep every ${period(values.everySystem)} for ${period(next)}?`,
      text: `On ${name}, the values of every ${period(values.everySystem)} before ${day} are deleted for good. The averages of every minute stay.`,
      action: 'Delete older values',
    },
    keepMinute: {
      title: `Keep every minute for ${period(next)}?`,
      text: `On ${name}, the minutes before ${day} are deleted for good, and with them what each process used. The averages of 15 minutes stay${back}, with what each app used.`,
      action: 'Delete older minutes',
    },
    keepQuarterHour: { title: `Keep every 15 minutes for ${period(next)}?`, text: older, action: 'Delete older averages' },
    keepEvents: { title: `Keep events for ${period(next)}?`, text: older, action: 'Delete older events' },
    keepAlerts: { title: `Keep alerts for ${period(next)}?`, text: older, action: 'Delete older alerts' },
  };
  return questions[field];
}

/** The steps of one time or size, and another one that is typed. */
function Choice({
  field,
  recording,
  busy,
  problem,
  onTyping,
  onChoose,
}: {
  field: Amount;
  recording: Recording;
  busy: boolean;
  problem: string | null;
  onTyping: () => void;
  onChoose: (next: string) => void;
}) {
  const { values, before } = recording;
  const [typing, setTyping] = useState(false);
  const [text, setText] = useState('');
  const isSize = field === 'maxSize';
  const now = amountOf(field, values[field]);
  const usual = amountOf(field, before[field]);
  // The steps, what comes with Pocketop and what is set, each amount once and the smallest first.
  const options = new Map<number, string>();
  for (const step of [...STEPS[field], before[field], values[field]]) {
    const amount = amountOf(field, step);
    if (amount !== null && !options.has(amount)) options.set(amount, step);
  }

  const save = () => {
    const typed = isSize ? text.trim().toUpperCase() : text.trim().toLowerCase();
    onChoose(typed);
  };

  return (
    <View>
      {[...options]
        .sort(([a], [b]) => a - b)
        .map(([amount, step]) => (
          <OptionRow
            key={amount}
            title={shown(field, step)}
            second={amount === usual ? 'Comes with Pocketop' : undefined}
            chosen={amount === now && !typing}
            onPress={() => {
              if (!busy) onChoose(step);
            }}
          />
        ))}
      {typing ? (
        <View>
          <Field
            label={
              isSize
                ? 'Another size, such as 800MB or 3GB'
                : field === 'everySystem' || field === 'everyProcesses'
                  ? 'Another time, such as 15s or 2m'
                  : field === 'keepRaw'
                    ? 'Another time, such as 36h or 5d'
                    : 'Another time, such as 45d or 1y'
            }
            value={text}
            onChangeText={(next) => {
              setText(next);
              onTyping();
            }}
            code
            autoFocus
            maxLength={12}
            onSubmitEditing={save}
            wrong={problem ?? undefined}
          />
          <View style={styles.save}>
            <Button label="Save" working={busy} off={!text.trim()} onPress={save} />
          </View>
        </View>
      ) : (
        <>
          <OptionRow
            title={isSize ? 'Another size' : 'Another time'}
            second={limitsOf(field, values)}
            chosen={false}
            onPress={() => {
              onTyping();
              setTyping(true);
            }}
          />
          {problem ? <Result kind="wrong" text={problem} /> : null}
        </>
      )}
      {field === 'everySystem' || field === 'everyProcesses' ? (
        <Text kind="secondLine" color="textQuiet" style={styles.note}>
          Shorter is finer, but costs more CPU time and space.
        </Text>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  note: { paddingHorizontal: space.margin, paddingTop: 8 },
  save: { paddingHorizontal: space.margin, paddingTop: 8 },
});
