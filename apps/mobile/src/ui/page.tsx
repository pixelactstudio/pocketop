// The frame of every page: its bar, what scrolls, and what stands there instead when the machine is
// too old for it or this phone may not see it.
import { useRouter } from 'expo-router';
import { createContext, use, useEffect, useState, type PropsWithChildren, type ReactElement, type ReactNode } from 'react';
import { KeyboardAvoidingView, Platform, StyleSheet, View, type RefreshControlProps } from 'react-native';
import type { Permissions } from '@pocketop/protocol';
import { allowCommand, asAdministrator, NEEDED, UPDATE } from '@pocketop/client/admin.ts';
import type { State } from '@pocketop/client/connection.ts';
import { clockExactly } from '@pocketop/client/format.ts';

import { copy } from '../copy.ts';
import { AlertLine } from './alerts.tsx';
import { TopBar, type Live } from './bars.tsx';
import { Button } from './button.tsx';
import { Beside, useGoBack } from './choosing.ts';
import { FoldingScroll } from './fold.tsx';
import { useAnswer, useEntry, useNightWatch } from './machine.tsx';
import { NotAllowed, Toast, TooOld } from './notes.tsx';
import { Covered, Panes, PaneWidth, Rail, useForm, usePanes } from './panes.ts';
import { Pull, usePull } from './pull.tsx';
import { Sheet } from './sheet.tsx';
import { Text } from './text.tsx';
import { space, useTheme } from './theme.ts';

type Said = { text: string; action?: { label: string; onPress: () => void } };

const Say = createContext<(said: Said) => void>(() => {});

// From Android 13 the system says itself that something was copied: ours would stand there twice.
const systemSays = ({ text }: Said) => text === 'Copied' && Number(Platform.Version) >= 33;

/** Says for a moment that something worked, on the page around it. */
export const useSay = () => use(Say);

/**
 * The ground of a page. `top` stays, the rest scrolls, `over` lies above it, such as the tabs. On two
 * pages, a stage and a sheet stand beside each other or above and below the fold.
 */
export function Page({
  top,
  over,
  toastBottom,
  scrolls = true,
  whole = false,
  pull,
  children,
}: PropsWithChildren<{
  top: ReactNode;
  over?: ReactNode;
  toastBottom?: number;
  /** False for a page with a list of its own. */
  scrolls?: boolean;
  /** It uses all of the window, also where it has no stage. */
  whole?: boolean;
  /** From `usePull`. */
  pull?: ReactElement<RefreshControlProps>;
}>) {
  const theme = useTheme();
  const [said, setSaid] = useState<Said | null>(null);
  const { panes, onTop } = usePanes(scrolls);
  const { split } = panes;
  const inPane = use(PaneWidth) !== null;
  const { form, from, to } = useForm();
  // Without a stage a page is one column that stays readable. A hinge that hides something is not crossed.
  const column = whole || split || inPane || form === 'phone' ? null : to - from >= 2 && form !== 'table' ? { width: from } : styles.column;
  const rail = use(Rail);
  const covered = use(Covered);
  // A page beside the list of a tab lies under the tabs, and does not say so itself.
  const clear = toastBottom ?? (use(Beside) && covered ? covered + space.inner : undefined);
  return (
    <Say value={(next) => (systemSays(next) ? undefined : setSaid(next))}>
      {/* Around the bar too: a sheet that opens from it goes over one of the two pages. */}
      <Panes value={panes}>
        <View style={[styles.fill, { backgroundColor: theme.stage }]}>
          <View style={[styles.fill, column]}>
            <View onLayout={onTop}>{top}</View>
            <Pull value={pull}>
              {scrolls ? (
                // The window does not shrink for the keyboard, so the page must.
                <KeyboardAvoidingView behavior="padding" style={styles.fill}>
                  <FoldingScroll
                    keyboardShouldPersistTaps="handled"
                    // So that a pull in a pane only refreshes once that pane is at its top.
                    nestedScrollEnabled={split !== null}
                    // Two panes are exactly as high as the page, so that each scrolls by itself and not the whole.
                    // The first one ends before the fold, and the sheet lies beyond it.
                    contentContainerStyle={split ? [styles.whole, !split.table && { paddingRight: split.right + split.at - split.left }] : styles.grow}
                  >
                    {children}
                  </FoldingScroll>
                </KeyboardAvoidingView>
              ) : (
                children
              )}
            </Pull>
          </View>
          {over}
          {said ? (
            <Toast {...said} bottom={rail ? undefined : clear} left={split && !split.table ? split.at : 0} onDone={() => setSaid(null)} />
          ) : null}
        </View>
      </Panes>
    </Say>
  );
}

/** What the mark in the bar says about the values of a page that shows the present. */
export const liveOf = ({ status }: State): Live =>
  status === 'online' ? 'live' : status === 'offline' || status === 'refused' ? status : 'connecting';

/** Why the values of a page are old, in the line that says so. */
export const lostText = ({ status }: State): string =>
  status === 'refused' ? 'It refused this phone' : 'Connection lost';

