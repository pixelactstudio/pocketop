import Constants from 'expo-constants';
import { useRouter } from 'expo-router';
import { use, useEffect, useRef, useState, type ReactElement } from 'react';
import { Linking, Pressable, StyleSheet, View } from 'react-native';
import { ENERGY_STEP, kwhByPart, POWER, type Parts } from '@pocketop/client/energy.ts';
import { inSteps } from '@pocketop/client/fired.ts';
import { date, energy, midnight, money } from '@pocketop/client/format.ts';


import Devices from '@/app/settings/devices';
import LockSettings from '@/app/settings/lock';
import WhatIsNew from '@/app/settings/news';
import Notifications from '@/app/settings/notifications';
import Report from '@/app/settings/report';
import ShareMachines from '@/app/settings/share';
import Updates from '@/app/settings/update';
import Usage from '@/app/settings/usage';
import Widgets from '@/app/settings/widgets';
import { NEWS, timeOf } from '@/lib/news';
import { CURRENCIES, locksWhen, priceOf, tellsWhat, widgetsRead } from '@/lib/settings';
import { phoneSends } from '@/lib/telemetry';
import { getMachines, useMachines } from '@/machines';
import { changeSettings, useSettings } from '@/settings';
import { useConsent } from '@/telemetry';
import { Field, OptionRow } from '@/ui/alerts';
import { useBackground } from '@/ui/background';
import { TopBar } from '@/ui/bars';
import { Button, Chips } from '@/ui/button';
import { Choosing, useFirstChosen, useMarked } from '@/ui/choosing';
import { ListAndPage } from '@/ui/list-page';
import { useNow } from '@/ui/now';
import { Page } from '@/ui/page';
import { useBack } from '@/ui/use-back';
import { FactRow, ListRow, SectionTitle } from '@/ui/rows';
import { Sheet, SheetOverPage } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useNewer, useUpdateLine } from '@/update';
import phone from '../../../modules/pocketop-phone';

const REPOSITORY = 'https://github.com/pixelactstudio/pocketop';
const THEMES = { system: 'System', light: 'Light', dark: 'Dark' } as const;

/** This many taps on the version, each soon after the one before, open the engine room. */
const TAPS = 7;
const TAP_MS = 800;

type Open = 'theme' | 'scale' | 'price' | 'switched-on' | null;

/** The pages that a row of the settings opens. */
const PAGES: Record<string, () => ReactElement> = {
  notifications: Notifications,
  widgets: Widgets,
  share: ShareMachines,
  devices: Devices,
  lock: LockSettings,
  usage: Usage,
  update: Updates,
  news: WhatIsNew,
  report: Report,
};

export default function Settings() {
  return (
    <ListAndPage
      render={({ page }) => {
        const Shown = PAGES[page]!;
        return <Shown />;
      }}
    >
      <List />
    </ListAndPage>
  );
}

