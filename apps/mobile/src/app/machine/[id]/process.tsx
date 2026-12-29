// One process: what it uses now, what it is, what was recorded for its program, and the one thing
// that can be done with it.
import { useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Process } from '@pocketop/protocol';
import { aboutProgram } from '@pocketop/client/alert-me.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { clock, coresParts, share, sizeParts, speedParts, when } from '@pocketop/client/format.ts';
import { percent, type Live } from '@pocketop/client/live.ts';
import { appName } from '@pocketop/client/measures.ts';
import { familyOf, MEASURES, rowsOf, type Measure } from '@pocketop/client/programs.ts';
import { shortService } from '@pocketop/client/running.ts';
import { portsText, splitPath } from '@pocketop/client/used.ts';

import { LAST_PROCESS, numberOf } from '@/lib/links';
import { useMachineState } from '@/machines';
import { AlertMe } from '@/ui/alert-me';
import { Button, Chips } from '@/ui/button';
import { useConfirmed } from '@/ui/confirmed';
import { LABELS, LiveUse } from '@/ui/live-use';
import { LogText } from '@/ui/logs';
import { useAnswer, useEntry } from '@/ui/machine';
import { StateWord } from '@/ui/notifications';
import { useNow } from '@/ui/now';
import { Stage } from '@/ui/fold';
import { MachinePage, MayNot } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { RecordedUse } from '@/ui/recorded-use';
import { FactRow, FileRow, ListRow, SectionTitle } from '@/ui/rows';
import { Sheet, SheetOverPage } from '@/ui/sheet';
import { Headline, SmallFigure } from '@/ui/stage';
import { space } from '@/ui/theme';
import { useFrame, useOnce, usePick, useWatch } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { processes: true, cpu: true, memory: true };
const CHIPS = ['cpu', 'memory', 'disk', 'network'] as const;
/** More is not read by anyone, and each is a row. */
const MOST_FILES = 300;

const find = (live: Live, pid: number, started: number): Process | undefined =>
  live.processes.find((one) => one.pid === pid && one.started === started);

type Which = { pid: number; started: number; name: string };

export default function ProcessPage() {
  const params = useLocalSearchParams<{ pid?: string; started?: string; name?: string }>();
  const [pid, started] = [numberOf(params.pid, LAST_PROCESS) ?? 0, numberOf(params.started) ?? 0];
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  const name = usePick(connection, ({ live }) => find(live, pid, started)?.name) ?? params.name ?? 'Process';
  return (
    <MachinePage title={clean(name)} state={frame} live>
      <Body pid={pid} started={started} name={name} />
    </MachinePage>
  );
}

function Body({ pid, started, name }: Which) {
  const { machine, connection } = useEntry();
  const frame = useFrame(connection);
  const confirmed = useConfirmed(`${machine.fingerprint} kill ${pid} ${started}`);
  const [chosen, setChosen] = useState<Measure>('cpu');
  const is = usePick(connection, ({ live }) =>
    live.processes.length === 0 ? 'reading' : find(live, pid, started) ? 'runs' : 'ended',
  );
  // When this page saw it go.
  const [seen, setSeen] = useState(false);
  const [endedAt, setEndedAt] = useState<number | null>(null);
  if (is === 'runs' && !seen) setSeen(true);
  if (is === 'ended' && seen && endedAt === null) setEndedAt(connection.state.live.time);

  const program = appName(name);
  const recorded = frame.tooOldFor.includes('usageOver') ? null : (
    <RecordedUse by="app" name={program} measure={chosen} title={`Recorded for every ${clean(program)}`} />
  );

  return (
    <>
      {is === 'reading' ? (
        <Waiting state={frame} />
      ) : is === 'ended' ? (
        <>
          <Stage>
            <StateWord
              state="ended"
              word="Ended"
              second={endedAt === null ? `Process ${pid}` : `Process ${pid}, at ${clock(endedAt)}`}
            />
          </Stage>
          {recorded ? <Sheet>{recorded}</Sheet> : null}
        </>
      ) : (
        <>
          <Stage>
            <Now pid={pid} started={started} chosen={chosen} />
            <Chips
              label="What the graph shows"
              options={CHIPS.map((chip) => LABELS[chip])}
              value={LABELS[chosen]}
              onChange={(label) => setChosen(CHIPS.find((chip) => LABELS[chip] === label)!)}
            />
          </Stage>
          <Sheet>
            <About pid={pid} started={started} />
            <AlertMe
              about={clean(name)}
              second="When it stops, or needs too much"
              state={frame}
              wishes={() => {
                const { live } = connection.state;
                const { cpu, memory } = find(live, pid, started) ?? {};
                return aboutProgram(name, { cpu, memory }, { threads: live.cpu?.cores.length, memory: live.memory?.total });
              }}
            />
            {frame.permissions.kill ? (
              <View style={styles.action}>
                <Button
                  kind="dangerQuiet"
                  icon="end"
                  label={confirmed.busy ? `Ending ${clean(name)}` : 'End process'}
                  working={confirmed.busy}
                  off={frame.status !== 'online'}
                  onPress={() =>
                    confirmed.ask({
                      title: `End ${clean(name)}?`,
                      text: `Process ${pid} on ${machine.name}. What it has not saved is lost.`,
                      action: { label: 'End process', kind: 'danger' },
                      working: `Ending ${clean(name)}`,
                      failed: `${clean(name)} was not ended`,
                      done: `${clean(name)} was ended`,
                      run: () => connection.act({ type: 'kill', pid, started }),
                    })
                  }
                />
              </View>
            ) : (
              <MayNot missing="kill" state={frame} />
            )}
            {recorded}
          </Sheet>
        </>
      )}
      {confirmed.sheet}
    </>
  );
}

