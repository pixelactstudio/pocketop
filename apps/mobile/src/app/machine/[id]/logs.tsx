// Logs: what the machine writes, following live, with a map of lines a minute, a choice by severity
// and service, and a search.
import { useIsFocused, useLocalSearchParams, useRouter } from 'expo-router';
import { useEffect, useRef, useState } from 'react';
import {
  BackHandler,
  FlatList,
  KeyboardAvoidingView,
  StyleSheet,
  useWindowDimensions,
  View,
  type ListViewToken,
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import type { LogLine as Line } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import type { State } from '@pocketop/client/connection.ts';
import { clock, clockExactly, count, day } from '@pocketop/client/format.ts';
import { shortService } from '@pocketop/client/running.ts';

import { copy } from '@/copy';
import { numberOf } from '@/lib/links';
import { bySource, minutesOf, type Numbered } from '@pocketop/client/log.ts';
import { TopBar } from '@/ui/bars';
import { Button, Chip, Chips, IconButton } from '@/ui/button';
import { LogLine, LogMap, LogText, NewLines } from '@/ui/logs';
import { useAnswer, useEntry, useNightWatch } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { LostLine, MachinePage, MayNot, OldMachine, Page, useSay } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { ListRow, WaitingRow } from '@/ui/rows';
import { Sheet, SheetOverPage } from '@/ui/sheet';
import { Text } from '@/ui/text';
import { space } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';
import { useLog } from '@/ui/use-log';
import { ShareRow } from '@/ui/values';
import { Says, Waiting } from '@/ui/waiting';

const LEVELS = ['All', 'Warnings', 'Errors'] as const;
const SEVERITY = { All: null, Warnings: 'warning', Errors: 'critical' } as const;
const WORD = { info: 'Info', warning: 'Warning', critical: 'Error' } as const;
/** Room of one minute in the map. */
const BAR = 4;
/** The agent gives no more at once. */
const MOST_ASKED = 1_000;

export default function Logs() {
  const { connection } = useEntry();
  const state = useFrame(connection);
  const { service, time } = useLocalSearchParams<{ service?: string; time?: string }>();
  if (state.tooOldFor.includes('logs')) {
    return (
      <MachinePage title="Logs" state={state}>
        <OldMachine
          says="The version there cannot send its logs to this app. Everything else works as before."
          state={state}
        />
      </MachinePage>
    );
  }
  // Before the machine has answered, nothing is known about the rights.
  if (state.status === 'online' && !state.permissions.logs) {
    return (
      <MachinePage title="Logs" state={state}>
        <Sheet style={styles.alone}>
          <MayNot missing="logs" state={state} />
        </Sheet>
      </MachinePage>
    );
  }
  // The minute that the link names is shown whole.
  const at = numberOf(time);
  return <Reader state={state} from={service || null} at={at === null ? null : at + 60_000} />;
}

function Reader({ state, from, at }: { state: State; from: string | null; at: number | null }) {
  const { machine, connection } = useEntry();
  const router = useRouter();
  const focused = useIsFocused();
  const online = state.status === 'online';
  const [source, setSource] = useState(from);
  const [level, setLevel] = useState<(typeof LEVELS)[number]>('All');
  const [typed, setTyped] = useState<string | null>(null);
  const [search, setSearch] = useState<string | null>(null);
  /** Only lines before this time are shown, which a link to a moment asks for. */
  const [until, setUntil] = useState(at);
  const searching = typed !== null;
  const stopSearch = () => {
    setTyped(null);
    setSearch(null);
  };
  // Not with every letter.
  useEffect(() => {
    const timer = setTimeout(() => setSearch(typed?.trim() || null), 400);
    return () => clearTimeout(timer);
  }, [typed]);
  // Back closes the search first.
  useEffect(() => {
    if (!searching) return;
    const back = BackHandler.addEventListener('hardwareBackPress', () => {
      setTyped(null);
      setSearch(null);
      return true;
    });
    return () => back.remove();
  }, [searching]);

  const log = useLog(connection, { source, severity: SEVERITY[level], search }, until, focused && online);
  const paused = log.stopped || until !== null;
  const list = useRef<FlatList<Numbered>>(null);
  /** The list was stopped by scrolling, so scrolling back starts it again. */
  const scrolled = useRef(false);
  const follow = () => {
    scrolled.current = false;
    setUntil(null);
    log.follow();
    list.current?.scrollToOffset({ offset: 0, animated: false });
  };
  const stop = () => {
    scrolled.current = false;
    log.stop();
  };

  // The map: a minute for every few points of width.
  const { width } = useWindowDimensions();
  const now = useNow();
  const minutes = Math.ceil(width / BAR);
  const end = until ?? now;
  const start = end - (minutes - 1) * 60_000;
  const unit = source?.endsWith('.service') ? source : null;
  const { data: activity } = useAnswer(`log map ${unit} ${minutes} ${Math.floor(end / 30_000)}`, online, () =>
    connection.logActivity({ from: start, to: end }, unit),
  );
  const map = minutesOf(activity ?? [], start, minutes);
  /** The minute that the list has reached. */
  const [seen, setSeen] = useState<number | null>(null);
  // The list wants the same function for as long as it lives.
  const [onSeen] = useState(() => ({ viewableItems }: { viewableItems: ListViewToken[] }) => {
    const line = viewableItems[0]?.item as Numbered | undefined;
    if (line) setSeen(line.time - (line.time % 60_000));
  });

  const [chosen, setChosen] = useState<{ line: Line; open: boolean } | null>(null);
  const watchNight = useNightWatch();
  const [picking, setPicking] = useState<number | null>(null);
  const { bottom } = useSafeAreaInsets();
  const newestFirst = [...log.lines].reverse();

  return (
    <Page
      scrolls={false}
      top={
        <>
          <TopBar
            title="Logs"
            sub={machine.name}
            onHoldLive={watchNight}
            onBack={searching ? stopSearch : () => router.back()}
            live={searching ? undefined : !online ? 'connecting' : paused ? 'paused' : 'live'}
            search={typed === null ? undefined : { label: 'Search the lines', value: typed, onChange: setTyped }}
            actions={
              searching ? undefined : (
                <>
                  <IconButton
                    icon={paused ? 'resume' : 'pause'}
                    label={paused ? 'Read again' : 'Pause'}
                    onPress={paused ? follow : stop}
                  />
                  <IconButton icon="search" label="Search" onPress={() => setTyped('')} />
                </>
              )
            }
          />
          <LostLine state={state} />
        </>
      }
    >
      <KeyboardAvoidingView behavior="padding" style={styles.fill}>
        <View style={styles.caption}>
          <Text kind="secondLine" color="textQuiet">
            Lines a minute
          </Text>
          <Text kind="secondLine" color="textQuiet">
            since {clock(start)}
          </Text>
        </View>
        <LogMap
          minutes={map}
          at={paused ? seen : null}
          lit={search ? new Set(log.lines.map(({ time }) => time - (time % 60_000))) : undefined}
          label={`Lines a minute since ${clock(start)}: ${count(map.reduce((all, { lines }) => all + lines, 0))} lines, ${count(map.reduce((all, { errors }) => all + errors, 0))} errors`}
        />
        <Chips
          label="Lines shown"
          options={LEVELS}
          value={level}
          onChange={setLevel}
          top={8}
          bottom={14}
          after={
            <Chip
              label={source === null ? 'Service' : clean(shortService(source))}
              chosen={source !== null}
              more
              onPress={() => setPicking(start)}
            />
          }
        />
        {!log.loaded ? (
          log.error ? (
            <Says text={cleanText(log.error, 300)} onRetry={log.retry} />
          ) : (
            <Waiting state={state} />
          )
        ) : (
          <Sheet style={styles.sheet}>
            {log.lines.length === 0 ? (
              <Says text={search ? 'No line has these words.' : 'No lines.'} />
            ) : (
              <FlatList
                ref={list}
                // Upside down: the newest line is at the lower edge and stays there.
                inverted
                data={newestFirst}
                keyExtractor={({ id }) => String(id)}
                renderItem={({ item }) => (
                  <LogLine
                    time={clockExactly(item.time)}
                    source={clean(item.source)}
                    text={item.message.slice(0, 500)}
                    severity={item.severity === 'critical' ? 'error' : item.severity}
                    find={search}
                    onPress={() => setChosen({ line: item, open: true })}
                  />
                )}
                onScroll={({ nativeEvent: { contentOffset } }) => {
                  if (contentOffset.y > 60 && !log.stopped) {
                    log.stop();
                    scrolled.current = true;
                  } else if (contentOffset.y < 8 && log.stopped && scrolled.current) {
                    scrolled.current = false;
                    log.follow();
                  }
                }}
                scrollEventThrottle={100}
                onEndReached={log.older}
                onEndReachedThreshold={1}
                onViewableItemsChanged={onSeen}
                keyboardShouldPersistTaps="handled"
                // Upside down, so the top is what is seen at the bottom.
                contentContainerStyle={{ paddingTop: bottom + space.inner, paddingBottom: space.inner }}
              />
            )}
            {log.waiting > 0 && until === null ? (
              <View pointerEvents="box-none" style={[styles.newer, { bottom: bottom + space.margin }]}>
                <NewLines count={log.waiting} onPress={follow} />
              </View>
            ) : null}
          </Sheet>
        )}
      </KeyboardAvoidingView>
      {chosen ? (
        <OneLine
          line={chosen.line}
          open={chosen.open}
          onClose={() => setChosen({ line: chosen.line, open: false })}
          onSource={(name) => {
            setSource(name);
            setChosen({ line: chosen.line, open: false });
          }}
        />
      ) : null}
      <Sources
        since={picking}
        online={online}
        onClose={() => setPicking(null)}
        onChoose={(name) => {
          setSource(name);
          setPicking(null);
        }}
      />
    </Page>
  );
}

/** A line with all of its text, and what can be done from it. */
function OneLine({
  line,
  open,
  onClose,
  onSource,
}: {
  line: Line;
  open: boolean;
  onClose: () => void;
  onSource: (source: string) => void;
}) {
  const say = useSay();
  const openPage = useOpenPage();
  const { time, source, message, severity } = line;
  const when = `${day(time)} ${clockExactly(time)}`;
  return (
    <SheetOverPage visible={open} title={clean(source)} sub={`${WORD[severity]}, ${when}`} onClose={onClose}>
      <View style={styles.pad}>
        <LogText>{message.slice(0, 4000)}</LogText>
      </View>
      <ListRow icon="logs" title={`Only lines from ${clean(source)}`} onPress={() => onSource(source)} />
      <ListRow
        icon="history"
        title={`What ran at ${clock(time)}`}
        onPress={() => {
          onClose();
          openPage('history', { time: String(time) });
        }}
      />
      <View style={styles.pad}>
        <Button
          label="Copy the line"
          kind="quiet"
          onPress={() =>
            copy(`${when} ${clean(source)}: ${message}`, true).then(() => {
              onClose();
              say({ text: 'Copied' });
            })
          }
        />
      </View>
    </SheetOverPage>
  );
}

/** Who wrote how much since the map begins, to show the lines of one of them. */
function Sources({
  since,
  online,
  onClose,
  onChoose,
}: {
  since: number | null;
  online: boolean;
  onClose: () => void;
  onChoose: (source: string | null) => void;
}) {
  const { connection } = useEntry();
  const { data, error } = useAnswer(since === null ? null : `log sources ${since}`, online, () =>
    connection.logs({ after: since, limit: MOST_ASKED }),
  );
  // One answer holds only the newest lines, so the count begins at the first of them.
  const first = data?.[0]?.time ?? since;
  const sources = bySource(data ?? []);
  return (
    <SheetOverPage
      visible={since !== null}
      title="Service"
      sub={first === null ? undefined : `Lines since ${clock(first)}`}
      onClose={onClose}
    >
      <ListRow
        icon="logs"
        title="All services"
        value={data ? count(data.length) : undefined}
        arrow={false}
        onPress={() => onChoose(null)}
      />
      {data ? (
        sources
          .slice(0, 50)
          .map(({ source, lines }) => (
            <ShareRow
              key={source}
              name={source.replace(/\.service$/, '')}
              kind={source.endsWith('.service') ? 'service' : 'program'}
              title={clean(source)}
              value={count(lines)}
              share={lines / sources[0]!.lines}
              arrow={false}
              onPress={() => onChoose(source)}
            />
          ))
      ) : error ? (
        <Says text={error} />
      ) : (
        <WaitingRow />
      )}
    </SheetOverPage>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  alone: { flexGrow: 1, marginTop: space.inner },
  caption: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    paddingHorizontal: space.margin,
    paddingBottom: space.inner,
  },
  sheet: { flex: 1, paddingTop: space.inner, paddingBottom: 0, gap: 0, overflow: 'hidden' },
  newer: { position: 'absolute', left: 0, right: 0 },
  pad: { paddingHorizontal: space.margin, paddingVertical: space.inner },
});
