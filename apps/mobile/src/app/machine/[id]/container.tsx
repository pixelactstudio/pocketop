// One container: what it uses, its processes, what was recorded, and when it started and stopped.
import { useLocalSearchParams } from 'expo-router';
import { useState, type ReactNode } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Container, Process } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { coresParts, share, size, sizeParts, speedParts } from '@pocketop/client/format.ts';
import { percent, sum } from '@pocketop/client/live.ts';
import { MEASURES, type Measure } from '@pocketop/client/programs.ts';
import { isInFile } from '@pocketop/client/recording.ts';

import { copy } from '@/copy';
import { useMachineState } from '@/machines';
import { Button, Chips } from '@/ui/button';
import { useConfirmed } from '@/ui/confirmed';
import { Last30Days } from '@/ui/last-30-days';
import { LABELS, LiveUse } from '@/ui/live-use';
import { LogText } from '@/ui/logs';
import { useAnswer, useEntry } from '@/ui/machine';
import { Members, useMemberPorts } from '@/ui/members';
import { StateWord } from '@/ui/notifications';
import { Stage } from '@/ui/fold';
import { MachinePage, useSay } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { RecordedUse } from '@/ui/recorded-use';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Headline, SmallFigure } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useFrame, useOnce, useWatch } from '@/ui/use-live';
import { useSettled } from '@/ui/use-settled';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { containers: true, processes: true, cpu: true, memory: true };
const CHIPS = ['cpu', 'memory', 'disk', 'network'] as const;
const LINE = 'containers = true';

/** The processes name the container, or its short ID while the name is not known. */
const belongs = (name: string, id?: string) => (process: Process) =>
  process.container === name || (id !== undefined && process.container === id);

export default function ContainerPage() {
  const { name = '' } = useLocalSearchParams<{ name?: string }>();
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  return (
    <MachinePage title={clean(name)} state={frame} live>
      <Body name={name} />
    </MachinePage>
  );
}

function Body({ name }: { name: string }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const settled = useSettled(state);
  const [chosen, setChosen] = useState<Measure>('cpu');
  const container = state.live.containers.find((one) => one.name === name);
  if (!container) {
    return settled ? <Says text="This container is not there any more." /> : <Waiting state={state} />;
  }
  return (
    <>
      <Stage>
        <Now container={container} chosen={chosen} />
        {container.running ? (
          <>
            <LiveUse
              state={state}
              measure={chosen}
              value={(live) => {
                const found = live.containers.find((one) => one.name === name);
                const members = live.processes.filter(belongs(name, found?.id));
                // The engine says how much CPU and memory it has, the rest comes from its processes.
                const engine = chosen === 'cpu' ? found?.cpu : chosen === 'memory' ? found?.memory : null;
                return engine ?? (members.length > 0 ? sum(members, MEASURES[chosen]) : null);
              }}
            />
            <Chips
              label="What the graph shows"
              options={CHIPS.map((chip) => LABELS[chip])}
              value={LABELS[chosen]}
              onChange={(label) => setChosen(CHIPS.find((chip) => LABELS[chip] === label)!)}
            />
          </>
        ) : null}
      </Stage>
      <Recorded container={container} measure={chosen}>
        {container.running ? <Members of={belongs(name, container.id)} measure={chosen} /> : null}
        <Facts container={container} />
      </Recorded>
    </>
  );
}

