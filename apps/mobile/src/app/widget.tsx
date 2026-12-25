// Sets up a widget: which machine, and for a graph which value. Android opens it when the person
// adds the widget or changes it.
import { useLocalSearchParams, useRouter } from 'expo-router';
import { useEffect, useState, type PropsWithChildren, type ReactNode } from 'react';
import { BackHandler, ScrollView, StyleSheet, useWindowDimensions, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useMachines } from '@/machines';
import { everyWords } from '@/lib/settings';
import { readForWidgets } from '@/phone';
import { useSettings } from '@/settings';
import { getReading, useReading } from '@/reading';
import { clean } from '@/lib/check';
import { valuesOf, type Shows } from '@/lib/widgets';
import { OptionRow } from '@/ui/alerts';
import { Button, Chips } from '@/ui/button';
import { useNow } from '@/ui/now';
import { Text } from '@/ui/text';
import { radius, space, useTheme } from '@/ui/theme';
import { Says } from '@/ui/waiting';
import { WidgetPreview } from '@/ui/widget-preview';

import phone, { type WidgetSetup } from '../../modules/pocketop-phone';

const GRAPHS = { CPU: 'cpu', Memory: 'memory', Network: 'network', Disks: 'disks' } as const satisfies Record<string, Shows>;
type Graph = keyof typeof GRAPHS;

export default function Widget() {
  const router = useRouter();
  const { id = '' } = useLocalSearchParams<{ id?: string }>();
  const [setup] = useState(() => (/^\d{1,9}$/.test(id) ? phone.widget(Number(id)) : null));
  const machines = useMachines();
  const needsMachine = setup !== null && setup.kind !== 'all' && setup.kind !== 'alerts';

  // The design has no bar on top, so Back is the way out.
  useEffect(() => {
    const subscription = BackHandler.addEventListener('hardwareBackPress', () => {
      leave(router);
      return true;
    });
    return () => subscription.remove();
  }, [router]);

  if (!needsMachine) {
    return (
      <Frame>
        <Says text="This widget is not there any more." />
      </Frame>
    );
  }
  if (machines.length === 0) {
    return (
      <Frame>
        <Says text="A widget shows one of your machines. Add one first." />
        <View style={styles.action}>
          <Button label="Add a machine" onPress={() => router.replace('/add')} />
        </View>
      </Frame>
    );
  }
  return <Choose id={Number(id)} setup={setup} />;
}

/** The home screen of the phone is below the app, and the list of machines is next in the app. */
function leave(router: ReturnType<typeof useRouter>) {
  router.dismissTo('/');
  phone.leave().catch(console.warn);
}

/** The sheet over the page, with the widget above it. */
function Frame({ above, children }: PropsWithChildren<{ above?: ReactNode }>) {
  const theme = useTheme();
  const { top, bottom } = useSafeAreaInsets();
  return (
    <View style={[styles.fill, { backgroundColor: theme.stage }]}>
      <ScrollView contentContainerStyle={[styles.grow, { paddingTop: top }]}>
        <View style={styles.above}>{above}</View>
        <View style={[styles.sheet, { backgroundColor: theme.sheet, paddingBottom: Math.max(36, bottom + 12) }]}>
          <View style={styles.grip}>
            <View style={[styles.line, { backgroundColor: theme.track }]} />
          </View>
          {children}
        </View>
      </ScrollView>
    </View>
  );
}

function Choose({ id, setup }: { id: number; setup: WidgetSetup }) {
  const router = useRouter();
  const machines = useMachines();
  const now = useNow();
  const { every } = useSettings();
  const { width } = useWindowDimensions();
  const [graph, setGraph] = useState<Graph>(
    () => (Object.keys(GRAPHS) as Graph[]).find((name) => GRAPHS[name] === setup.shows) ?? 'CPU',
  );
  const [chosen, setChosen] = useState(setup.machine);
  // The one from before can be removed.
  const machine = (machines.find((entry) => entry.machine.fingerprint === chosen) ?? machines[0]!).machine;
  const kind = setup.kind === 'graph' || setup.kind === 'battery' ? setup.kind : 'machine';
  const shows = kind === 'graph' ? GRAPHS[graph] : kind === 'battery' ? 'battery' : 'cpu';
  const reading = useReading(machine.fingerprint);

  // Without messages and widgets, nothing was read in the background so far.
  useEffect(() => {
    readForWidgets().catch(console.warn);
  }, []);

  const save = async () => {
    await phone.saveWidget(id, machine.fingerprint, shows);
    leave(router);
  };

  return (
    <Frame
      above={
        <WidgetPreview
          kind={kind}
          title={kind === 'battery' ? 'Battery' : kind === 'graph' ? graph : 'CPU'}
          name={machine.name}
          value={valuesOf(reading)[shows]}
          // The list of machines keeps a reading too, with nothing in it but the curve of its row.
          time={reading && reading.cpu !== null ? reading.time : undefined}
          now={now}
          width={width - 2 * space.margin}
        />
      }
    >
      <View style={styles.head}>
        <Text kind="bar" accessibilityRole="header">
          What the widget shows
        </Text>
        <Text color="textQuiet">
          {every === 0 ? 'The last 24 hours, read when you open the app' : `The last 24 hours, read every ${everyWords(every).every}`}
        </Text>
      </View>
      {kind === 'graph' ? (
        <Chips label="Value" options={Object.keys(GRAPHS) as Graph[]} value={graph} onChange={setGraph} top={0} bottom={8} />
      ) : null}
      {machines.map(({ machine: { fingerprint, name } }) => (
        <OptionRow
          key={fingerprint}
          title={name}
          value={clean(getReading(fingerprint)?.system ?? '')}
          chosen={fingerprint === machine.fingerprint}
          onPress={() => setChosen(fingerprint)}
        />
      ))}
      <View style={styles.action}>
        <Button label={setup.machine === null ? 'Add the widget' : 'Save'} onPress={save} />
      </View>
    </Frame>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  grow: { flexGrow: 1 },
  above: { flexGrow: 1, alignItems: 'center', justifyContent: 'center', padding: space.margin },
  sheet: { borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet },
  grip: { height: 24, paddingTop: 10, alignItems: 'center' },
  line: { width: 36, height: 4, borderRadius: 2 },
  head: { paddingTop: 4, paddingHorizontal: space.margin, paddingBottom: 12, gap: 2 },
  action: { paddingHorizontal: space.margin, paddingTop: 12, paddingBottom: 4 },
});
