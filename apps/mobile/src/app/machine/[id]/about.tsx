import { useRouter } from 'expo-router';
import { StyleSheet, View } from 'react-native';
import { allowAllCommand, asAdministrator } from '@pocketop/client/admin.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import {
  capacity,
  clock,
  dateAndYear,
  offsetName,
  partOf,
  plural,
  share,
  size,
  sizeParts,
  uptime,
  when,
} from '@pocketop/client/format.ts';
import { isLongterm } from '@pocketop/client/kernels.ts';
import { splitHost } from '@pocketop/client/link.ts';
import { batteryWords } from '@pocketop/client/measures.ts';
import { minutesAhead, sizeBytes, yearsOf } from '@pocketop/client/recording.ts';

import { copy } from '@/copy';
import { useMachineState } from '@/machines';
import { Result } from '@/ui/alerts';
import { Command } from '@/ui/first-run';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage, useSay } from '@/ui/page';
import { FactRow, ListRow, SectionTitle, WaitingRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Figure } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';

const NEEDS = { cpu: true, memory: true, disks: true, networks: true, gpus: true, batteries: true };

export default function About() {
  const { connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  return (
    <MachinePage title="About this machine" state={state}>
      <Facts state={state} />
    </MachinePage>
  );
}

const RIGHTS = [
  ['kill', 'End processes', 1],
  ['services', 'Restart services', 1],
  ['alerts', 'Change alerts and quiet hours', 1],
  ['logs', 'Read logs', 2],
  ['settings', 'Change what is recorded', 2],
  ['invite', 'Let your other devices in', 9],
] as const;

const wrapping = (addresses: string[]) => addresses.join('\n').replaceAll(':', ':\u200b');

function Facts({ state }: { state: ReturnType<typeof useMachineState> }) {
  const { machine, connection } = useEntry();
  const router = useRouter();
  const say = useSay();
  const online = state.status === 'online';
  const now = useNow();
  // Again each minute: who is connected changes, and the agent can have started anew.
  const { data: status } = useAnswer(`status ${Math.floor(now / 60_000)}`, online, () => connection.status());
  const records = !state.tooOldFor.includes('recording');
  const { data: recording } = useAnswer(records ? 'recording' : null, online, () => connection.recording());

  const system = status ? clean(status.system) : '';
  const kernel = status?.kernel ? clean(status.kernel) : null;
  const { cpu, memory, disks, networks, gpus, batteries, uptimeSecs, time } = state.live;
  const ahead = minutesAhead(status?.utcOffset, now);
  const addresses = status?.addresses.length
    ? status.addresses.map((address) => clean(address))
    : machine.hosts.map((host) => splitHost(host)?.host ?? host);
  // The interfaces that a phone can reach it over, and those with a cable or a radio.
  const reached = new Set(status?.addresses);
  const interfaces = networks.filter(
    (one) => one.addresses?.length && (one.physical || one.addresses.some((address) => reached.has(address))),
  );
  const problems = status?.problems.map((problem) => cleanText(problem, 500)) ?? [];
  // Says nothing before the machine has said what this phone may do, nor once it refused the phone.
  const rights = state.hostName && state.status !== 'refused' ? RIGHTS.filter(([, , level]) => state.level >= level) : [];
  const all = rights.every(([right]) => state.permissions[right]);
  const { command } = asAdministrator(allowAllCommand(clean(machine.device), state.level), system);
  const most = recording && sizeBytes(recording.values.maxSize);
  const history =
    status &&
    [
      most ? partOf(status.databaseBytes, most) : size(status.databaseBytes),
      status.oldest !== null && `back to ${dateAndYear(status.oldest)}`,
    ]
      .filter(Boolean)
      .join(', ');

  const years = yearsOf(status?.oldest ?? null, now);

  const cannot = status ? (
    <View>
      <SectionTitle title="Cannot be measured" />
      {problems.length === 0 ? (
        <Text kind="paragraph" color="textQuiet" style={styles.text}>
          {`Nothing. Pocketop can read everything on ${machine.name}.`}
        </Text>
      ) : (
        problems.map((problem) => <Result key={problem} kind="note" text={problem} />)
      )}
    </View>
  ) : null;

  return (
    <Sheet>
      {problems.length > 0 ? cannot : null}
      <View>
        <SectionTitle title="Machine" />
        {status ? (
          <>
            <FactRow name="System" value={system} />
            {kernel ? <FactRow name="Kernel" value={kernel} longterm={isLongterm(kernel, system)} /> : null}
          </>
        ) : online ? (
          <WaitingRow />
        ) : null}
        {uptimeSecs > 0 ? (
          <FactRow name="Up" value={uptime(uptimeSecs)} second={`since ${when(time - uptimeSecs * 1000, now)}`} />
        ) : null}
        {ahead === null || status?.utcOffset == null ? null : (
          <FactRow name="Time there" value={clock(now + ahead * 60_000)} second={offsetName(status.utcOffset)} />
        )}
      </View>
      {cpu || memory ? (
        <View>
          <SectionTitle title="Hardware" />
          {cpu ? <FactRow name="Processor" value={`${clean(cpu.model)}, ${plural(cpu.cores.length, 'thread')}`} /> : null}
          {memory ? (
            <>
              <FactRow name="Memory" value={capacity(memory.total)} />
              <FactRow name="Swap" value={memory.swapTotal > 0 ? capacity(memory.swapTotal) : 'None'} />
            </>
          ) : null}
          {gpus.map((gpu, index) => (
            <FactRow
              key={index}
              name="Graphics card"
              value={[clean(gpu.name), gpu.memoryTotal && capacity(gpu.memoryTotal)].filter(Boolean).join(', ')}
            />
          ))}
          {batteries.map((battery, index) => (
            <FactRow key={index} name="Battery" value={share(battery.percent)} second={batteryWords(battery)} />
          ))}
        </View>
      ) : null}
      {disks.length > 0 ? (
        <View>
          <SectionTitle title="Disks" />
          {disks.map((disk) => (
            <FactRow
              key={disk.mount}
              name={clean(disk.mount)}
              value={capacity(disk.total)}
              second={disk.total > 0 ? `${share((disk.used / disk.total) * 100)} used` : undefined}
            />
          ))}
        </View>
      ) : null}
      <View>
        <SectionTitle title="Network" />
        {/* One address a line. A long one of IPv6 may wrap, after a colon and not inside a group. */}
        {interfaces.length > 0 ? (
          interfaces.map((one) => (
            <FactRow
              key={one.name}
              name={clean(one.name)}
              value={wrapping(one.addresses!.map((address) => clean(address)))}
            />
          ))
        ) : (
          <FactRow name={addresses.length > 1 ? 'Addresses' : 'Address'} value={wrapping(addresses)} />
        )}
      </View>
      <View>
        <SectionTitle title="Pocketop there" />
        {status ? (
          <>
            <View style={styles.figures}>
              <View style={styles.figure}>
                <Figure start name="CPU" value={status.cpu.toFixed(1)} unit="% of one core" />
              </View>
              <View style={styles.figure}>
                <Figure start name="Memory" value={sizeParts(status.memory).number} unit={sizeParts(status.memory).unit} />
              </View>
            </View>
            <FactRow name="Version of Pocketop" value={clean(status.version)} />
            {status.update ? <FactRow name="New version" value={`${clean(status.update)} is out`} /> : null}
            <FactRow name="Running since" value={when(status.started, now)} />
            <FactRow name="Connected now" value={String(status.clients)} />
          </>
        ) : null}
        <FactRow name="Certificate" value={machine.fingerprint.slice(0, 16)} />
      </View>
      <View>
        <SectionTitle title={years ? `${years === 1 ? 'A year' : `${years} years`} of ${machine.name}` : 'History'} />
        <ListRow
          icon="history"
          title="What it records"
          second={history || undefined}
          onPress={() => router.push({ pathname: '/machine/[id]/records', params: { id: machine.fingerprint } })}
        />
        {years ? (
          <Text kind="paragraph" color="textQuiet" style={styles.text}>
            {`The oldest value was written on ${dateAndYear(status!.oldest!)} at ${clock(status!.oldest!)}.`}
          </Text>
        ) : null}
      </View>
      {problems.length === 0 ? cannot : null}
      {rights.length > 0 ? (
        <View>
          <SectionTitle title="What this phone may do" />
          <FactRow name="Look" value="Yes" />
          {rights.map(([right, name]) => (
            <FactRow key={right} name={name} value={state.permissions[right] ? 'Yes' : 'No'} />
          ))}
          <FactRow name="ID of this phone" value={clean(machine.device)} />
          <Text kind="paragraph" color="textQuiet" style={styles.text}>
            {`To ${all ? 'change this' : 'let it do more'}, run this command on ${machine.name}${system.startsWith('Windows') ? ' in a terminal as administrator' : ''}. It sets all rights at once, so leave out what this phone should not do.`}
          </Text>
          <View style={styles.command}>
            <Command command={command} onCopy={() => copy(command).then(() => say({ text: 'Copied' }))} />
          </View>
        </View>
      ) : null}
    </Sheet>
  );
}

const styles = StyleSheet.create({
  text: { paddingHorizontal: space.margin, paddingVertical: 8 },
  figures: { flexDirection: 'row', paddingHorizontal: space.margin, gap: space.margin },
  figure: { flex: 1 },
  command: { paddingHorizontal: space.margin },
});
