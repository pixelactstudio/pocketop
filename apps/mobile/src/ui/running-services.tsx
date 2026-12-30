// The services of a machine: what failed first, then what runs, then what is stopped.
import { memo, type ReactNode } from 'react';
import { View } from 'react-native';
import type { ServiceState } from '@pocketop/protocol';
import { clean } from '@pocketop/client/check.ts';
import { cores, since, size } from '@pocketop/client/format.ts';
import { servicesWithUse, type ServiceUse } from '@pocketop/client/programs.ts';
import { shortService } from '@pocketop/client/running.ts';

import { useMachineState } from '../machines.ts';
import { Chips } from './button.tsx';
import { useFirstChosen, useMarked } from './choosing.ts';
import { useKept } from './kept.ts';
import { useEntry } from './machine.tsx';
import { useNow } from './now.ts';
import { useOpenPage } from './program-rows.tsx';
import { ProcessRow, SectionTitle } from './rows.tsx';
import { CountHead } from './running-head.tsx';
import { SheetList } from './sheet-list.tsx';
import { useSettled } from './use-settled.ts';
import { Says, Waiting } from './waiting.tsx';

const NEEDS = { services: true, processes: true };
const FILTERS = ['All', 'Failed', 'Running', 'Stopped'] as const;
type Filter = (typeof FILTERS)[number];

/** One that is just changing counts as running, so that it has a place. */
const groupOf = (state: ServiceState): Exclude<Filter, 'All'> =>
  state === 'failed' ? 'Failed' : state === 'stopped' ? 'Stopped' : 'Running';

type Item = { key: string; title: string; count: number } | { key: string; service: ServiceUse };

export function ServiceList({ above, search, onSearch }: { above: ReactNode; search: string | null; onSearch: () => void }) {
  const { connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  const now = useNow();
  const [filter, setFilter] = useKept<Filter>('filter', () => 'All');
  const settled = useSettled(state);
  const old = state.status !== 'online';

  const services = servicesWithUse(state.live.services, state.live.processes);
  const wanted = (search ?? '').trim().toLowerCase();
  const found = services
    .filter(({ name, description }) => [name, description].some((text) => text.toLowerCase().includes(wanted)))
    .sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
  const groups = (['Failed', 'Running', 'Stopped'] as const).map((title) => ({
    title,
    members: found.filter((service) => groupOf(service.state) === title),
  }));
  const counts = Object.fromEntries([
    ['All', found.length],
    ...groups.map(({ title, members }) => [title, members.length]),
  ]) as Record<Filter, number>;
  const items = groups
    .filter(({ title, members }) => (filter === 'All' || filter === title) && members.length > 0)
    .flatMap(({ title, members }): Item[] => [
      { key: `title ${title}`, title, count: members.length },
      ...members.map((service) => ({ key: service.name, service })),
    ]);

  const marked = useMarked();
  const top = items.find((item) => 'service' in item);
  useFirstChosen(top && { page: 'service', params: { name: top.key } }, (chosen) =>
    services.some((one) => one.name === chosen.params.name),
  );

  if (state.live.services.length === 0 && !settled) {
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
        <>
          {search === null ? (
            <>
              {above}
              <CountHead total={services.length} one="service" old={old} onSearch={onSearch} />
            </>
          ) : null}
          <Chips label="Which services" options={FILTERS} counts={counts} value={filter} onChange={setFilter} />
        </>
      }
      empty={
        <Says
          text={
            search !== null
              ? 'No service matches.'
              : filter === 'All'
                ? 'This machine shows no services.'
                : `No service ${filter === 'Failed' ? 'failed' : filter === 'Running' ? 'runs' : 'is stopped'}.`
          }
        />
      }
      renderItem={({ item }) => {
        if ('title' in item) return <SectionTitle title={item.title} note={String(item.count)} />;
        const { name, description, state: its, use, since: changed, memory } = item.service;
        const failed = its === 'failed';
        const known = memory !== null || use.processes > 0;
        return (
          <Line
            name={name}
            description={clean(description)}
            state={failed ? 'failed' : its === 'stopped' ? 'stopped' : old ? 'old' : undefined}
            value={failed ? 'Failed' : its === 'changing' ? 'Changing' : known ? size(use.memory) : undefined}
            other={failed ? (changed === null ? undefined : since(changed, now)) : known ? cores(use.cpu) : undefined}
            selected={marked((chosen) => chosen.params.name === name)}
          />
        );
      }}
    />
  );
}

const Line = memo(function Line({
  name,
  description,
  state,
  value,
  other,
  selected,
}: {
  name: string;
  description: string;
  state?: 'failed' | 'stopped' | 'old';
  value?: string;
  other?: string;
  selected?: boolean;
}) {
  const open = useOpenPage();
  const short = shortService(name);
  return (
    <ProcessRow
      name={short}
      kind="service"
      title={clean(short)}
      second={description}
      value={value}
      other={other}
      state={state}
      selected={selected}
      onPress={() => open('service', { name })}
    />
  );
});
