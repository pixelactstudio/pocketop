// What runs on a machine: processes, services and containers, each as a list that can be searched.
import { useIsFocused, useLocalSearchParams } from 'expo-router';
import { useEffect, type ReactElement } from 'react';
import { BackHandler, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { SORTS, type Sort } from '@pocketop/client/running.ts';


import ContainerPage from '@/app/machine/[id]/container';
import FamilyPage from '@/app/machine/[id]/family';
import ProcessPage from '@/app/machine/[id]/process';
import ServicePage from '@/app/machine/[id]/service';
import { TopBar } from '@/ui/bars';
import { Segments } from '@/ui/button';
import { useForget, useKept } from '@/ui/kept';
import { ListAndPage } from '@/ui/list-page';
import { useEntry } from '@/ui/machine';
import { MachineBar } from '@/ui/machine-bar';
import { liveOf, LostLine, Page } from '@/ui/page';
import { usePull } from '@/ui/pull';
import { ContainerList } from '@/ui/running-containers';
import { ProcessList } from '@/ui/running-processes';
import { ServiceList } from '@/ui/running-services';
import { space } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';

const PARTS = ['Processes', 'Services', 'Containers'] as const;
type Part = (typeof PARTS)[number];

/** What a row of one of the lists opens. */
const PAGES: Record<string, () => ReactElement> = {
  process: ProcessPage,
  family: FamilyPage,
  service: ServicePage,
  container: ContainerPage,
};

export default function Running() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  const focused = useIsFocused();
  const { bottom } = useSafeAreaInsets();
  // The link of a widget can name the list and its order. It opens the page anew each time.
  const asked = useLocalSearchParams<{ part?: string; sort?: string }>();
  const [part, setPart] = useKept<Part>('part', () => PARTS.find((one) => one.toLowerCase() === asked.part) ?? 'Processes');
  const [search, setSearch] = useKept<string | null>('search', () => null);
  const [sort, setSort] = useKept<Sort>('sort', () => SORTS.find((one) => one.toLowerCase() === asked.sort) ?? 'CPU');
  const [tree, setTree] = useKept('tree', () => false);
  const forget = useForget();
  // The filter and the opened branches belong to the list that is shown.
  const show = (next: Part) => {
    if (next !== part) forget('filter', 'opened');
    setPart(next);
  };

  const searching = search !== null;
  useEffect(() => {
    if (!searching || !focused) return;
    // Back closes the search before it leaves the machine.
    const back = BackHandler.addEventListener('hardwareBackPress', () => {
      setSearch(null);
      return true;
    });
    return () => back.remove();
  }, [searching, focused, setSearch]);

  const above = (
    <View style={styles.parts}>
      <Segments label="What to show" options={PARTS} value={part} onChange={show} />
    </View>
  );
  const list = { above, search, onSearch: () => setSearch('') };
  return (
    <ListAndPage
      list={part}
      render={({ page }) => {
        const Shown = PAGES[page]!;
        return <Shown />;
      }}
    >
      <Page
        scrolls={false}
        pull={usePull(connection, frame, false)}
        toastBottom={88 + bottom}
        top={
          <>
            {searching ? (
              <TopBar
                search={{ label: `Search ${part.toLowerCase()}`, value: search, onChange: setSearch }}
                onBack={() => setSearch(null)}
              />
            ) : (
              <MachineBar live={liveOf(frame)} />
            )}
            <LostLine state={frame} />
          </>
        }
      >
        {part === 'Processes' ? (
          <ProcessList {...list} sort={sort} onSort={setSort} tree={tree} onTree={setTree} />
        ) : part === 'Services' ? (
          <ServiceList {...list} />
        ) : (
          <ContainerList {...list} sort={sort} onSort={setSort} />
        )}
      </Page>
    </ListAndPage>
  );
}

const styles = StyleSheet.create({ parts: { paddingHorizontal: space.margin, paddingTop: space.inner } });
