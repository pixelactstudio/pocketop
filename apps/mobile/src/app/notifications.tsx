import { useIsFocused, useRouter } from 'expo-router';
import { useEffect, useRef, useState } from 'react';
import { FlatList, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { RANK } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { plural, since, span, when } from '@pocketop/client/format.ts';
import { capital, repeated, saidOf, thingKey, timesText } from '@pocketop/client/said.ts';

import { messagesUnseen } from '@/lib/messages';
import {
  bringBack,
  EMPTY_NOTIFICATIONS,
  idOf,
  ignore,
  ignoredNow,
  lists,
  matches,
  see,
  setInFront,
  type Filter,
  type Note,
} from '@/lib/notifications';
import { useLocked } from '@/locking';
import { useMachines } from '@/machines';
import { changeNotifications, getNotifications, useNotifications } from '@/notifications';
import { TopBar } from '@/ui/bars';
import { Chips, IconButton } from '@/ui/button';
import { NotificationRow, StateWord, Swipe } from '@/ui/notifications';
import { useNow } from '@/ui/now';
import { Page, useSay } from '@/ui/page';
import { ListRow, SectionTitle } from '@/ui/rows';
import { Sheet, SheetOverPage } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useActive } from '@/ui/use-back';
import phone from '../../modules/pocketop-phone';

const DAY = 86_400_000;
const FILTERS = { All: 'all', Critical: 'critical', Warning: 'warning', Ended: 'ended' } as const;
type Label = keyof typeof FILTERS;

export default function Notifications() {
  const router = useRouter();
  const state = useNotifications();
  const isSeen = [useIsFocused(), useActive(), !useLocked()].every(Boolean);
  /** What stood here when somebody could last see it. An alert can arrive while the app is away. */
  const seen = useRef(EMPTY_NOTIFICATIONS);
  useEffect(() => {
    if (isSeen) seen.current = state;
  }, [isSeen, state]);
  // What was new moves to Earlier when the page closes, and its messages go.
  useEffect(
    () => () => {
      changeNotifications((state) => see(state, seen.current));
      phone.keepMessages(messagesUnseen(getNotifications(), Date.now()));
    },
    [],
  );
  return (
    <Page
      scrolls={false}
      top={
        <TopBar
          title="Notifications"
          onBack={() => router.back()}
          actions={
            <IconButton
              icon="settings"
              label="Notification settings"
              onPress={() => router.push('/settings/notifications')}
            />
          }
        />
      }
    >
      <Notes />
    </Page>
  );
}

const said = ({ message }: Note) => saidOf(cleanText(message, 200));

type Item = { key: string } & ({ title: string } | { notes: [Note, ...Note[]] } | { ignored: number } | { foot: true });