function List() {
  const router = useRouter();
  const choosing = use(Choosing);
  const marked = useMarked();
  useFirstChosen({ page: 'notifications', params: {} }, () => true);
  const is = (page: string) => marked((chosen) => chosen.page === page);
  const go = (page: string) => (choosing ? choosing.choose({ page, params: {} }) : router.push(`/settings/${page}`));
  const settings = useSettings();
  const { theme, scale, cost, every, updates } = settings;
  const { held, last } = useBackground();
  const consent = useConsent();
  const newer = useNewer();
  const update = useUpdateLine();
  const now = useNow();
  const hasMachines = useMachines().length > 0;
  const [open, setOpen] = useState<Open>(null);
  const [android, setAndroid] = useState(lookAtAndroid);
  useBack(() => setAndroid(lookAtAndroid()));
  const pricing = open === 'price' || open === 'switched-on';

  const taps = useRef({ count: 0, last: 0 });
  const tapped = () => {
    const now = Date.now();
    const { count, last } = taps.current;
    taps.current = { count: now - last < TAP_MS ? count + 1 : 1, last: now };
    if (taps.current.count < TAPS) return;
    taps.current.count = 0;
    phone.tick().catch(console.warn);
    router.push('/settings/engine');
  };

  const closePrice = () => {
    // Turned on by the switch: on again when a price is kept, otherwise off.
    if (open === 'switched-on' && cost.price !== null) changeSettings({ cost: { ...cost, on: true } });
    setOpen(null);
  };
  // All digits of a price with more than cents.
  const price =
    cost.price === null
      ? ''
      : /\.\d{3,}$/.test(String(cost.price))
        ? `${cost.price} ${cost.currency}`
        : money(cost.price, cost.currency);

  return (
    <Page top={<TopBar title="Settings" onBack={() => router.back()} />}>
      <Sheet>
        <View>
          <SectionTitle title="Tells you" />
          <ListRow
            icon="bell"
            title="Notifications"
            second={tellsWhat({ ...settings.tell, on: settings.tell.on && android.allowed })}
            selected={is('notifications')}
            onPress={() => go('notifications')}
          />
          <ListRow
            icon="widgets"
            title="Widgets"
            second={widgetsRead(every, held, last, now)}
            sign={held && every !== 0 ? 'warning' : undefined}
            selected={is('widgets')}
            onPress={() => go('widgets')}
          />
        </View>
        <View>
          <SectionTitle title="Shows" />
          <ListRow icon="theme" title="Theme" value={THEMES[theme]} onPress={() => setOpen('theme')} />
          <ListRow icon="heat" title="Temperatures in" value={`°${scale}`} onPress={() => setOpen('scale')} />
          <ListRow
            icon="cost"
            title="What electricity costs"
            second={cost.on ? `${price} for 1 kWh` : 'On the page Power'}
            toggle={{
              on: cost.on || open === 'switched-on',
              onChange: (on) => (on ? setOpen('switched-on') : changeSettings({ cost: { ...cost, on: false } })),
            }}
            onPress={() => setOpen('price')}
          />
          <ListRow
            icon="device"
            title="Keep the screen on"
            second="While you watch live values"
            toggle={{ on: settings.awake, onChange: (awake) => changeSettings({ awake }) }}
          />
        </View>
        <View>
          <SectionTitle title="Your devices" />
          {hasMachines ? (
            <>
              <ListRow
                icon="share"
                title="Show on another device"
                second="One link for your machines"
                selected={is('share')}
                onPress={() => go('share')}
              />
              <ListRow
                icon="laptop"
                title="Devices"
                second="What gets into your machines"
                selected={is('devices')}
                onPress={() => go('devices')}
              />
            </>
          ) : null}
          <ListRow
            icon="lock"
            title="Lock with fingerprint"
            second={locksWhen(settings, android.canLock)}
            selected={is('lock')}
            onPress={() => go('lock')}
          />
        </View>
        <View>
          <SectionTitle title="About Pocketop" />
          <Pressable onPress={tapped}>
            <FactRow name="Version" value={Constants.expoConfig?.version ?? '–'} />
          </Pressable>
          <FactRow
            name="Updates"
            value={update?.text ?? (newer ? `Version ${newer} is out` : updates ? 'Looks by itself' : 'Off')}
            selected={is('update')}
            onPress={() => go('update')}
          />
          <FactRow name="What is new" value={date(timeOf(NEWS[0]!.day))} selected={is('news')} onPress={() => go('news')} />
          <FactRow name="Usage data" value={phoneSends(consent)} selected={is('usage')} onPress={() => go('usage')} />
          <FactRow name="Report a problem" value="GitHub" selected={is('report')} onPress={() => go('report')} />
          <FactRow name="Source code" value="GitHub" onPress={() => Linking.openURL(REPOSITORY)} />
          <FactRow name="Licence" value="GPL-3.0" onPress={() => Linking.openURL(`${REPOSITORY}/blob/main/LICENSE`)} />
          <FactRow
            name="Logos and icons"
            value="Simple Icons, Lucide"
            onPress={() => Linking.openURL(`${REPOSITORY}/blob/main/packages/client/src/logos.ts`)}
          />
          <Text kind="secondLine" color="textQuiet" style={styles.note}>
            No account. This app connects to your machines directly, with no server in between.
          </Text>
        </View>
      </Sheet>
      <SheetOverPage visible={open === 'theme'} title="Theme" onClose={() => setOpen(null)}>
        {(Object.keys(THEMES) as (keyof typeof THEMES)[]).map((value) => (
          <OptionRow
            key={value}
            title={THEMES[value]}
            chosen={value === theme}
            onPress={() => {
              changeSettings({ theme: value });
              setOpen(null);
            }}
          />
        ))}
      </SheetOverPage>
      <SheetOverPage visible={open === 'scale'} title="Temperatures in" onClose={() => setOpen(null)}>
        {(['C', 'F'] as const).map((value) => (
          <OptionRow
            key={value}
            title={`°${value}`}
            chosen={value === scale}
            onPress={() => {
              changeSettings({ scale: value });
              setOpen(null);
            }}
          />
        ))}
      </SheetOverPage>
      <SheetOverPage visible={pricing} title="Price of one kWh" onClose={closePrice}>
        <Price onDone={() => setOpen(null)} />
      </SheetOverPage>
    </Page>
  );
}