function Now({ container, chosen }: { container: Container; chosen: Measure }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const members = state.live.processes.filter(belongs(container.name, container.id));
  const words = cleanText(container.status, 120);
  if (!container.running) return <StateWord state="off" word="Stopped" second={words} />;

  const cpu = container.cpu ?? sum(members, MEASURES.cpu);
  const memory = container.memory ?? sum(members, MEASURES.memory);
  const value = chosen === 'cpu' ? cpu : chosen === 'memory' ? memory : sum(members, MEASURES[chosen]);
  const amount = chosen === 'cpu' ? coresParts(value) : chosen === 'memory' ? sizeParts(value) : speedParts(value);
  const threads = state.live.cpu?.cores.length ?? 0;
  const total = state.live.memory?.total ?? 0;
  return (
    <Headline value={amount.number} unit={amount.unit} below={words} old={state.status !== 'online'}>
      {threads > 0 ? <SmallFigure value={share(cpu / threads)} label="of the CPU" /> : null}
      {chosen === 'memory' && total > 0 ? (
        <SmallFigure value={share(percent(memory, total))} label="of the memory" />
      ) : (
        <SmallFigure value={size(memory)} label="memory" />
      )}
    </Headline>
  );
}

function Facts({ container }: { container: Container }) {
  const { connection } = useEntry();
  const open = useOpenPage();
  useOnce(connection, 'ports');
  const ports = useMemberPorts(belongs(container.name, container.id));
  return (
    <View>
      <SectionTitle title="This container" />
      <FactRow name="Image" value={cleanText(container.image, 120)} />
      {/* A published port is held by Docker outside the container, so finding none says nothing. */}
      {ports === 'None' ? null : <FactRow name="Open ports" value={ports} onPress={() => open('ports')} />}
      <FactRow name="ID" value={clean(container.id)} />
    </View>
  );
}

/** The sheet of the page: what is above the records, and the records. */
function Recorded({ container, measure, children }: { container: Container; measure: Measure; children: ReactNode }) {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const older = frame.tooOldFor.includes('usageOver');
  const knows = !frame.tooOldFor.includes('recording');
  const [turned, setTurned] = useState(0);
  const { data: recording } = useAnswer(knows ? `recording ${turned} ${frame.edits}` : null, frame.status === 'online', () =>
    connection.recording(),
  );
  const off = recording && !(recording.values.containers && recording.values.history);
  return (
    <Sheet>
      {children}
      {older ? null : <RecordedUse by="container" name={container.name} measure={measure} />}
      <Last30Days
        kind="container"
        name={container.name}
        state={container.running ? 'running' : 'stopped'}
        instead={
          off ? (
            <NotRecorded
              may={frame.permissions.settings && !isInFile(recording, 'containers') && recording.values.history}
              onTurnedOn={() => setTurned((before) => before + 1)}
            />
          ) : undefined
        }
      />
    </Sheet>
  );
}

/** Starts and stops are only recorded when that is on. */
function NotRecorded({ may, onTurnedOn }: { may: boolean; onTurnedOn: () => void }) {
  const { machine, connection } = useEntry();
  const say = useSay();
  const confirmed = useConfirmed(`${machine.fingerprint} record containers`);
  const why = 'This machine does not record when containers start and stop.';
  return (
    <View style={styles.not}>
      <Text kind="paragraph" color="textQuiet">
        {may ? why : `${why} To begin, set this in its config file, under [collectors]:`}
      </Text>
      {may ? (
        <Button
          kind="quiet"
          label={confirmed.busy ? 'Turning it on' : 'Record it from now on'}
          working={confirmed.busy}
          onPress={() =>
            confirmed.ask({
              title: `Record containers on ${machine.name}?`,
              text: 'For this, Pocketop needs access to the socket of Docker or Podman. That amounts to full control of the machine.',
              action: { label: 'Turn on', kind: 'main' },
              working: 'Turning it on',
              failed: 'Containers are not recorded',
              done: 'Containers are recorded from now on',
              run: async () => {
                // The values of now, so that nothing else changes.
                const { values } = await connection.recording();
                await connection.setRecording(values, { ...values, containers: true });
                onTurnedOn();
              },
            })
          }
        />
      ) : (
        <>
          <LogText>{LINE}</LogText>
          <Button kind="quiet" label="Copy the line" onPress={() => copy(LINE).then(() => say({ text: 'Copied' }))} />
        </>
      )}
      {confirmed.sheet}
    </View>
  );
}

const styles = StyleSheet.create({
  not: { paddingHorizontal: space.margin, gap: space.mark },
});
