// The containers of a machine with two bars that compare them, and how to give access when none show.
import { memo, type ReactNode } from 'react';
import { StyleSheet, View } from 'react-native';
import { DOCKER_ACCESS } from '@pocketop/client/admin.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { coresParts, size, speed } from '@pocketop/client/format.ts';
import { containersWithUse, MEASURES, type ContainerUse } from '@pocketop/client/programs.ts';
import { containerProblem } from '@pocketop/client/recording.ts';
import { MEASURE_OF, sorted, SORTS, type Sort } from '@pocketop/client/running.ts';

import { copy } from '../copy.ts';
import { useMachineState } from '../machines.ts';
import { Button, Chips } from './button.tsx';
import { useFirstChosen, useMarked } from './choosing.ts';
import { LogText } from './logs.tsx';
import { useAnswer, useEntry } from './machine.tsx';
import { useSay } from './page.tsx';
import { useOpenPage } from './program-rows.tsx';
import { ContainerRow, SectionTitle } from './rows.tsx';
import { CountHead } from './running-head.tsx';
import { SheetList } from './sheet-list.tsx';
import { Text } from './text.tsx';
import { space } from './theme.ts';
import { useSettled } from './use-settled.ts';
import { TitleOfTwoColumns } from './values.tsx';
import { Says, Waiting } from './waiting.tsx';

const NEEDS = { containers: true, processes: true };

/** What stands in the first column: the value of the sorting, or the cores. */
const FIRST = {
  CPU: { title: 'Cores', text: (cpu: number) => coresParts(cpu).number, unit: 'cores' },
  Memory: { title: 'Cores', text: (cpu: number) => coresParts(cpu).number, unit: 'cores' },
  Name: { title: 'Cores', text: (cpu: number) => coresParts(cpu).number, unit: 'cores' },
  Disk: { title: 'Disk', text: speed, unit: 'on disks' },
  Network: { title: 'Network', text: speed, unit: 'on the network' },
} as const;

type Item =
  | { key: string; running: number }
  | { key: string; stopped: number }
  | { key: string; access: true }
  | { key: string; container: ContainerUse };

export function ContainerList({
  above,
  search,
  onSearch,
  sort,
  onSort,
}: {
  above: ReactNode;
  search: string | null;
  onSearch: () => void;
  sort: Sort;
  onSort: (sort: Sort) => void;
}) {
  const { connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  const old = state.status !== 'online';
  const settled = useSettled(state);
  const { data: status } = useAnswer('status', !old, () => connection.status());
  const problem = containerProblem(status?.problems ?? []);
  const { containers } = state.live;

  const wanted = (search ?? '').trim().toLowerCase();
  const found = containersWithUse(containers, state.live.processes).filter(({ name, image }) =>
    [name, image].some((text) => text.toLowerCase().includes(wanted)),
  );
  const running = sorted(
    found.filter((one) => one.running).map((one) => ({ name: one.name, key: one.id, use: one.use, one })),
    sort,
  ).map(({ one }) => one);
  const stopped = found.filter((one) => !one.running).sort((a, b) => a.name.localeCompare(b.name));
  const measure = sort === 'Disk' || sort === 'Network' ? MEASURES[MEASURE_OF[sort]] : MEASURES.cpu;
  const most = (value: (use: ContainerUse['use']) => number) => Math.max(1e-9, ...running.map((one) => value(one.use)));
  const [first, memory] = [most(measure), most(MEASURES.memory)];
  const column = FIRST[sort];
  const items: Item[] = [
    ...(running.length > 0 ? [{ key: 'title running', running: running.length }] : []),
    ...running.map((container) => ({ key: container.id, container })),
    ...(stopped.length > 0 ? [{ key: 'title stopped', stopped: stopped.length }] : []),
    ...stopped.map((container) => ({ key: container.id, container })),
  ];
  // Only Linux has a socket with a group.
  const help = !status || !/^(windows|macos)/i.test(status.system);
  // The machine says that some are missing.
  if (help && problem && search === null && containers.length > 0) items.push({ key: 'access', access: true });

  const marked = useMarked();
  const top = running[0] ?? stopped[0];
  useFirstChosen(top && { page: 'container', params: { name: top.name } }, (chosen) =>
    containers.some((one) => one.name === chosen.params.name),
  );

  if (containers.length === 0 && !settled) {
    return (
      <View style={{ flex: 1 }}>
        {above}
        <Waiting state={state} />
      </View>
    );
  }

  return (
    <SheetList
      tabs
      data={items}
      keyExtractor={(item) => item.key}
      above={
        search === null ? (
          <>
            {above}
            <CountHead total={containers.length} one="container" old={old} onSearch={onSearch} />
            {containers.length > 0 ? <Chips label="Sort by" options={SORTS} value={sort} onChange={onSort} /> : null}
          </>
        ) : null
      }
      empty={
        containers.length > 0 ? (
          <Says text="No container matches." />
        ) : help ? (
          <Access />
        ) : (
          <Says text="No container was found." />
        )
      }
      renderItem={({ item }) => {
        if ('running' in item) {
          return <TitleOfTwoColumns title={`${item.running} running`} first={column.title} last="Memory" />;
        }
        if ('stopped' in item) return <SectionTitle title="Stopped" note={String(item.stopped)} />;
        if ('access' in item) return <Access />;
        const { name, image, status: words, running: runs, use } = item.container;
        const value = column.text(measure(use));
        return (
          <Line
            name={name}
            image={image}
            status={cleanText(words, 80)}
            state={!runs ? 'stopped' : words.includes('(unhealthy)') ? 'unhealthy' : undefined}
            first={value}
            says={`${value} ${column.unit}`}
            // What reads as nothing has no bar, even when it is the largest of the list.
            firstShare={runs && value !== '0' ? measure(use) / first : 0}
            memory={size(use.memory)}
            memoryShare={runs ? use.memory / memory : 0}
            selected={marked((chosen) => chosen.params.name === name)}
          />
        );
      }}
    />
  );
}

const Line = memo(function Line({
  name,
  image,
  status,
  state,
  first,
  says,
  firstShare,
  memory,
  memoryShare,
  selected,
}: {
  name: string;
  image: string;
  status: string;
  state?: 'stopped' | 'unhealthy';
  first: string;
  says: string;
  firstShare: number;
  memory: string;
  memoryShare: number;
  selected?: boolean;
}) {
  const open = useOpenPage();
  return (
    <ContainerRow
      name={name}
      image={image}
      title={clean(name)}
      status={status}
      state={state}
      cores={{ value: first, share: firstShare, says }}
      memory={{ value: memory, share: memoryShare }}
      selected={selected}
      onPress={() => open('container', { name })}
    />
  );
});

/** Pocketop may not open the socket of the engine, as far as the phone can tell. */
function Access() {
  const say = useSay();
  return (
    <View style={styles.access}>
      <Text kind="paragraph" color="textQuiet">
        If there should be some, Pocketop may not open the socket of Docker or Podman. For Docker, run this on the machine:
      </Text>
      <LogText>{DOCKER_ACCESS}</LogText>
      <Button kind="quiet" label="Copy the command" onPress={() => copy(DOCKER_ACCESS).then(() => say({ text: 'Copied' }))} />
      <Text kind="secondLine" color="textQuiet">
        This gives Pocketop full control of the machine.
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({ access: { paddingHorizontal: space.margin, paddingTop: 4, gap: space.mark } });
