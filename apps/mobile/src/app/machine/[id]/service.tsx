// One service: whether it runs, what it uses, the end of its log, and restarting it.
import { useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Process, Service } from '@pocketop/protocol';
import { aboutService } from '@pocketop/client/alert-me.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { clockExactly, coresParts, plural, since, size } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { MEASURES, type Measure } from '@pocketop/client/programs.ts';
import { shortService } from '@pocketop/client/running.ts';

import { asked } from '@pocketop/client/log.ts';
import { useMachineState } from '@/machines';
import { AlertMe } from '@/ui/alert-me';
import { Button, Chips } from '@/ui/button';
import { useConfirmed } from '@/ui/confirmed';
import { Last30Days } from '@/ui/last-30-days';
import { LABELS, LiveUse } from '@/ui/live-use';
import { LogLine } from '@/ui/logs';
import { useAnswer, useEntry } from '@/ui/machine';
import { Members, useMemberPorts } from '@/ui/members';
import { StateWord } from '@/ui/notifications';
import { useNow } from '@/ui/now';
import { Stage } from '@/ui/fold';
import { MachinePage, MayNot } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { FactRow, ListRow, SectionTitle, WaitingRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { SmallFigure } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useFrame, useOnce, usePick, useWatch } from '@/ui/use-live';
import { useSettled } from '@/ui/use-settled';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { services: true, processes: true };
const CHIPS = ['cpu', 'memory'] as const;

/** What runs in a container belongs to it, and not to the service of the engine. */
const belongs = (name: string) => (process: Process) => process.service === name && process.container === null;

export default function ServicePage() {
  const { name = '' } = useLocalSearchParams<{ name?: string }>();
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  return (
    <MachinePage title={clean(shortService(name))} state={frame} live>
      <Body name={name} />
    </MachinePage>
  );
}

function Body({ name }: { name: string }) {
  const { machine, connection } = useEntry();
  const state = useMachineState(connection);
  const settled = useSettled(state);
  const confirmed = useConfirmed(`${machine.fingerprint} restart ${name}`);
  const open = useOpenPage();
  const [chosen, setChosen] = useState<Measure>('cpu');
  const service = state.live.services.find((one) => one.name === name);
  const short = clean(shortService(name));
  if (!service) {
    return (
      <>
        {settled ? (
          <Says
            text={state.live.services.length === 0 ? 'This machine shows no services.' : 'This service is not there any more.'}
          />
        ) : (
          <Waiting state={state} />
        )}
        {confirmed.sheet}
      </>
    );
  }
  const runs = service.state === 'running' || service.state === 'changing';
  const readsLogs = state.permissions.logs && !state.tooOldFor.includes('logs');

  const restart = state.permissions.services ? (
    <View style={styles.action}>
      <Button
        kind={service.state === 'failed' ? 'main' : 'quiet'}
        icon={service.state === 'failed' ? undefined : 'restart'}
        label={confirmed.busy ? `Restarting ${short}` : 'Restart'}
        working={confirmed.busy}
        off={state.status !== 'online'}
        onPress={() =>
          confirmed.ask({
            title: `Restart ${short}?`,
            text: `On ${machine.name}. It is not available until it is up again.`,
            action: { label: 'Restart', kind: 'main' },
            working: `Restarting ${short}`,
            failed: `${short} was not restarted`,
            done: `${short} was restarted`,
            run: () => connection.act({ type: 'restartService', name }),
            onward: readsLogs ? { label: 'Open the log', onPress: () => open('logs', { service: name }) } : undefined,
          })
        }
      />
    </View>
  ) : (
    <MayNot missing="services" state={state} />
  );

  return (
    <>
      <Stage>
        <State service={service} />
        {runs ? (
          <>
            <LiveUse
              state={state}
              measure={chosen}
              value={(live) => {
                const members = live.processes.filter(belongs(name));
                return members.length > 0 ? sum(members, MEASURES[chosen]) : null;
              }}
            />
            <Chips
              label="What the graph shows"
              options={CHIPS.map((chip) => LABELS[chip])}
              value={LABELS[chosen]}
              onChange={(label) => setChosen(label === LABELS.memory ? 'memory' : 'cpu')}
            />
          </>
        ) : null}
      </Stage>
      <Sheet>
        {runs ? <Members of={belongs(name)} measure={chosen} /> : null}
        <Log name={name} />
        {runs ? null : restart}
        <Facts service={service} />
        <AlertMe about={short} second="When it fails or stops" state={state} wishes={() => aboutService(name)} />
        {runs ? restart : null}
        <Last30Days kind="service" name={name} state={runs ? 'running' : service.state === 'failed' ? 'failed' : 'stopped'} />
      </Sheet>
      {confirmed.sheet}
    </>
  );
}

