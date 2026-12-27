import { useRouter } from 'expo-router';
import { StyleSheet, View } from 'react-native';

import { copy } from '@/copy';
import { allowAllCommand, asAdministrator } from '@/lib/admin';
import { clean, cleanText } from '@/lib/check';
import { dateAndYear, partOf, plural, size, sizeParts } from '@/lib/format';
import { isLongterm } from '@/lib/kernels';
import { splitHost } from '@/lib/link';
import { sizeBytes } from '@/lib/recording';
import { useMachineState } from '@/machines';
import { AlertLine, Result } from '@/ui/alerts';
import { Command } from '@/ui/first-run';
import { useAnswer, useEntry } from '@/ui/machine';
import { lostText, MachinePage, useSay } from '@/ui/page';
import { FactRow, ListRow, SectionTitle, WaitingRow } from '@/ui/rows';
import { Sheet } from '@/ui/sheet';
import { Figure } from '@/ui/stage';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';

const NEEDS = { cpu: true };

export default function About() {
  const { connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  return (
    <MachinePage title="About this machine" state={state}>
      {state.status === 'offline' || state.status === 'refused' ? (
        <AlertLine severity="connection" text={lostText(state)} />
      ) : null}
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
] as const;

function Facts({ state }: { state: ReturnType<typeof useMachineState> }) {
  const { machine, connection } = useEntry();
  const router = useRouter();
  const say = useSay();
  const online = state.status === 'online';
  const { data: status } = useAnswer('status', online, () => connection.status());
  const records = !state.tooOldFor.includes('recording');
  const { data: recording } = useAnswer(records ? 'recording' : null, online, () => connection.recording());

  const system = status ? clean(status.system) : '';
  const kernel = status?.kernel ? clean(status.kernel) : null;
  const { cpu } = state.live;
  const addresses = status?.addresses.length
    ? status.addresses.map((address) => clean(address))
    : machine.hosts.map((host) => splitHost(host)?.host ?? host);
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
        {cpu ? <FactRow name="Processor" value={`${clean(cpu.model)}, ${plural(cpu.cores.length, 'thread')}`} /> : null}
        {/* One a line. A long one of IPv6 may wrap, after a colon and not inside a group. */}
        <FactRow name={addresses.length > 1 ? 'Addresses' : 'Address'} value={addresses.join('\n').replaceAll(':', ':\u200b')} />
        <FactRow name="Certificate" value={machine.fingerprint.slice(0, 16)} />
        {status ? <FactRow name="Version of Pocketop" value={clean(status.version)} /> : null}
        {status?.update ? <FactRow name="New version" value={`${clean(status.update)} is out`} /> : null}
      </View>
      {status ? (
        <View>
          <SectionTitle title="What Pocketop uses there" />
          <View style={styles.figures}>
            <View style={styles.figure}>
              <Figure start name="CPU" value={status.cpu.toFixed(1)} unit="% of one core" />
            </View>
            <View style={styles.figure}>
              <Figure start name="Memory" value={sizeParts(status.memory).number} unit={sizeParts(status.memory).unit} />
            </View>
          </View>
        </View>
      ) : null}
      <View>
        <SectionTitle title="History" />
        <ListRow
          icon="history"
          title="What it records"
          second={history || undefined}
          onPress={() => router.push({ pathname: '/machine/[id]/records', params: { id: machine.fingerprint } })}
        />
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
