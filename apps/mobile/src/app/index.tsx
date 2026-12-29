import { Redirect, useFocusEffect, useRouter } from 'expo-router';
import { useCallback, useEffect, useState } from 'react';
import { BackHandler, StyleSheet, View } from 'react-native';
import { FlatList, GestureDetector, RefreshControl } from 'react-native-gesture-handler';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { plural, since } from '@pocketop/client/format.ts';
import { matching } from '@pocketop/client/order.ts';

import { hasNew } from '@/lib/notifications';
import { sheetFor } from '@/lib/telemetry';
import { useMachines, type Entry } from '@/machines';
import { takeNews } from '@/news';
import { useNotifications } from '@/notifications';
import { askForRow } from '@/reading';
import { useSettings } from '@/settings';
import { useConsent } from '@/telemetry';
import { useAwake } from '@/ui/awake';
import { TopBar } from '@/ui/bars';
import { Button, IconButton } from '@/ui/button';
import { LARGE_ROW_NEEDS, useGlance, useListed } from '@/ui/glance';
import { Spark } from '@/ui/graphs/spark';
import { OfMachine, useAnswer } from '@/ui/machine';
import { MachineMenu } from '@/ui/machine-menu';
import { AddMachineRow, LineAboveList, MachineRow, MachineRowEmpty } from '@/ui/machine-row';
import { useNow } from '@/ui/now';
import { Page } from '@/ui/page';
import { Sheet } from '@/ui/sheet';
import { StillRunning, useFarPull } from '@/ui/still-running';
import { SmallRow, TagChips } from '@/ui/switch-machine';
import { Text } from '@/ui/text';
import { space, useTheme } from '@/ui/theme';
import { UpdateLine } from '@/ui/update-line';
import { usePick, usePresent } from '@/ui/use-live';
import phone from '../../modules/pocketop-phone';

/** More machines than this stand in small rows, with a search. */
const MOST_LARGE = 10;

export default function Machines() {
  const entries = useMachines();
  const router = useRouter();
  const { welcomed } = useSettings();
  const asks = sheetFor(useConsent()) !== null;
  // Only from here, so that it never stands before what a link or a message opened, and not over the
  // question about usage data. Without machines it opens nothing, and only notes what is not new.
  const waits = asks && entries.length > 0;
  useFocusEffect(
    useCallback(() => {
      if (!waits && takeNews()) router.push('/settings/news');
    }, [waits, router]),
  );
  if (entries.length === 0 && !welcomed) return <Redirect href="/welcome" />;
  return <MachineList />;
}

export function MachineList() {
  const entries = useMachines();
  const router = useRouter();
  const theme = useTheme();
  const notifications = useNotifications();
  const now = useNow();
  const { bottom } = useSafeAreaInsets();
  const machines = useListed(entries);
  const [search, setSearch] = useState<string | null>(null);
  const [tag, setTag] = useState<string | null>(null);

  const many = machines.length > MOST_LARGE;
  const searching = search !== null && many;
  useEffect(() => {
    if (!searching) return;
    const back = BackHandler.addEventListener('hardwareBackPress', () => {
      setSearch(null);
      return true;
    });
    return () => back.remove();
  }, [searching]);

  const tagged = many && tag !== null && machines.some(({ tags }) => tags.includes(tag)) ? tag : null;
  const visible = searching
    ? matching(machines, search)
    : tagged === null
      ? machines
      : machines.filter(({ tags }) => tags.includes(tagged));
  const connected = machines.filter(({ status }) => status === 'online').length;
  const connecting = machines.some(({ status }) => status === 'connecting');
  const [pulled, setPulled] = useState(false);
  // The pull ends when no attempt is under way.
  useEffect(() => {
    if (!pulled || connecting) return;
    const timer = setTimeout(() => {
      setPulled(false);
      phone.tick().catch(console.warn);
    }, 500);
    return () => clearTimeout(timer);
  }, [pulled, connecting]);
  const [held, setHeld] = useState<Entry | null>(null);
  const [menu, setMenu] = useState(false);
  const holdMachine = (entry: Entry) => {
    phone.tick().catch(console.warn);
    setHeld(entry);
    setMenu(true);
  };
  useAwake(connected > 0);
  const { gesture, scrolledTo, wasFar } = useFarPull();
  /** Pulled much further than needed, which gets an answer in words. */
  const [asked, setAsked] = useState(false);
  const refresh = () => {
    setPulled(true);
    if (wasFar()) setAsked(true);
    for (const { machine, connection } of entries) {
      // Skips the pause before the next attempt. Does nothing where a connection is there.
      connection.start();
      if (connection.state.status === 'online') askForRow(machine.fingerprint, connection, 0);
    }
  };
  const openMachine = ({ machine }: Entry) =>
    router.push({ pathname: '/machine/[id]', params: { id: machine.fingerprint } });

  const openGiant = () => {
    phone.tick().catch(console.warn);
    router.push('/giant');
  };

  const settings = <IconButton icon="settings" label="Settings" onPress={() => router.push('/settings')} />;
  const top = searching ? (
    <TopBar search={{ label: 'Search machines and tags', value: search, onChange: setSearch }} onBack={() => setSearch(null)} />
  ) : (
    <>
      <TopBar
        start
        title="Machines"
        onHoldTitle={machines.length > 0 ? openGiant : undefined}
        actions={
          <>
            {many ? <IconButton icon="search" label="Search" onPress={() => setSearch('')} /> : null}
            {machines.length > 0 ? (
              <IconButton
                icon="bell"
                label="Notifications"
                isNew={hasNew(notifications, now)}
                onPress={() => router.push('/notifications')}
              />
            ) : null}
            {settings}
          </>
        }
      />
      <UpdateLine />
    </>
  );

  if (machines.length === 0) {
    return (
      <Page top={top}>
        <NoMachines onAdd={() => router.push('/add')} />
      </Page>
    );
  }

  const text = searching
    ? `${visible.length} of ${machines.length}, by name or tag`
    : `${plural(machines.length, 'machine')}${connecting ? `, ${connected} connected` : ''}`;
  return (
    <Page top={top} scrolls={false}>
      <LineAboveList text={text} note="CPU, last 24 hours" />
      {many && !searching ? <TagChips machines={machines} tag={tagged} onChange={setTag} top={0} bottom={12} /> : null}
      {asked ? (
        <StillRunning
          machines={machines.map(({ name, status, entry: { machine } }) => ({
            name,
            status,
            lastSeen: machine.lastSeen,
          }))}
          asking={pulled}
          onGone={() => setAsked(false)}
        />
      ) : null}
      <Sheet style={styles.sheet}>
        <GestureDetector gesture={gesture}>
          <View style={styles.fill} collapsable={false}>
            <FlatList
              simultaneousWith={gesture}
              data={visible}
              keyExtractor={({ entry }) => entry.machine.fingerprint}
              renderItem={({ item }) =>
                many ? (
                  <SmallRow entry={item.entry} onPress={() => openMachine(item.entry)} onLongPress={() => holdMachine(item.entry)} />
                ) : (
                  <LargeRow entry={item.entry} onPress={() => openMachine(item.entry)} onLongPress={() => holdMachine(item.entry)} />
                )
              }
              refreshControl={
                <RefreshControl
                  simultaneousWith={gesture}
                  refreshing={pulled && !asked}
                  onRefresh={refresh}
                  colors={[theme.accent]}
                  progressBackgroundColor={theme.sheet}
                />
              }
              onScroll={({ nativeEvent }) => scrolledTo(nativeEvent.contentOffset.y)}
              keyboardShouldPersistTaps="handled"
              // Each row watches its machine, so no more are kept than one screen above and below.
              windowSize={3}
              contentContainerStyle={[styles.list, { paddingBottom: Math.max(space.stage, bottom) }]}
              ListFooterComponent={searching ? undefined : <AddMachineRow small={many} onPress={() => router.push('/add')} />}
            />
          </View>
        </GestureDetector>
      </Sheet>
      {held ? (
        <OfMachine key={held.machine.fingerprint} entry={held}>
          <MachineMenu visible={menu} onClose={() => setMenu(false)} />
        </OfMachine>
      ) : null}
    </Page>
  );
}

