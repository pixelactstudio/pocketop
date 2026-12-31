// The Overview: one measurement large with its last minute, all others as rows, who is busiest,
// and the ways to health, ports and logs.
import { useRouter } from 'expo-router';
import { useState, type ComponentProps } from 'react';
import { View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { groupPorts } from '@pocketop/client/addresses.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { ENERGY_STEP, kwhByPart, POWER } from '@pocketop/client/energy.ts';
import { inSteps } from '@pocketop/client/fired.ts';
import {
  capacity,
  clock,
  clockExactly,
  count,
  energy,
  heat,
  heatParts,
  midnight,
  partOf,
  plural,
  power,
  share,
  since,
  size,
  sizeParts,
  speed,
  speedParts,
  uptime,
  type Scale,
} from '@pocketop/client/format.ts';
import { byArea, fine, health, relevant } from '@pocketop/client/health.ts';
import { isLongterm } from '@pocketop/client/kernels.ts';
import { curve, NOTHING, percent, sum, watts } from '@pocketop/client/live.ts';
import {
  batteryWords,
  inUnit,
  kernelName,
  loadText,
  memoryParts,
  processorName,
  samplesOf,
} from '@pocketop/client/measures.ts';
import { busiestPrograms, byUse, containerOrName, MEASURES, slices } from '@pocketop/client/programs.ts';
import { highestToday, nearestToLimit } from '@pocketop/client/range.ts';
import { repeated, saidOf } from '@pocketop/client/said.ts';
import { diskSensor, graphicsLimit, nearLimit, processorSensor, sensorName } from '@pocketop/client/sensors.ts';
import { niceTop } from '@pocketop/client/series.ts';

import { gpuName, shownGpu } from '@/lib/gpus';
import { firingOn } from '@/lib/notifications';
import { useAlerts, useMachineState } from '@/machines';
import { useNotifications } from '@/notifications';
import { useSettings } from '@/settings';
import { AlertLine } from '@/ui/alerts';
import { TopBar } from '@/ui/bars';
import { Chips, IconButton } from '@/ui/button';
import { Stage } from '@/ui/fold';
import { useKept } from '@/ui/kept';
import { LastMinute } from '@/ui/last-minute';
import { useAnswer, useEntry, useNightWatch } from '@/ui/machine';
import { MachineMenu } from '@/ui/machine-menu';
import { Offline } from '@/ui/offline';
import { useNow } from '@/ui/now';
import { liveOf, LostLine, Page } from '@/ui/page';
import { useForm } from '@/ui/panes';
import { ProgramRows, useOpenPage, useOpenRunning } from '@/ui/program-rows';
import { usePull } from '@/ui/pull';
import { FootLine, ListRow, SectionTitle, WaitingRow } from '@/ui/rows';
import { Halves, Sheet } from '@/ui/sheet';
import { Figure, Headline, Legend, NamesAndValues, type Vital } from '@/ui/stage';
import { SwitchMachine } from '@/ui/switch-machine';
import { useFrame, useOnce, usePick, usePresent, useWatch } from '@/ui/use-live';
import { Unusual } from '@/ui/why';
import { Waiting } from '@/ui/waiting';

/** `busiest` and not all processes, which cost the most to read. */
const NEEDS = {
  cpu: true,
  memory: true,
  disks: true,
  networks: true,
  temperatures: true,
  batteries: true,
  gpus: true,
  busiest: true,
};

const CHIPS = ['CPU', 'Memory', 'Network', 'Disks', 'Graphics card'] as const;
type Chosen = (typeof CHIPS)[number];

export default function Overview() {
  const { machine, connection } = useEntry();
  const router = useRouter();
  const night = useNightWatch();
  const { bottom } = useSafeAreaInsets();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  useOnce(connection, 'ports');
  const [sheet, setSheet] = useState<'switch' | 'menu' | null>(null);
  const close = () => setSheet(null);
  return (
    <Page
      pull={usePull(connection, frame, false)}
      toastBottom={88 + bottom}
      top={
        <>
          <TopBar
            title={machine.name}
            onBack={() => router.back()}
            onSwitch={() => setSheet('switch')}
            live={liveOf(frame)}
            onHoldLive={night}
            actions={<IconButton icon="more" label="More" onPress={() => setSheet('menu')} />}
          />
          <LostLine state={frame} />
        </>
      }
    >
      {frame.live.time === 0 ? (
        <>
          <Firing />
          {frame.status === 'offline' || frame.status === 'refused' ? <Offline state={frame} tabs /> : <Waiting state={frame} />}
        </>
      ) : (
        <Values />
      )}
      <SwitchMachine visible={sheet === 'switch'} onClose={close} />
      <MachineMenu visible={sheet === 'menu'} onClose={close} />
    </Page>
  );
}

/** The worst alert of this machine that is not ignored. */
function Firing() {
  const { machine, connection } = useEntry();
  const open = useOpenPage();
  const online = usePick(connection, ({ status }) => status === 'online');
  const now = useNow();
  // Services that failed for the same rule are one line already.
  const [first, ...others] = repeated(firingOn(useNotifications(), machine.fingerprint, now).filter(({ severity }) => severity !== 'info'));
  const alert = first?.[0];
  const edits = usePick(connection, (state) => state.edits);
  const rules = useAnswer(alert ? `rules ${edits}` : null, online, () => connection.rules());
  const [said] = usePresent(connection, rules.data, alert ? [alert] : []);
  if (!alert || !online) return null;
  return (
    <AlertLine
      severity={alert.severity === 'critical' ? 'critical' : 'warning'}
      text={saidOf(cleanText(said!.message, 200)).line}
      since={others.length > 0 ? `and ${others.length} more` : since(alert.since, now)}
      onPress={() => open('alert', { rule: alert.rule, subject: alert.subject, since: String(alert.since) })}
    />
  );
}

function Values() {
  const { connection } = useEntry();
  const [chosen, setChosen] = useKept<Chosen>('chip', () => 'CPU');
  const network = usePick(connection, ({ live }) => live.networks.some(({ physical }) => physical));
  const disks = usePick(connection, ({ live }) => live.disks.length > 0);
  const gpu = usePick(connection, ({ live }) => live.gpus.length > 0);
  const has: Record<Chosen, boolean> = { CPU: true, Memory: true, Network: network, Disks: disks, 'Graphics card': gpu };
  const table = useForm().form === 'table';
  // What the chosen one showed can be gone, such as a card that was taken out.
  const shown = has[chosen] ? chosen : 'CPU';
  return (
    <>
      <Stage
        before={
          <>
            <Firing />
            <Unusual />
          </>
        }
        after={<Chips label="What the graph shows" options={CHIPS.filter((chip) => has[chip])} value={shown} onChange={setChosen} />}
      >
        {shown === 'CPU' ? <CpuStage /> : null}
        {shown === 'Memory' ? <MemoryStage /> : null}
        {shown === 'Network' ? <NetworkStage /> : null}
        {shown === 'Disks' ? <DisksStage /> : null}
        {shown === 'Graphics card' ? <GpuStage /> : null}
      </Stage>
      <Sheet tabs>
        {table ? (
          <Halves
            left={
              <>
                <Measures chosen={shown} />
                <More />
              </>
            }
            right={
              <>
                <Busiest />
                <Foot />
              </>
            }
          />
        ) : (
          <>
            <Measures chosen={shown} />
            <Busiest />
            <More />
            <Foot />
          </>
        )}
      </Sheet>
    </>
  );
}

/** A temperature below a large number, amber when it comes close to its limit. */
const hot = (celsius: number, limit: number | null, scale: Scale): Vital => ({
  icon: 'heat',
  label: 'Temperature',
  value: heat(celsius, scale),
  of: limit === null ? undefined : `of ${heatParts(limit, scale).number}`,
  sign: nearLimit(celsius, limit),
});
const drawn = (watts: number): Vital => ({ icon: 'power', label: 'Power', value: power(watts) });

/** What every stage needs: the live values, whether they are old, and the way to their page. */
function useStage(page: string) {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const open = useOpenPage();
  return { state, old: state.status !== 'online', open: () => open(page) };
}

function CpuStage() {
  const { connection } = useEntry();
  const { state, old, open } = useStage('cpu');
  const now = useNow();
  const { data: recorded } = useAnswer(`highest ${Math.floor(now / 60_000)}`, !old, async () => {
    const range = { from: midnight(Date.now()), to: Date.now() };
    const series = await connection.history({ range, points: 500, metrics: ['cpu.used_percent'] });
    return series[0]?.points ?? [];
  });
  const { cpu, temperatures } = state.live;
  const { scale } = useSettings();
  const sensor = processorSensor(temperatures);
  const vitals: Vital[] = [
    ...(sensor ? [hot(sensor.celsius, sensor.critical, scale)] : []),
    ...(typeof cpu?.watts === 'number' ? [drawn(cpu.watts)] : []),
    ...(cpu?.load
      ? [{ icon: 'processor' as const, label: 'Load', value: `Load ${loadText(cpu.load[0])}`, of: cpu.cores.length ? `of ${cpu.cores.length}` : undefined }]
      : []),
  ];
  // The record is behind by up to a minute, so what was just seen counts as well.
  const seen = curve(state.recent, 'cpu', (live) => live.cpu?.usage);
  const highest =
    recorded &&
    highestToday([...recorded, ...seen.map(({ time, value }) => ({ time, average: value, peak: value }))], state.live.time);
  return (
    <>
      <Headline
        name="CPU"
        value={cpu ? share(cpu.usage) : '–'}
        below={cpu ? clean(processorName(cpu.model)) : 'No values yet'}
        vitals={vitals}
        old={old}
        onPress={open}
      >
        {highest ? <Figure name="Highest today" value={share(highest.peak)} unit={`at ${clock(highest.at)}`} /> : null}
      </Headline>
      <LastMinute
        state={state}
        what="CPU"
        format={share}
        onPress={open}
        samples={samplesOf(state.recent, 'cpu', (live) => (live.cpu ? [live.cpu.usage] : null))}
        top={100}
        scale={{ upper: '100%', middle: '50%' }}
      />
    </>
  );
}

function MemoryStage() {
  const { state, old, open } = useStage('memory');
  const { memory } = state.live;
  const { slices: largest, others } = slices(busiestPrograms(state.live).programs, 'memory', 5, memory?.used ?? 0);
  const names = largest.map(({ name }) => name);
  const used = memory ? sizeParts(memory.used) : { number: '–', unit: undefined };
  return (
    <>
      <Headline
        name="Memory"
        value={used.number}
        unit={used.unit}
        below={memory ? `${share(percent(memory.used, memory.total))} of ${capacity(memory.total)}` : 'No values yet'}
        old={old}
        onPress={open}
      >
        {used.unit === undefined ? null : (
          <Legend
            parts={largest.map((slice) => ({ name: clean(slice.name), value: inUnit(slice.memory, used.unit!) }))}
            rest={{ name: 'others', value: inUnit(others, used.unit) }}
          />
        )}
      </Headline>
      <LastMinute
        state={state}
        what="Memory by program"
        format={size}
        onPress={open}
        layers
        samples={samplesOf(state.recent, 'busiest', (live) =>
          live.memory ? memoryParts(busiestPrograms(live).programs, names, live.memory.used) : null,
        )}
        top={memory?.total ?? 1}
        scale={memory ? { upper: capacity(memory.total) } : undefined}
      />
    </>
  );
}

function NetworkStage() {
  const { connection } = useEntry();
  const { state, old, open } = useStage('network');
  const physical = state.live.networks.filter((one) => one.physical);
  const down = speedParts(sum(physical, (one) => one.downRate));
  const { programs } = busiestPrograms(state.live);
  const measured = programs.some(({ downRate }) => downRate !== null);
  const now = useNow();
  // Where it cannot be measured by program, the data of today stands there.
  const { data: today } = useAnswer(
    measured ? null : `data today ${Math.floor(now / 300_000)}`,
    !old,
    () => connection.usage({ from: midnight(Date.now()), to: Date.now() }),
  );
  const samples = samplesOf(state.recent, 'networks', (live) => {
    const own = live.networks.filter((one) => one.physical);
    return [sum(own, (one) => one.downRate), sum(own, (one) => one.upRate)];
  });
  const top = niceTop(Math.max(1024, ...samples.flatMap(({ values }) => values.map(Number))), 1024);
  return (
    <>
      <Headline
        name="Network"
        value={down.number}
        unit={`${down.unit} down`}
        below={`${speed(sum(physical, (one) => one.upRate))} up`}
        keys
        old={old}
        onPress={open}
      >
        {measured ? (
          <NamesAndValues
            caption="Using it now"
            rows={slices(programs, 'network', 3, 0, containerOrName).slices.map((slice) => ({
              name: clean(slice.name),
              value: speed(MEASURES.network(slice)),
            }))}
          />
        ) : today ? (
          <NamesAndValues
            caption="Today"
            rows={[
              { name: 'Received', value: size(sum(today, (app) => app.downBytes)) },
              { name: 'Sent', value: size(sum(today, (app) => app.upBytes)) },
            ]}
          />
        ) : null}
      </Headline>
      <LastMinute
        state={state}
        what="Download"
        format={speed}
        onPress={open}
        samples={samples}
        top={top}
        scale={{ upper: speed(top) }}
      />
    </>
  );
}

function DisksStage() {
  const { connection } = useEntry();
  const { state, old, open } = useStage('disks');
  const alerts = useAlerts(connection);
  const { disks } = state.live;
  const { scale } = useSettings();
  const warmest = diskSensor(state.live.temperatures);
  const read = speedParts(sum(disks, (disk) => disk.readRate));
  const fullest = [...disks].sort((a, b) => percent(b.used, b.total) - percent(a.used, a.total));
  // With more than four, the three fullest and how many there are besides them.
  const shown = fullest.length > 4 ? fullest.slice(0, 3) : fullest;
  const rows: ComponentProps<typeof NamesAndValues>['rows'][number][] = shown.map(({ mount, used, total, health }) => {
    const own = alerts.filter((alert) => alert.subject === mount);
    const isCritical = health?.failing || own.some(({ severity }) => severity === 'critical');
    return { name: clean(mount), value: share(percent(used, total)), sign: isCritical ? 'critical' : own.length > 0 ? 'warning' : undefined };
  });
  if (fullest.length > shown.length) {
    rows.push({ name: `${fullest.length - shown.length} more`, value: '' });
  }
  const samples = samplesOf(state.recent, 'disks', (live) => [
    sum(live.disks, (disk) => disk.readRate),
    sum(live.disks, (disk) => disk.writeRate),
  ]);
  const top = niceTop(Math.max(1024, ...samples.flatMap(({ values }) => values.map(Number))), 1024);
  return (
    <>
      <Headline
        name="Disks"
        value={read.number}
        unit={`${read.unit} read`}
        below={`${speed(sum(disks, (disk) => disk.writeRate))} written`}
        keys
        old={old}
        onPress={open}
      >
        <NamesAndValues
          caption={[plural(disks.length, 'disk'), warmest && heat(warmest.celsius, scale)].filter(Boolean).join(', ')}
          rows={rows}
        />
      </Headline>
      <LastMinute
        state={state}
        what="Reading"
        format={speed}
        onPress={open}
        samples={samples}
        top={top}
        scale={{ upper: speed(top) }}
      />
    </>
  );
}

function GpuStage() {
  const { machine } = useEntry();
  const { state, old, open } = useStage('gpu');
  const { scale } = useSettings();
  const { gpus } = state.live;
  // The chip is only there while there is a card.
  const gpu = gpus[shownGpu(gpus, machine.gpu)];
  if (!gpu) return null;
  const { memoryUsed, memoryTotal } = gpu;
  const below = [gpus.length > 1 && gpuName(clean(gpu.name)), gpu.asleep && 'Asleep'].filter(Boolean).join(', ');
  const vitals = gpu.asleep
    ? []
    : [
        ...(gpu.celsius === null ? [] : [hot(gpu.celsius, graphicsLimit(state.live.temperatures), scale)]),
        ...(gpu.watts === null ? [] : [drawn(gpu.watts)]),
      ];
  return (
    <>
      <Headline
        name="Graphics card"
        value={gpu.usage === null ? '–' : share(gpu.usage)}
        below={below || clean(gpu.name)}
        vitals={vitals}
        old={old}
        onPress={open}
      >
        {memoryUsed === null ? null : (
          <NamesAndValues
            caption={`Memory ${memoryTotal === null ? size(memoryUsed) : partOf(memoryUsed, memoryTotal)}`}
            rows={(gpu.programs ?? []).slice(0, 3).map((program) => ({
              name: clean(program.name),
              value: size(program.memory),
            }))}
          />
        )}
      </Headline>
      <LastMinute
        state={state}
        what="Graphics card"
        format={share}
        onPress={open}
        samples={samplesOf(state.recent, 'gpus', (live) => {
          const usage = live.gpus.find((one) => one.name === gpu.name)?.usage;
          return typeof usage === 'number' ? [usage] : null;
        })}
        top={100}
        scale={{ upper: '100%' }}
      />
    </>
  );
}

/** Every measurement but the chosen one, which stands above. */
function Measures({ chosen }: { chosen: Chosen }) {
  const { machine, connection } = useEntry();
  const state = useMachineState(connection);
  const alerts = useAlerts(connection);
  const { scale } = useSettings();
  const open = useOpenPage();
  const { cpu, memory, disks, networks, gpus, temperatures, batteries } = state.live;
  const old = state.status !== 'online';
  const physical = networks.filter((one) => one.physical);
  const full = [...disks].sort((a, b) => percent(b.used, b.total) - percent(a.used, a.total))[0];
  const fullAlert = alerts.find((alert) => alert.subject === full?.mount);
  const failing = disks.find(({ health }) => health?.failing);
  const gpu = gpus[shownGpu(gpus, machine.gpu)];
  const sensor = nearestToLimit(temperatures, [])[0];
  const battery = batteries[0];
  const drawn = watts(state.live);
  return (
    <View>
      {chosen !== 'CPU' && cpu ? (
        <ListRow
          icon="processor"
          title="CPU"
          second={cpu.load ? `Load ${cpu.load.map(loadText).join(', ')}` : clean(processorName(cpu.model))}
          value={share(cpu.usage)}
          old={old}
          onPress={() => open('cpu')}
        />
      ) : null}
      {chosen !== 'Memory' && memory ? (
        <ListRow
          icon="memory"
          title="Memory"
          second={`${share(percent(memory.used, memory.total))} of ${capacity(memory.total)}`}
          value={size(memory.used)}
          old={old}
          onPress={() => open('memory')}
        />
      ) : null}
      {chosen !== 'Network' && physical.length > 0 ? (
        <ListRow
          icon="network"
          title="Network"
          second={[
            `${speed(sum(physical, (one) => one.upRate))} up`,
            physical.length === 1 && clean(physical[0]!.name),
          ]
            .filter(Boolean)
            .join(', ')}
          value={speed(sum(physical, (one) => one.downRate))}
          unit="down"
          old={old}
          onPress={() => open('network')}
        />
      ) : null}
      {chosen !== 'Disks' && full ? (
        <ListRow
          icon="disk"
          title="Disks"
          second={
            failing
              ? `${clean(failing.mount)} is failing`
              : disks.length > 4
                ? `${clean(full.mount)}, fullest of ${disks.length} disks`
                : `${partOf(full.used, full.total)} on ${clean(full.mount)}`
          }
          sign={failing || fullAlert?.severity === 'critical' ? 'critical' : fullAlert ? 'warning' : undefined}
          value={share(percent(full.used, full.total))}
          old={old}
          onPress={() => open('disks')}
        />
      ) : null}
      {chosen !== 'Graphics card' && gpu ? (
        <ListRow
          icon="graphics"
          title={gpus.length > 1 ? gpuName(clean(gpu.name)) : 'Graphics card'}
          second={
            gpu.asleep
              ? 'Asleep'
              : [
                  gpu.memoryUsed !== null && gpu.memoryTotal !== null && partOf(gpu.memoryUsed, gpu.memoryTotal),
                  gpu.celsius !== null && heat(gpu.celsius, scale),
                  gpu.watts !== null && power(gpu.watts),
                ]
                  .filter(Boolean)
                  .join(', ')
          }
          value={gpu.usage === null ? undefined : share(gpu.usage)}
          old={old}
          onPress={() => open('gpu')}
        />
      ) : null}
      {sensor ? (
        <ListRow
          icon="heat"
          title="Temperatures"
          second={[sensorName(clean(sensor.label)), sensor.critical !== null && `limit ${heat(sensor.critical, scale)}`]
            .filter(Boolean)
            .join(', ')}
          sign={nearLimit(sensor.celsius, sensor.critical)}
          value={heat(sensor.celsius, scale)}
          old={old}
          onPress={() => open('heat')}
        />
      ) : null}
      {drawn === null ? null : <PowerRow drawn={drawn} old={old} />}
      {battery ? (
        <ListRow
          icon={battery.state === 'charging' ? 'charging' : 'battery'}
          title="Battery"
          second={[batteryWords(battery), battery.health !== null && `holds ${share(battery.health)}`].filter(Boolean).join(', ')}
          value={share(battery.percent)}
          old={old}
          onPress={() => open('battery')}
        />
      ) : null}
    </View>
  );
}

function PowerRow({ drawn, old }: { drawn: number; old: boolean }) {
  const { connection } = useEntry();
  const open = useOpenPage();
  const now = useNow();
  const { data: today } = useAnswer(`power today ${Math.floor(now / 300_000)}`, !old, async () => {
    const range = { from: midnight(Date.now()), to: Date.now() };
    const series = await inSteps((query) => connection.history(query), POWER, range, ENERGY_STEP);
    return kwhByPart(series, ENERGY_STEP, Date.now()).total;
  });
  return (
    <ListRow
      icon="power"
      title="Power"
      second={typeof today === 'number' ? `${energy(today)} today` : undefined}
      value={power(drawn)}
      old={old}
      onPress={() => open('power')}
    />
  );
}

function Busiest() {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const all = useOpenRunning();
  const { processes, programs } = busiestPrograms(state.live);
  const old = state.status !== 'online';
  if (programs.length === 0) {
    return (
      <View>
        <SectionTitle title="Busiest now" />
        <WaitingRow />
        <WaitingRow />
      </View>
    );
  }
  return (
    <View>
      <SectionTitle
        title={old ? 'Busiest then' : 'Busiest now'}
        note={old ? clockExactly(state.live.time) : undefined}
        link={old ? undefined : { label: `All ${count(processes)}`, onPress: all }}
      />
      <ProgramRows programs={byUse(programs, 'cpu').slice(0, 4)} old={old} />
    </View>
  );
}

function More() {
  const { connection } = useEntry();
  const open = useOpenPage();
  const frame = useFrame(connection);
  const old = frame.status !== 'online';
  const ruled = !frame.tooOldFor.includes('rules');
  const { data: rules } = useAnswer(ruled ? `rules ${frame.edits}` : null, !old, () => connection.rules());
  const alerts = useAlerts(connection);
  const ports = usePick(connection, ({ live }) => sum(groupPorts(live.ports), (group) => group.ports.length));
  const battery = usePick(connection, ({ live }) => live.batteries.length > 0);
  const gpu = usePick(connection, ({ live }) => live.gpus.length > 0);
  const temperature = usePick(connection, ({ live }) => live.temperatures.length > 0);
  // Only how many fire counts here, so the values themselves are not needed.
  const all = rules ? byArea(health(relevant(rules, { battery, gpu, temperature }), NOTHING, alerts)) : null;
  return (
    <View>
      {ruled ? (
        <ListRow
          icon="health"
          title="Health"
          value={all ? (all.length ? `${fine(all)} of ${all.length} fine` : 'No rules') : undefined}
          old={old}
          onPress={() => open('health')}
        />
      ) : null}
      <ListRow icon="ports" title="Open ports" value={ports ? String(ports) : undefined} old={old} onPress={() => open('ports')} />
      <ListRow icon="logs" title="Logs" old={old} onPress={() => open('logs')} />
    </View>
  );
}

const HUNDRED_DAYS = 100 * 86_400;

function Foot() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const up = usePick(connection, ({ live }) => uptime(live.uptimeSecs));
  const long = usePick(connection, ({ live }) => live.uptimeSecs >= HUNDRED_DAYS);
  const { data: status } = useAnswer('status', frame.status === 'online', () => connection.status());
  if (!status) return null;
  const system = clean(status.system);
  return (
    <FootLine
      system={system}
      kernel={status.kernel ? kernelName(clean(status.kernel), system) : undefined}
      longterm={isLongterm(status.kernel, system)}
      up={`up ${up}`}
      flag={long}
    />
  );
}