/** What can change in the settings of Android while the app is open. */
const lookAtAndroid = () => ({ canLock: phone.canLock(), allowed: phone.messages().allowed });

function Price({ onDone }: { onDone: () => void }) {
  const { cost } = useSettings();
  const [text, setText] = useState(cost.price === null ? '' : String(cost.price));
  const [currency, setCurrency] = useState(cost.currency);
  const [wrong, setWrong] = useState(false);
  const today = useToday();
  const value = priceOf(text);

  const save = () => {
    if (value === null) return setWrong(true);
    changeSettings({ cost: { on: true, price: value, currency } });
    onDone();
  };

  return (
    <View>
      <Field
        label="Price"
        value={text}
        onChangeText={(next) => {
          setText(next);
          setWrong(false);
        }}
        inputMode="decimal"
        maxLength={12}
        autoFocus
        onSubmitEditing={save}
        wrong={wrong ? 'Write a price such as 0.30.' : undefined}
      />
      <Chips label="Currency" options={CURRENCIES} value={currency} onChange={setCurrency} top={4} bottom={4} />
      {today ? (
        <Text kind="secondLine" color="textQuiet" style={styles.note}>
          {`${today.parts} of ${today.machine} today: ${energy(today.kwh)}${value === null ? '' : `, ${money(value * today.kwh, currency)}`}. The bill is higher.`}
        </Text>
      ) : null}
      <View style={styles.save}>
        <Button label="Save" onPress={save} />
      </View>
    </View>
  );
}

/** What the first connected machine that measures has used today, as an example. */
function useToday() {
  const [today, setToday] = useState<{ machine: string; parts: string; kwh: number } | null>(null);
  useEffect(() => {
    let current = true;
    const look = async () => {
      for (const { machine, connection } of getMachines()) {
        if (connection.state.status !== 'online') continue;
        const now = Date.now();
        const range = { from: midnight(now), to: now };
        const series = await inSteps((query) => connection.history(query), POWER, range, ENERGY_STEP).catch(() => []);
        const found: Parts = kwhByPart(series, ENERGY_STEP, now);
        if (found.total === null) continue;
        const parts =
          found.processor === null ? 'Graphics card' : found.graphics === null ? 'Processor' : 'Processor and graphics card';
        if (current) setToday({ machine: machine.name, parts, kwh: found.total });
        return;
      }
    };
    look();
    return () => {
      current = false;
    };
  }, []);
  return today;
}

const styles = StyleSheet.create({
  note: { paddingHorizontal: space.margin, paddingTop: 8 },
  save: { paddingHorizontal: space.margin, paddingTop: 16 },
});