function Notes() {
  const router = useRouter();
  const entries = useMachines();
  const state = useNotifications();
  const now = useNow();
  const say = useSay();
  const { bottom } = useSafeAreaInsets();
  const [filter, setFilter] = useState<Label>('All');
  const [chosen, setChosen] = useState<Note | null>(null);
  const [open, setOpen] = useState(false);

  const names = new Map(entries.map(({ machine }) => [machine.fingerprint, machine.name]));
  const many = entries.length > 10;
  const { fresh, earlier } = lists(state, now);
  const all = [...fresh, ...earlier];
  const wanted: Filter = many ? FILTERS[filter] : 'all';
  const group = (title: string, notes: Note[]): Item[] => {
    const shown = notes.filter((note) => matches(note, wanted));
    if (shown.length === 0) return [];
    const rows = repeated(shown, ({ machine }) => machine);
    return [{ key: title, title }, ...rows.map((notes) => ({ key: `${title} ${idOf(notes[0])} ${notes[0].since}`, notes }))];
  };
  const ignored = ignoredNow(state, now).length;
  const items: Item[] = [
    ...group('New', fresh),
    ...group('Earlier', earlier),
    ...(ignored > 0 ? [{ key: 'ignored', ignored }] : []),
    { key: 'foot', foot: true },
  ];

  const undo = (note: Note) => ({ label: 'Undo', onPress: () => changeNotifications((s) => bringBack(s, note)) });
  const ignoreIt = (note: Note, how: 'change' | 'day' | 'always') => {
    setOpen(false);
    changeNotifications((s) => ignore(s, note, how, Date.now()));
    say({ text: `${said(note).thing} is ignored`, action: undo(note) });
  };
  const keep = (note: Note) => {
    changeNotifications((s) => setInFront(s, note, true));
    say({
      text: `${said(note).thing} is kept in front`,
      action: { label: 'Undo', onPress: () => changeNotifications((s) => setInFront(s, note, false)) },
    });
  };

  const row = (notes: [Note, ...Note[]]) => {
    const firing = notes.filter(({ ended }) => ended === null);
    // Where one still fires, the row is about that one.
    const note = firing[0] ?? notes[0];
    const { rule, subject, since } = note;
    const { thing, what } = said(note);
    return (
      <Swipe onIgnore={() => ignoreIt(note, 'change')} onKeep={note.ended === null ? () => keep(note) : undefined}>
        <NotificationRow
          severity={firing.reduce((worst, { severity }) => (RANK[severity] > RANK[worst] ? severity : worst), note.severity)}
          ended={note.ended !== null}
          isNew={notes.some(({ seen }) => !seen)}
          title={thing}
          machine={names.get(note.machine) ?? ''}
          what={
            notes.length > 1
              ? timesText(note.message, notes.length)
              : note.ended === null
                ? what || capital(clean(rule))
                : `Ended after ${span(note.ended - since)}`
          }
          time={when(note.ended ?? since, now)}
          onPress={() =>
            router.push(
              notes.length > 1
                ? { pathname: '/machine/[id]/repeated', params: { id: note.machine, rule, subject: thingKey(note) } }
                : { pathname: '/machine/[id]/alert', params: { id: note.machine, rule, subject, since: String(since) } },
            )
          }
          onMore={() => {
            setChosen(note);
            setOpen(true);
          }}
        />
      </Swipe>
    );
  };

  // The sheet shows the note as it is now.
  const current = chosen && (state.notes.find((note) => idOf(note) === idOf(chosen) && note.since === chosen.since) ?? chosen);
  const name = current ? (names.get(current.machine) ?? '') : '';

  return (
    <>
      {many ? (
        <Chips
          label="Which alerts"
          options={Object.keys(FILTERS) as Label[]}
          counts={Object.fromEntries(
            Object.entries(FILTERS).map(([label, value]) => [label, all.filter((note) => matches(note, value)).length]),
          )}
          value={filter}
          onChange={setFilter}
          top={0}
          bottom={16}
        />
      ) : null}
      {fresh.length === 0 ? (
        <StateWord
          state="fine"
          word="Nothing new"
          second={
            all.some((note) => note.ended === null) ? undefined : `No rule fires on ${plural(entries.length, 'machine')}`
          }
        />
      ) : null}
      <Sheet style={styles.sheet}>
        <FlatList
          data={items}
          keyExtractor={(item) => item.key}
          contentContainerStyle={[styles.list, { paddingBottom: Math.max(space.groups * 3, bottom) }]}
          renderItem={({ item, index }) =>
            'title' in item ? (
              <View style={index > 0 && styles.group}>
                <SectionTitle title={item.title} />
              </View>
            ) : 'notes' in item ? (
              row(item.notes)
            ) : 'ignored' in item ? (
              <View style={styles.group}>
                <ListRow icon="muted" title="Ignored" value={String(item.ignored)} onPress={() => router.push('/ignored')} />
              </View>
            ) : (
              <Text kind="secondLine" color="textQuiet" style={styles.foot}>
                What has ended stays here for 7 days.
              </Text>
            )
          }
        />
      </Sheet>
      {current ? (
        <SheetOverPage
          visible={open}
          title={said(current).line}
          sub={[
            name,
            clean(current.rule),
            current.ended === null ? since(current.since, now) : `ended ${when(current.ended, now)}`,
          ].join(', ')}
          onClose={() => setOpen(false)}
        >
          {current.ended === null ? (
            <ListRow
              icon="keep"
              title="Keep in front"
              second={`In the row of ${name} on Machines`}
              toggle={{
                on: current.inFront,
                onChange: (on) => changeNotifications((s) => setInFront(s, current, on)),
              }}
            />
          ) : null}
          <SectionTitle title="Ignore" />
          {current.ended === null ? (
            <>
              <ListRow
                icon="untilChange"
                title="Until it changes"
                second="Comes back when it fires again"
                arrow={false}
                onPress={() => ignoreIt(current, 'change')}
              />
              <ListRow
                icon="snooze"
                title="For a day"
                second={`Until ${when(now + DAY, now)}`}
                arrow={false}
                onPress={() => ignoreIt(current, 'day')}
              />
            </>
          ) : null}
          <ListRow
            icon="muted"
            title="Always"
            second={`${said(current).thing}, on ${name}`}
            arrow={false}
            onPress={() => ignoreIt(current, 'always')}
          />
        </SheetOverPage>
      ) : null}
    </>
  );
}

const styles = StyleSheet.create({
  sheet: { flex: 1, paddingBottom: 0, overflow: 'hidden' },
  list: { paddingTop: 0 },
  group: { marginTop: space.groups },
  foot: { paddingHorizontal: space.margin, paddingTop: 8 },
});
