// Pairing: scanning the code, pasting the link, or a link that another app has opened.
import { CameraView, useCameraPermissions } from 'expo-camera';
import { useIsFocused, useLocalSearchParams, useRouter } from 'expo-router';
import { useEffect, useEffectEvent, useRef, useState, type ReactNode } from 'react';
import { AppState, Linking, StyleSheet, ToastAndroid, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { parsePairingLinks, splitHost, type PairingLink } from '@pocketop/client/link.ts';
import { explain } from '@pocketop/client/reasons.ts';

import { copy } from '@/copy';
import { addAll, type Added } from '@/lib/sharing';
import { useLocked } from '@/locking';
import { add, paired } from '@/machines';
import { askWhenOpen } from '@/open';
import { getSettings } from '@/settings';
import { Field } from '@/ui/alerts';
import { TopBar } from '@/ui/bars';
import { Button } from '@/ui/button';
import { CodeBecomesGauge, Command, Viewfinder } from '@/ui/first-run';
import { Page, useSay } from '@/ui/page';
import { Panes, PaneWidth, useForm } from '@/ui/panes';
import { FactRow, SectionTitle } from '@/ui/rows';
import { MachineToAdd } from '@/ui/several';
import { Halves, Question, Sheet, SheetOverPage } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space, useTheme } from '@/ui/theme';
import phone from '../../modules/pocketop-phone';

import { Install } from './add';
import { MachineList } from './index';

/** How long the gauge waits for the first value of the new machine. */
const PATIENCE_MS = 10_000;
/** How long the results of several machines stay before the list comes. */
const LOOK_MS = 1500;

export default function Pair() {
  const { link, mode } = useLocalSearchParams<{ link?: string; mode?: string }>();
  // Another link can be opened while this screen is there.
  return <Steps key={link} opened={link ?? null} paste={mode === 'paste'} />;
}

type Attempt = { link: PairingLink; done: Promise<void> };

type Trouble =
  | { kind: 'no link'; text: string }
  | { kind: 'here'; link: PairingLink }
  | { kind: 'failed'; link: PairingLink; text: string };

function Steps({ opened, paste }: { opened: string | null; paste: boolean }) {
  const router = useRouter();
  const [first] = useState(() => (opened === null ? null : parsePairingLinks(opened)));
  const [pasting, setPasting] = useState(paste);
  /** A link from another app. It waits for an answer. */
  const [asked, setAsked] = useState(typeof first === 'object' && first?.length === 1 ? first[0]! : null);
  /** A link for several machines, from wherever. Nothing connects before the button is pressed. */
  const [several, setSeveral] = useState(typeof first === 'object' && first && first.length > 1 ? first : null);
  const [fromLink, setFromLink] = useState(opened !== null);
  const [trouble, setTrouble] = useState<Trouble | null>(
    typeof first === 'string' ? { kind: 'no link', text: first } : null,
  );
  const [attempt, setAttempt] = useState<Attempt | null>(null);
  const halves = useHalves();
  /** The code that was just looked at, so that closing its sheet does not scan it again. */
  const seen = useRef('');

  const leave = () => (router.canGoBack() ? router.back() : router.replace('/'));
  const pair = (link: PairingLink) => {
    setTrouble(null);
    setAsked(null);
    setAttempt({ link, done: add(link) });
  };
  const found = (links: PairingLink[]) => {
    if (links.length > 1) return setSeveral(links);
    const link = links[0]!;
    if (paired(link)) setTrouble({ kind: 'here', link });
    else pair(link);
  };
  const scanned = (text: string) => {
    if (trouble || several || text === seen.current) return;
    seen.current = text;
    const links = parsePairingLinks(text);
    if (typeof links === 'string') return setTrouble({ kind: 'no link', text: links });
    phone.tick().catch(console.warn);
    found(links);
  };
  const toPaste = (on: boolean) => {
    seen.current = '';
    setTrouble(null);
    setAsked(null);
    setFromLink(false);
    setPasting(on);
  };
  const again = () => {
    seen.current = '';
    setTrouble(null);
  };

  if (attempt) {
    return (
      <Arrive
        attempt={attempt}
        onFailed={(text) => {
          setTrouble({ kind: 'failed', link: attempt.link, text });
          setAttempt(null);
        }}
      />
    );
  }

  return (
    <View style={styles.fill}>
      {fromLink ? (
        <MachineList />
      ) : pasting ? (
        <Paste onPair={found} onScan={() => toPaste(false)} />
      ) : (
        <Scan onText={scanned} onPaste={() => toPaste(true)} />
      )}
      {asked ? <Ask link={asked} onPair={() => pair(asked)} onCancel={leave} /> : null}
      {several ? <Several links={several} fromApp={fromLink} onClose={fromLink ? leave : () => setSeveral(null)} /> : null}
      {trouble ? (
        // What the camera found is said over the camera, where the window has two halves.
        <Panes value={pasting || fromLink ? null : halves}>
          <TroubleSheet
            trouble={trouble}
            pasting={pasting || fromLink}
            onClose={fromLink ? leave : () => setTrouble(null)}
            onAgain={fromLink ? leave : again}
            onPair={pair}
            onPaste={() => toPaste(true)}
          />
        </Panes>
      ) : null}
    </View>
  );
}

