// Sets up a widget: which machine, and which of its values or services. Android opens it when the
// person adds the widget or changes it.
import { useLocalSearchParams, useRouter } from 'expo-router';
import { useEffect, useState, type PropsWithChildren, type ReactNode } from 'react';
import { BackHandler, ScrollView, StyleSheet, useWindowDimensions, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { clean } from '@pocketop/client/check.ts';

import { useMachines } from '@/machines';
import { getNotifications } from '@/notifications';
import type { Picked } from '@/lib/reading';
import { everyTitle } from '@/lib/settings';
import { readForWidgets } from '@/phone';
import { useSettings } from '@/settings';
import { getReading, useReading } from '@/reading';
import { offered, SHOWS_TITLES, wantsToChoose, type Pickable, type WidgetKind } from '@/lib/widget-setup';
import { serviceOf, widgetData, type Shows } from '@/lib/widgets';
import { OptionRow } from '@/ui/alerts';
import { EveryChoices } from '@/ui/background';
import { Button, Chips } from '@/ui/button';
import { ChooseServices } from '@/ui/choose-services';
import { useNow } from '@/ui/now';
import { FactRow } from '@/ui/rows';
import { SheetOverPage } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { radius, space, useTheme } from '@/ui/theme';
import { Says } from '@/ui/waiting';
import { WidgetPreview } from '@/ui/widget-preview';
import phone, { type WidgetSetup } from '../../modules/pocketop-phone';

/** Below the title of the sheet. */
const ABOUT: Partial<Record<WidgetKind, string>> = {
  programs: 'The busiest programs of one machine',
  services: 'Up to six services and containers of one machine',
  space: 'How full the disks of one machine are',
  number: 'One value of one machine',
};

export default function Widget() {
  const router = useRouter();
  const { id = '', choose } = useLocalSearchParams<{ id?: string; choose?: string }>();
  const [setup] = useState(() => (/^\d{1,9}$/.test(id) ? phone.widget(Number(id)) : null));
  const machines = useMachines();
  const needsMachine = setup !== null && setup.kind !== 'all' && setup.kind !== 'alerts';
  // The widget that says "Choose services" opens the list of them at once.
  const [choosing, setChoosing] = useState(choose === 'services');
  const picking = choosing && setup?.kind === 'services' && machines.length > 0;

  // The design has no bar on top, so Back is the way out. From the list of services it goes back here.
  useEffect(() => {
    const subscription = BackHandler.addEventListener('hardwareBackPress', () => {
      if (picking) setChoosing(false);
      else leave(router);
      return true;
    });
    return () => subscription.remove();
  }, [router, picking]);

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
  return <Choose id={Number(id)} setup={setup} picking={picking} onPicking={setChoosing} />;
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

function Choose({
  id,
  setup,
  picking,
  onPicking,
}: {
  id: number;
  setup: WidgetSetup;
  /** The list of services is open. */
  picking: boolean;
  onPicking: (picking: boolean) => void;
}) {
  const router = useRouter();
  const machines = useMachines();
  const now = useNow();
  const settings = useSettings();
  const { width } = useWindowDimensions();
  const [wanted, setWanted] = useState(setup.shows);
  const [chosen, setChosen] = useState(setup.machine);
  const [choosing, setChoosing] = useState(false);
  // By machine, so that another one can be looked at without losing them.
  const [picks, setPicks] = useState<Record<string, string[]>>(() =>
    setup.machine === null ? {} : { [setup.machine]: setup.picked },
  );
  const [listed, setListed] = useState<Pickable[]>([]);
  // The one from before can be removed.
  const machine = (machines.find((entry) => entry.machine.fingerprint === chosen) ?? machines[0]!).machine;
  const reading = useReading(machine.fingerprint);
  const options = offered(setup.kind, reading, setup.shows);
  const shows: Shows = setup.kind === 'battery' ? 'battery' : (options.find((one) => one === wanted) ?? 'cpu');
  const picked = picks[machine.fingerprint] ?? [];

  // Without a widget, no values were read in the background so far.
  useEffect(() => {
    const about = { networks: '', asked: true, values: true, more: wantsToChoose(setup.kind) };
    readForWidgets(about).catch(console.warn);
  }, [setup.kind]);

  const save = async () => {
    await phone.saveWidget(id, machine.fingerprint, shows, setup.kind === 'services' ? picked : setup.picked);
    leave(router);
  };

  if (picking) {
    return (
      <ChooseServices
        id={machine.fingerprint}
        name={clean(machine.name)}
        picked={picked}
        onChange={(next, all) => {
          setPicks({ ...picks, [machine.fingerprint]: next });
          setListed(all);
        }}
        onClose={() => onPicking(false)}
      />
    );
  }

  const source = { id: machine.fingerprint, name: machine.name, lastSeen: null, reading, away: false };
  const data = widgetData(settings, [source], getNotifications(), now).machines[0]!;
  // One that was picked just now is not in the last reading: then the list of the machine says it.
  const services = picked.flatMap((pick) => {
    const found = listed.find((one) => one.pick === pick);
    const state = found ? (found.state === 'failed' || found.state === 'stopped' ? found.state : 'running') : 'unknown';
    const fresh: Picked = { pick, state, since: null, image: found?.image };
    return serviceOf(machine.fingerprint, reading?.picked?.find((one) => one.pick === pick) ?? fresh);
  });
  const first = services[0]?.name;
  const chosenServices =
    first === undefined ? 'Choose' : services.length === 1 ? first : `${first} and ${services.length - 1} more`;
  const { every } = settings;

  return (
    <Frame
      above={
        <WidgetPreview
          // The page is only for widgets with a machine.
          kind={setup.kind as Exclude<WidgetKind, 'all' | 'alerts'>}
          shows={shows}
          machine={{ ...data, services }}
          now={now}
          width={width - 2 * space.margin}
        />
      }
    >
      <View style={styles.head}>
        <Text kind="bar" accessibilityRole="header">
          What the widget shows
        </Text>
        <Text color="textQuiet">{ABOUT[setup.kind] ?? 'The last 24 hours'}</Text>
      </View>
      {options.length > 0 ? (
        <Chips
          label="Value"
          options={options.map((one) => SHOWS_TITLES[one])}
          value={SHOWS_TITLES[shows]}
          onChange={(title) => setWanted(options.find((one) => SHOWS_TITLES[one] === title)!)}
          top={0}
          bottom={8}
        />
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
      <View style={styles.all}>
        {setup.kind === 'services' ? (
          <FactRow name="Services" value={chosenServices} onPress={() => onPicking(true)} />
        ) : null}
        <FactRow
          name="All widgets are read"
          value={every === 0 ? 'Only in the app' : everyTitle(every)}
          onPress={() => setChoosing(true)}
        />
      </View>
      <View style={styles.action}>
        <Button label={setup.machine === null ? 'Add the widget' : 'Save'} onPress={save} />
      </View>
      <SheetOverPage
        visible={choosing}
        title="How often widgets are read"
        sub="For all widgets"
        onClose={() => setChoosing(false)}
      >
        <EveryChoices onChosen={() => setChoosing(false)} />
        <Text kind="secondLine" color="textQuiet" style={styles.note}>
          15 minutes is the shortest time that Android allows. It can take longer to save battery.
        </Text>
      </SheetOverPage>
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
  all: { paddingTop: 8 },
  action: { paddingHorizontal: space.margin, paddingTop: 12, paddingBottom: 4 },
  note: { paddingHorizontal: space.margin, paddingTop: 8 },
});