function State({ service }: { service: Service }) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const now = useNow();
  const { name, description } = service;
  const members = state.live.processes.filter(belongs(name));
  const changed = service.since === null ? undefined : since(service.since, now);
  if (service.state === 'failed') {
    return <StateWord state="failed" word="Failed" beside={changed} second={cleanText(description, 200)} />;
  }
  if (service.state !== 'running') {
    const word = service.state === 'changing' ? 'Changing' : 'Stopped';
    return <StateWord state="off" word={word} beside={changed} second={cleanText(description, 200)} />;
  }
  const memory = service.memory ?? sum(members, MEASURES.memory);
  return (
    <StateWord state="fine" word="Running" second={changed}>
      <SmallFigure value={coresParts(sum(members, MEASURES.cpu)).number} label="cores" />
      <SmallFigure value={size(memory)} label="memory" />
    </StateWord>
  );
}

/** The last three lines, or the way to why they cannot be read. */
function Log({ name }: { name: string }) {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const open = useOpenPage();
  const now = useNow();
  const old = frame.tooOldFor.includes('logs');
  const may = frame.permissions.logs;
  const { data, error, reload } = useAnswer(
    old || !may ? null : `log ${name} ${now}`,
    frame.status === 'online',
    async () => {
      const { query, keeps } = asked({ source: name, severity: null, search: null });
      // A program that is not a unit is searched for by its name, and picked from what is found.
      const lines = await connection.logs({ ...query, limit: query.service ? 3 : 200 });
      return lines.filter(keeps).slice(-3);
    },
  );
  const all = () => open('logs', { service: name });
  if (old) return null;
  if (!may) return <ListRow icon="lock" title="Log" second="This phone may not read it" onPress={all} />;
  return (
    <View>
      <SectionTitle title="Log" link={{ label: 'All lines', onPress: all }} />
      {data?.map((line, index) => (
        <LogLine
          key={`${line.time} ${index}`}
          time={clockExactly(line.time)}
          source={clean(line.source)}
          text={line.message.slice(0, 500)}
          severity={line.severity === 'critical' ? 'error' : line.severity}
          onPress={all}
        />
      ))}
      {!data && !error ? <WaitingRow /> : null}
      {!data && error ? <Says text={cleanText(error, 300)} onRetry={reload} /> : null}
      {data?.length === 0 ? <Says text="It wrote nothing that is still kept." /> : null}
    </View>
  );
}

function Facts({ service }: { service: Service }) {
  const { connection } = useEntry();
  const open = useOpenPage();
  useOnce(connection, 'ports');
  const ports = useMemberPorts(belongs(service.name));
  const main = usePick(connection, ({ live }) => {
    const process = live.processes.find((one) => one.pid === service.pid);
    return process ? `${process.pid} ${process.started} ${process.name}` : null;
  });
  // Not every unit with processes has a main one.
  const none = usePick(connection, ({ live }) => !live.processes.some(belongs(service.name)));
  const runs = service.state === 'running';
  const [pid, started, ...name] = main?.split(' ') ?? [];
  return (
    <View>
      <SectionTitle title="This service" />
      {runs && service.description ? (
        <Text kind="paragraph" color="textQuiet" style={styles.description}>
          {cleanText(service.description, 200)}
        </Text>
      ) : null}
      {pid ? (
        <FactRow name="Process" value={pid} onPress={() => open('process', { pid, started: started!, name: name.join(' ') })} />
      ) : none ? (
        <FactRow name="Processes" value="None" />
      ) : null}
      <FactRow name="Open ports" value={ports} onPress={ports === 'None' ? undefined : () => open('ports')} />
      {service.enabled === null ? null : <FactRow name="Starts with the system" value={service.enabled ? 'Yes' : 'No'} />}
      {service.restarts === null ? null : <FactRow name="Restarted by itself" value={plural(service.restarts, 'time')} />}
    </View>
  );
}

const styles = StyleSheet.create({
  action: { paddingHorizontal: space.margin },
  description: { paddingHorizontal: space.margin, paddingBottom: space.inner },
});