function TroubleSheet({
  trouble,
  pasting,
  onClose,
  onAgain,
  onPair,
  onPaste,
}: {
  trouble: Trouble;
  /** Not in front of the camera. */
  pasting: boolean;
  onClose: () => void;
  onAgain: () => void;
  onPair: (link: PairingLink) => void;
  onPaste: () => void;
}) {
  const router = useRouter();
  const scanAgain = { label: pasting ? 'Close' : 'Scan again', kind: 'main' as const, onPress: onAgain };

  let title: string;
  let content;
  if (trouble.kind === 'no link') {
    title = 'The code does not work';
    content = <Question text={trouble.text} action={scanAgain} cancel="Paste the link" onCancel={onPaste} />;
  } else if (trouble.kind === 'here') {
    const known = paired(trouble.link);
    const name = known?.machine.name ?? trouble.link.name;
    title = `${name} is here already`;
    const open = () => {
      router.dismissTo('/');
      router.push({ pathname: '/machine/[id]', params: { id: trouble.link.fingerprint } });
    };
    const again = () => onPair(trouble.link);
    // A machine that refused this phone has nothing to open: pairing is what was meant.
    const refused = known?.connection.state.status === 'refused';
    content = (
      <Question
        text="Pairing again replaces the old pairing and keeps its name and tags."
        action={{ label: refused ? 'Pair again' : `Open ${name}`, kind: 'main', onPress: refused ? again : open }}
        cancel={refused ? `Open ${name}` : 'Pair again'}
        onCancel={refused ? open : again}
      />
    );
  } else if (trouble.text === explain('code')) {
    title = 'The code does not work';
    content = (
      <Question
        text="It was already used or is older than five minutes. Make a new one where this one came from, and scan that."
        action={scanAgain}
        cancel="Paste the link"
        onCancel={onPaste}
      />
    );
  } else {
    const silent = trouble.text === explain('network');
    title = silent ? `${trouble.link.name} does not answer` : 'Pairing did not work';
    content = (
      <Question
        text={
          silent
            ? 'Check that it is on, that Pocketop runs on it, and that this phone is in the same network or Tailscale.'
            : trouble.text
        }
        action={{ label: 'Try again', kind: 'main', onPress: () => onPair(trouble.link) }}
        onCancel={onClose}
      />
    );
  }

  return (
    <SheetOverPage visible first title={title} onClose={onClose}>
      {content}
    </SheetOverPage>
  );
}