function LargeRow({ entry, onPress, onLongPress }: { entry: Entry; onPress: () => void; onLongPress: () => void }) {
  const router = useRouter();
  const at = useGlance(entry, LARGE_ROW_NEEDS);
  const now = useNow();
  const { connection } = entry;
  const edits = usePick(connection, (state) => state.edits);
  const rules = useAnswer(at.front ? `rules ${edits}` : null, at.front !== undefined, () => connection.rules());
  const [said] = usePresent(connection, rules.data, at.front ? [at.front] : []);
  return (
    <MachineRow
      name={entry.machine.name}
      state={at.state}
      cpu={at.cpu}
      system={at.system}
      kernel={at.kernel}
      longterm={at.longterm}
      memory={at.memory}
      disk={at.disk}
      heat={at.heat}
      words={at.words}
      todo={
        at.problem
          ? {
              text: at.problem,
              action: at.state === 'refused' ? { label: 'Pair again', onPress: () => router.push('/add') } : undefined,
            }
          : undefined
      }
      alert={at.alert && { ...at.alert, text: said?.message, since: at.front && since(at.front.since, now) }}
      graph={<Spark points={at.points} range={at.range} />}
      onPress={onPress}
      onLongPress={onLongPress}
    />
  );
}

/** Before the first machine: the form of the list, fading out, and what to do. */
function NoMachines({ onAdd }: { onAdd: () => void }) {
  return (
    <Sheet>
      <View>
        <View importantForAccessibility="no-hide-descendants">
          {[1, 0.8, 0.6, 0.35, 0.15].map((opacity) => (
            <View key={opacity} style={{ opacity }}>
              <MachineRowEmpty />
            </View>
          ))}
        </View>
        <View style={styles.what}>
          <Text kind="title" accessibilityRole="header">
            No machines yet
          </Text>
          <Text kind="paragraph" color="textQuiet" style={styles.how}>
            Run <Text kind="paragraph">pocketop pair</Text> on a machine with Pocketop. It shows a QR code to scan here.
          </Text>
          <Button label="Add a machine" onPress={onAdd} />
          <Text kind="secondLine" color="textQuiet" style={styles.note}>
            This app connects to your machines directly. There is no account and no server in between.
          </Text>
        </View>
      </View>
    </Sheet>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  sheet: { flex: 1, paddingTop: 0, paddingBottom: 0, overflow: 'hidden' },
  list: { paddingTop: 12 },
  what: { paddingHorizontal: space.margin },
  how: { marginTop: 8, marginBottom: 24 },
  note: { marginTop: 16 },
});