/** The line that says that the values are old. A tap opens what was tried and what to check. */
function LostAlert({ state, since }: { state: State; since?: string }) {
  const router = useRouter();
  const { machine } = useEntry();
  const help = () => router.push({ pathname: '/machine/[id]/offline', params: { id: machine.fingerprint } });
  return <AlertLine severity="connection" text={lostText(state)} since={since} onPress={help} />;
}

/** The connection ends whenever the app leaves the screen, and is there again in less than this. */
const COMES_BACK_MS = 2000;

/** Below the bar while the values are old. Nothing on a page that has none yet. */
export function LostLine({ state, live = true }: { state: State; /** Whether the page shows the values of now. */ live?: boolean }) {
  const { status } = state;
  if (status === 'online' || status === 'off' || state.live.time === 0) return null;
  if (status === 'refused') return <Refused state={state} live={live} />;
  return <Lost state={state} live={live} />;
}

/** It does not come back by itself, so this says why and what to do. */
function Refused({ state, live }: { state: State; live: boolean }) {
  const router = useRouter();
  return (
    <View>
      <AlertLine severity="connection" text={lostText(state)} since={live ? `Values from ${clockExactly(state.live.time)}` : undefined} />
      <View style={styles.why}>
        <Text kind="paragraph" color="textQuiet">
          {state.problem}
        </Text>
        <Button label="Pair again" kind="quiet" onPress={() => router.push('/add')} />
      </View>
    </View>
  );
}

function Lost({ state, live }: { state: State; live: boolean }) {
  const [late, setLate] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setLate(true), COMES_BACK_MS);
    return () => clearTimeout(timer);
  }, []);
  if (state.status === 'connecting' && !late) return null;
  return <LostAlert state={state} since={live ? `Values from ${clockExactly(state.live.time)}` : undefined} />;
}

/** A page of a machine that a row or a graph opened: back, its title, and the name of the machine. */
export function MachinePage({
  title,
  state,
  live = false,
  form = false,
  actions,
  scrolls,
  says = true,
  children,
}: PropsWithChildren<{
  title: string;
  state: State;
  /** Whether it shows the present. */
  live?: boolean;
  /** Something is typed there, which a pull has nothing to do with. */
  form?: boolean;
  actions?: ReactNode;
  scrolls?: boolean;
  /** False where the page itself is about the lost connection. */
  says?: boolean;
}>) {
  const back = useGoBack();
  const beside = use(Beside) !== null;
  const { machine, connection } = useEntry();
  const pull = usePull(connection, state, !live && !form);
  const night = useNightWatch();
  return (
    <Page
      pull={pull}
      scrolls={scrolls}
      top={
        <>
          <TopBar
            title={title}
            // Beside its list the machine is named there.
            sub={beside ? undefined : machine.name}
            onBack={back}
            live={live ? liveOf(state) : undefined}
            onHoldLive={night}
            actions={actions}
          />
          {says ? <LostLine state={state} live={live} /> : null}
        </>
      }
    >
      {children}
    </Page>
  );
}

const MAY_NOT: Record<keyof Permissions, string> = {
  kill: 'This phone may not end processes',
  services: 'This phone may not restart services',
  alerts: 'This phone may not change alerts',
  logs: 'This phone may not read logs',
  settings: 'This phone may not change what is recorded',
  invite: 'This phone may not let other devices in',
};

/** In place of a button or a page: the command that permits it. */
export function MayNot({
  missing,
  state,
  title,
}: {
  missing: keyof Permissions;
  state: State;
  /** When the page is about a part of what the right covers, such as the quiet hours. */
  title?: string;
}) {
  const { machine, connection } = useEntry();
  const say = useSay();
  const { data: status } = useAnswer('status', state.status === 'online', () => connection.status());
  const { where, command } = asAdministrator(
    allowCommand(machine.device, state.permissions, missing),
    status?.system ?? '',
  );
  return (
    <NotAllowed
      title={title ?? MAY_NOT[missing]}
      text={`Only an administrator can permit it. ${where}`}
      command={command}
      onCopy={() => copy(command).then(() => say({ text: 'Copied' }))}
    />
  );
}

/** Of an agent from before rules and receivers could be shown here. */
export const OLD_RULES =
  'The version there is too old to show or change alert rules and receivers in this app. Everything else works as before.';

/** In place of a page. `says` is what the version there cannot do. */
export function OldMachine({ says, state }: { says: string; state: State }) {
  const { machine, connection } = useEntry();
  const say = useSay();
  const { data: status } = useAnswer('status', state.status === 'online', () => connection.status());
  const command = status?.system.startsWith('Windows') ? UPDATE.windows : UPDATE.unix;
  return (
    <Sheet style={styles.sheet}>
      <TooOld
        machine={machine.name}
        says={says}
        needs={NEEDED}
        has={status?.version ?? '–'}
        command={command}
        onCopy={() => copy(command).then(() => say({ text: 'Copied' }))}
      />
    </Sheet>
  );
}

const styles = StyleSheet.create({
  column: { width: '100%', maxWidth: 640, alignSelf: 'center' },
  fill: { flex: 1 },
  grow: { flexGrow: 1 },
  // Not `flex: 1`: in a scroll view that is the height of what is in it.
  whole: { height: '100%' },
  sheet: { flexGrow: 1, marginTop: space.inner },
  why: { paddingHorizontal: space.margin, paddingVertical: space.mark, gap: space.mark },
});