/** A link can come from anywhere, so nothing connects before the user has agreed. */
function Ask({ link, onPair, onCancel }: { link: PairingLink; onPair: () => void; onCancel: () => void }) {
  const known = paired(link);
  const addresses = link.hosts.map((host) => splitHost(host)?.host ?? host);
  return (
    <SheetOverPage visible title={`Pair with ${link.name}?`} onClose={onCancel}>
      <Text kind="paragraph" color="textQuiet" style={styles.text}>
        A link from another app asks for this. Go on only if you just made it yourself, with “pocketop pair” or on another
        device of yours.
      </Text>
      <FactRow name="Name" value={link.name} />
      <FactRow name={addresses.length > 1 ? 'Addresses' : 'Address'} value={addresses.join(', ')} />
      {known ? (
        <Text kind="paragraph" color="textQuiet" style={styles.text}>
          {`This machine is already here as ${known.machine.name}. Pairing again replaces the old pairing and keeps its name and tags.`}
        </Text>
      ) : null}
      <View style={styles.buttons}>
        <Button label="Pair" onPress={onPair} />
        <Button kind="quiet" label="Cancel" onPress={onCancel} />
      </View>
    </SheetOverPage>
  );
}

/** Android asks once, and now there is something to tell. */
const askToTell = () => {
  if (getSettings().tell.on) askWhenOpen(() => phone.askForMessages().catch(console.warn));
};

/** Says how many machines a link has and which, adds them all, and what came of each. */
function Several({ links, fromApp, onClose }: { links: PairingLink[]; fromApp: boolean; onClose: () => void }) {
  const router = useRouter();
  const [results, setResults] = useState(() => new Map<string, Added>());
  const [adding, setAdding] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  // Closing ends it after the machine that is on.
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);
  const goOn = useEffectEvent(() => {
    ToastAndroid.show(`Paired ${links.length} machines`, ToastAndroid.LONG);
    router.dismissTo('/');
    askToTell();
  });
  useEffect(() => {
    if (!done) return;
    const timer = setTimeout(goOn, LOOK_MS);
    return () => clearTimeout(timer);
  }, [done]);

  const addThem = async () => {
    const all = await addAll(links, results, (link) => paired(link) !== undefined, add, (next, now) => {
      setResults(next);
      setAdding(now);
      return open.current;
    });
    setDone(all);
  };
  const failed = links.some(({ fingerprint }) => typeof results.get(fingerprint) === 'object');

  return (
    <SheetOverPage visible title={`Add ${links.length} machines?`} onClose={onClose}>
      {fromApp ? (
        <Text kind="paragraph" color="textQuiet" style={styles.text}>
          A link from another app asks for this. Go on only if you just made it yourself.
        </Text>
      ) : null}
      {links.map((link) => {
        const known = paired(link);
        const host = link.hosts[0]!;
        return (
          <MachineToAdd
            key={link.fingerprint}
            name={known?.machine.name ?? link.name}
            second={known ? 'Here already, will be paired again' : (splitHost(host)?.host ?? host)}
            adding={adding === link.fingerprint}
            added={results.get(link.fingerprint)}
          />
        );
      })}
      <View style={styles.buttons}>
        {done ? null : (
          <Button
            label={adding !== null ? 'Adding' : failed ? 'Try again' : `Add all ${links.length}`}
            working={adding !== null}
            onPress={addThem}
          />
        )}
        <Button kind="quiet" label={adding !== null || failed || done ? 'Close' : 'Cancel'} onPress={onClose} />
      </View>
    </SheetOverPage>
  );
}

const nothing = () => () => {};

/** The camera and the steps as two halves of a window that has two, for the sheets over them. */
function useHalves() {
  const { form, from, to, width } = useForm();
  if (form === 'phone') return null;
  const split =
    form === 'table'
      ? { table: true as const, upper: from, hinge: to - from, width }
      : { table: false as const, left: from, at: to, right: width - to };
  return { scrolls: false, split, addStage: nothing };
}