/** The number of the chosen measure and its last minute. */
function Now({ pid, started, chosen }: { pid: number; started: number; chosen: Measure }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const process = find(state.live, pid, started);
  if (!process) return null;
  const old = state.status !== 'online';
  const { cpu, memory } = state.live;
  const threads = cpu?.cores.length ?? 0;
  const measured = chosen !== 'network' || process.downRate !== null || process.upRate !== null;
  const value = MEASURES[chosen](process);
  const amount = chosen === 'cpu' ? coresParts(value) : chosen === 'memory' ? sizeParts(value) : speedParts(value);
  const where = process.container ?? (process.service === null ? null : shortService(process.service));
  return (
    <View>
      <Headline
        value={measured ? amount.number : '–'}
        unit={measured ? amount.unit : undefined}
        below={measured ? `Process ${pid}${where ? ` in ${clean(where)}` : ''}` : 'Network use is not measured here'}
        old={old}
      >
        {chosen === 'cpu' && threads > 0 ? (
          <SmallFigure value={share(value / threads)} label="of the CPU" />
        ) : chosen === 'memory' && memory ? (
          <SmallFigure value={share(percent(value, memory.total))} label="of the memory" />
        ) : null}
      </Headline>
      <LiveUse
        state={state}
        measure={chosen}
        value={(live) => {
          const found = find(live, pid, started);
          return found ? MEASURES[chosen](found) : null;
        }}
      />
    </View>
  );
}

/** What it is, which does not change from second to second. */
function About({ pid, started }: { pid: number; started: number }) {
  const { machine, connection } = useEntry();
  const frame = useFrame(connection);
  const open = useOpenPage();
  const now = useNow();
  const [files, setFiles] = useState(false);
  useOnce(connection, 'ports');
  // A string, so that this part stands still while only the values of the process change.
  const about = usePick(connection, ({ live }) => {
    const process = find(live, pid, started);
    if (!process) return null;
    const parent = live.processes.find((one) => one.pid === process.parent && one.started <= process.started);
    const family = familyOf(process, live.processes);
    const members = rowsOf(family.branches).length;
    const of =
      family.kind !== 'process'
        ? ` in the ${family.kind} ${shortService(family.name)}`
        : family.starter
          ? ` started by ${family.starter.name}`
          : '';
    const { name, user, service, container, command } = process;
    return JSON.stringify({
      name,
      user,
      service,
      container,
      command,
      parent: parent ? { pid: parent.pid, started: parent.started, name: parent.name } : null,
      family: members > 1 || family.kind !== 'process' ? `${members} ${members === 1 ? 'process' : 'processes'}${of}` : null,
    });
  });
  const ports = usePick(connection, ({ live }) => portsText(live.ports.filter((port) => port.pid === pid), machine.name));
  const knows = !frame.tooOldFor.includes('details');
  const { data: details } = useAnswer(
    knows ? `details ${pid} ${started} ${files}` : null,
    frame.status === 'online',
    () => connection.details(pid, started),
  );
  if (about === null) return null;
  const { name, user, service, container, command, parent, family } = JSON.parse(about) as {
    name: string;
    user: string;
    service: string | null;
    container: string | null;
    command: string;
    parent: { pid: number; started: number; name: string } | null;
    family: string | null;
  };
  const opened = details?.files ?? null;
  // The list ends at some point, the count does not.
  const openedCount = details?.fileCount ?? opened?.length ?? 0;
  const shown = details ? portsText(details.ports, machine.name) : ports;
  return (
    <>
      <View>
        <SectionTitle title="This process" />
        {family ? (
          <ListRow
            icon="tree"
            title="Family"
            second={clean(family)}
            onPress={() => open('family', { pid: String(pid), started: String(started) })}
          />
        ) : null}
        <FactRow name="Running since" value={when(started * 1000, now)} />
        <FactRow name="User" value={clean(user)} />
        {container !== null ? (
          <FactRow name="Container" value={clean(container)} onPress={() => open('container', { name: container })} />
        ) : service !== null ? (
          <FactRow name="Service" value={clean(shortService(service))} onPress={() => open('service', { name: service })} />
        ) : null}
        {parent ? (
          <FactRow
            name="Started by"
            value={`${clean(parent.name)}, ${parent.pid}`}
            onPress={() => open('process', { pid: String(parent.pid), started: String(parent.started), name: parent.name })}
          />
        ) : null}
        {knows ? (
          <FactRow
            name="Open files"
            value={opened ? String(openedCount) : '–'}
            onPress={opened?.length ? () => setFiles(true) : undefined}
          />
        ) : null}
        <FactRow name="Open ports" value={shown} onPress={shown === 'None' ? undefined : () => open('ports')} />
      </View>
      <View>
        <SectionTitle title="Command" />
        <View style={styles.command}>
          <LogText>{cleanText(details?.command || command, 4000)}</LogText>
        </View>
      </View>
      <SheetOverPage
        visible={files}
        title="Open files"
        sub={opened ? `${openedCount}, by ${clean(name)}, ${pid}` : undefined}
        onClose={() => setFiles(false)}
      >
        {opened?.slice(0, MOST_FILES).map((path, index) => {
          const file = splitPath(path);
          return <FileRow key={`${index} ${path}`} name={cleanText(file.name, 200)} path={cleanText(file.folder, 500)} />;
        })}
        {openedCount > Math.min(opened?.length ?? 0, MOST_FILES) ? (
          <Says text={`And ${openedCount - Math.min(opened?.length ?? 0, MOST_FILES)} more.`} />
        ) : null}
      </SheetOverPage>
    </>
  );
}

const styles = StyleSheet.create({
  action: { paddingHorizontal: space.margin },
  command: { paddingHorizontal: space.margin },
});
