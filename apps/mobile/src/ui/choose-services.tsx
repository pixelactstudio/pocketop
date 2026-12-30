// Chooses the services and containers that the widget of a machine shows, at most six.
import { useEffect, useState } from 'react';
import { BackHandler, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { clean } from '@pocketop/client/check.ts';
import { shortService } from '@pocketop/client/running.ts';

import { pickedOf } from '@/lib/reading';
import { MOST_PICKED, type Pickable } from '@/lib/widget-setup';
import { askPickable } from '@/reading';
import { CheckRow } from './alerts.tsx';
import { TopBar } from './bars.tsx';
import { Button, IconButton } from './button.tsx';
import { SectionTitle, WaitingRow } from './rows.tsx';
import { SheetList } from './sheet-list.tsx';
import { Sheet } from './sheet.tsx';
import { Headline } from './stage.tsx';
import { Text } from './text.tsx';
import { space, useTheme } from './theme.ts';

type Item = { key: string; title: string; count: number } | { key: string; one: Pickable };

/** One that was picked and that the machine does not list, so that it can still be taken away. */
function missing(pick: string): Pickable {
  const { kind = 'service', name = pick } = pickedOf(pick) ?? {};
  const short = shortService(name);
  return { pick, kind, name: short, image: null, title: clean(short), second: 'Not in the list now', state: 'stopped' };
}

export function ChooseServices({
  id,
  name,
  picked,
  onChange,
  onClose,
}: {
  /** Of the machine. */
  id: string;
  name: string;
  /** See `pickOf`. In the order of the widget. */
  picked: string[];
  /** With all that the machine has, which says how those that are picked are doing. */
  onChange: (picked: string[], all: Pickable[]) => void;
  onClose: () => void;
}) {
  const theme = useTheme();
  const { bottom } = useSafeAreaInsets();
  /** Undefined while asking, null when the machine does not answer. */
  const [found, setFound] = useState<Pickable[] | null>();
  const [attempt, setAttempt] = useState(0);
  const [search, setSearch] = useState<string | null>(null);

  useEffect(() => {
    let wanted = true;
    askPickable(id)
      .then((all) => (wanted ? setFound(all) : undefined))
      .catch(console.warn);
    return () => {
      wanted = false;
    };
  }, [id, attempt]);

  const searching = search !== null;
  useEffect(() => {
    if (!searching) return;
    // Back closes the search before it leaves the page.
    const back = BackHandler.addEventListener('hardwareBackPress', () => {
      setSearch(null);
      return true;
    });
    return () => back.remove();
  }, [searching]);

  const bar = searching ? (
    <TopBar search={{ label: 'Search services', value: search, onChange: setSearch }} onBack={() => setSearch(null)} />
  ) : (
    <TopBar title="Choose services" sub={name} onBack={onClose} />
  );

  if (found === null) {
    return (
      <View style={[styles.fill, { backgroundColor: theme.stage }]}>
        {bar}
        <Sheet style={styles.fill}>
          <View style={styles.words}>
            <Text kind="section" accessibilityRole="header">
              {name} does not answer
            </Text>
            <Text kind="paragraph" color="textQuiet">
              The list of services comes from the machine, so it has to be reached to choose. What was chosen before
              stays.
            </Text>
            <Button
              label="Try again"
              kind="quiet"
              onPress={() => {
                setFound(undefined);
                setAttempt(attempt + 1);
              }}
            />
          </View>
        </Sheet>
      </View>
    );
  }

  const full = picked.length >= MOST_PICKED;
  const wanted = (search ?? '').trim().toLowerCase();
  const matches = ({ title, second }: Pickable) => [title, second].some((text) => text.toLowerCase().includes(wanted));
  const all = new Map((found ?? []).map((one) => [one.pick, one]));
  const chosen = found ? picked.map((pick) => all.get(pick) ?? missing(pick)) : [];
  const others = (found ?? []).filter(({ pick }) => !picked.includes(pick));
  const items = [
    ['Chosen', chosen] as const,
    ['Containers', others.filter((one) => one.kind === 'container')] as const,
    ['Services', others.filter((one) => one.kind === 'service')] as const,
  ].flatMap(([title, list]): Item[] => {
    const shown = list.filter(matches);
    if (shown.length === 0) return [];
    return [{ key: title, title, count: shown.length }, ...shown.map((one) => ({ key: one.pick, one }))];
  });
  const toggle = (pick: string) =>
    onChange(picked.includes(pick) ? picked.filter((other) => other !== pick) : [...picked, pick], found ?? []);

  return (
    <View style={[styles.fill, { backgroundColor: theme.stage }]}>
      {bar}
      <SheetList
        data={items}
        keyExtractor={(item) => item.key}
        above={
          searching ? null : (
            <Headline
              value={String(picked.length)}
              unit={`of ${MOST_PICKED}`}
              below={full ? 'Six is the most. Take one away to choose another' : 'Services and containers'}
              lines={2}
            >
              <IconButton icon="search" label="Search services" onPress={() => setSearch('')} />
            </Headline>
          )
        }
        empty={
          found === undefined ? (
            <>
              <WaitingRow />
              <WaitingRow />
              <WaitingRow />
              <WaitingRow />
            </>
          ) : (
            <Text color="textQuiet" style={styles.none}>
              {searching ? 'Nothing is found' : 'This machine has no services or containers'}
            </Text>
          )
        }
        renderItem={({ item }) => {
          if ('count' in item) return <SectionTitle title={item.title} note={String(item.count)} />;
          const { pick, kind, image, title, second } = item.one;
          const checked = picked.includes(pick);
          return (
            <CheckRow
              name={image ?? item.one.name}
              inside={kind === 'container' ? item.one.name : undefined}
              kind={kind}
              title={title}
              second={second}
              checked={checked}
              off={full && !checked}
              onChange={() => toggle(pick)}
            />
          );
        }}
      />
      <View style={[styles.done, { backgroundColor: theme.sheet, paddingBottom: bottom + 12 }]}>
        <Button label="Done" onPress={onClose} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  words: { paddingHorizontal: space.margin, paddingTop: 4, gap: 16 },
  none: { paddingHorizontal: space.margin, paddingTop: 12 },
  done: { paddingHorizontal: space.margin, paddingTop: 12 },
});