function Scan({ onText, onPaste }: { onText: (text: string) => void; onPaste: () => void }) {
  const router = useRouter();
  const theme = useTheme();
  const focused = useIsFocused();
  // Below the lock, the camera must not find a code.
  const locked = useLocked();
  const { top, bottom } = useSafeAreaInsets();
  const [permission, request, look] = useCameraPermissions();
  const allowed = permission?.granted === true;
  const live = allowed && focused && !locked;

  const ask = useEffectEvent(request);
  useEffect(() => {
    if (permission?.status === 'undetermined') askWhenOpen(() => ask());
  }, [permission?.status]);
  // Back from the settings of Android.
  const reload = useEffectEvent(look);
  useEffect(() => {
    const subscription = AppState.addEventListener('change', (state) => {
      if (state === 'active') reload();
    });
    return () => subscription.remove();
  }, []);

  // Once it was refused, or while it is asked for.
  const refused = permission !== null && !allowed && permission.status !== 'undetermined';
  const { form, from, to, width } = useForm();
  const table = form === 'table';
  const two = form !== 'phone';
  const why = (
    <Question
      text="Scanning needs the camera. You can also paste the link."
      action={{
        label: permission?.canAskAgain ? 'Allow the camera' : 'Allow the camera in the settings',
        kind: 'main',
        onPress: () => (permission?.canAskAgain ? request() : Linking.openSettings()),
      }}
      cancel="Paste the link"
      onCancel={onPaste}
    />
  );
  const hint = (
    <Text kind="paragraph" style={styles.center}>
      Point the camera at the QR code in the terminal, or on your other device.
    </Text>
  );

  return (
    <View style={[styles.fill, two && !table && styles.row, { backgroundColor: theme.stage }]}>
      {/* In the same place in every form, so that the camera runs on while the phone is unfolded. */}
      <View style={!two ? styles.fill : table ? { height: from } : { width: from }}>
        <TopBar title="Scan the code" onBack={() => router.back()} />
        <View style={styles.camera}>
          {live ? (
            <CameraView
              accessibilityLabel="Camera. Point it at the QR code."
              barcodeScannerSettings={{ barcodeTypes: ['qr'] }}
              onBarcodeScanned={({ data }) => onText(data)}
              style={StyleSheet.absoluteFill}
            />
          ) : null}
          {/* Beside the steps it stands in place of the picture: a tap on them must not close the page. */}
          {two && refused ? (
            <View style={styles.why}>
              <SectionTitle title="No camera" />
              {why}
            </View>
          ) : (
            <View pointerEvents="none">
              <Viewfinder onCamera={live} />
            </View>
          )}
        </View>
        {table ? null : (
          <View style={[styles.below, { paddingBottom: bottom + 12 }]}>
            {two && refused ? null : hint}
            {two ? null : <Button kind="quiet" label="Paste the link instead" onPress={onPaste} />}
          </View>
        )}
      </View>
      {two ? (
        <View style={[styles.fill, table ? { marginTop: to - from } : { marginLeft: to - from, paddingTop: top }]}>
          <PaneWidth value={table ? width : width - to}>
            <ByHand hint={table ? hint : null} onPaste={onPaste} />
          </PaneWidth>
        </View>
      ) : null}
      <SheetOverPage visible={focused && !two && refused} title="No camera" onClose={() => router.back()}>
        {why}
      </SheetOverPage>
    </View>
  );
}

/** What to type on the machine, beside the camera or below it: in two columns with `hint` on top. */
function ByHand(props: { hint: ReactNode; onPaste: () => void }) {
  // A page of its own, for its scrolling and for the word that something was copied.
  return (
    <Page top={null}>
      <HowTo {...props} />
    </Page>
  );
}

function HowTo({ hint, onPaste }: { hint: ReactNode; onPaste: () => void }) {
  const say = useSay();
  const paste = <Button kind="quiet" label="Paste the link instead" onPress={onPaste} />;
  const run = (
    <View>
      <SectionTitle title="On the machine, run" />
      <View style={styles.inset}>
        <Command command="pocketop pair" onCopy={() => copy('pocketop pair').then(() => say({ text: 'Copied' }))} />
        <Text kind="paragraph" color="textQuiet">
          It shows a QR code and a link. Both work once, for five minutes.
        </Text>
        {hint ? paste : null}
      </View>
    </View>
  );
  return (
    <Sheet>
      {hint ? (
        <>
          {hint}
          <Halves left={run} right={<Install />} />
        </>
      ) : (
        <>
          {run}
          <Install />
          <View style={[styles.inset, styles.foot]}>{paste}</View>
        </>
      )}
    </Sheet>
  );
}

function Paste({ onPair, onScan }: { onPair: (links: PairingLink[]) => void; onScan: () => void }) {
  const router = useRouter();
  const [text, setText] = useState('');
  const links = text.trim() ? parsePairingLinks(text) : null;
  const usable = typeof links === 'object' ? links : null;
  return (
    <Page top={<TopBar title="Paste the link" onBack={() => router.back()} />}>
      <Sheet style={styles.paste}>
        <Field
          label="Link"
          value={text}
          onChangeText={setText}
          code
          multiline
          autoFocus
          autoComplete="off"
          importantForAutofill="no"
          inputMode="url"
          // Room for a link to many machines.
          maxLength={20_000}
          wrong={typeof links === 'string' ? links : undefined}
        />
        {typeof links === 'string' ? null : (
          <Text kind="secondLine" color="textQuiet" style={styles.text}>
            It stands below the QR code in the terminal, or comes from another device of yours.
          </Text>
        )}
        <View style={styles.buttons}>
          <Button label="Pair" off={!usable} onPress={() => usable && onPair(usable)} />
          <Button kind="quiet" icon="scan" label="Scan the QR code instead" onPress={onScan} />
        </View>
      </Sheet>
    </Page>
  );
}

/** The code turns into the gauge of the machine while the phone pairs. */
function Arrive({ attempt, onFailed }: { attempt: Attempt; onFailed: (text: string) => void }) {
  const router = useRouter();
  const theme = useTheme();
  const { link, done } = attempt;
  const [cpu, setCpu] = useState<number | null>(null);
  const [isPaired, setPaired] = useState(false);

  const goOn = () => {
    const { state } = paired(link)!.connection;
    const only = state.hostName && !Object.values(state.permissions).some(Boolean);
    // It stays while the page of the machine comes in.
    ToastAndroid.show(only ? 'Paired. This phone may only look.' : 'Paired', ToastAndroid.LONG);
    router.dismissTo('/');
    router.push({ pathname: '/machine/[id]', params: { id: link.fingerprint } });
    askToTell();
  };
  const late = useEffectEvent(goOn);
  const failed = useEffectEvent(onFailed);

  useEffect(() => {
    let current = true;
    let stop = () => {};
    done.then(
      () => {
        const connection = paired(link)?.connection;
        if (!current || !connection) return;
        setPaired(true);
        const unwatch = connection.watch({ cpu: true });
        const unsubscribe = connection.subscribe(() => {
          const usage = connection.state.live.cpu?.usage;
          if (usage !== undefined) setCpu((known) => known ?? usage);
        });
        const timer = setTimeout(late, PATIENCE_MS);
        stop = () => {
          clearTimeout(timer);
          unsubscribe();
          unwatch();
        };
      },
      (error: unknown) => {
        if (current) failed(error instanceof Error ? error.message : String(error));
      },
    );
    return () => {
      current = false;
      stop();
    };
  }, [done, link]);

  return (
    <View style={[styles.arrive, { backgroundColor: theme.stage }]}>
      <CodeBecomesGauge cpu={cpu} onDone={goOn} />
      <Text kind="section">{link.name}</Text>
      <Text color="textQuiet" accessibilityLiveRegion="polite">
        {isPaired ? 'Paired' : 'Pairing'}
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  camera: { flex: 1, overflow: 'hidden', alignItems: 'center', justifyContent: 'center' },
  below: { paddingHorizontal: space.margin, paddingTop: 16, gap: 16 },
  center: { textAlign: 'center' },
  row: { flexDirection: 'row' },
  why: { alignSelf: 'stretch' },
  inset: { paddingHorizontal: space.margin, gap: 8 },
  foot: { marginTop: 'auto' },
  paste: { gap: 0 },
  text: { paddingHorizontal: space.margin, paddingVertical: 4 },
  buttons: { paddingHorizontal: space.margin, paddingTop: 16, gap: 8 },
  arrive: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: 4 },
});
