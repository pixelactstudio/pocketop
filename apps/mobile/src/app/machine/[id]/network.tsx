// Network: now, per interface and by program, what was recorded, and how much data each app used.
import { useState } from 'react';
import { View } from 'react-native';
import type { Network, Program } from '@pocketop/protocol';
import { clean } from '@pocketop/client/check.ts';
import { midnight, size, speed, speedParts } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { addressLine, samplesOf, together } from '@pocketop/client/measures.ts';
import { busiestPrograms, byUse, containerOrName, slices } from '@pocketop/client/programs.ts';
import { summary } from '@pocketop/client/range.ts';
import { combine, niceTop } from '@pocketop/client/series.ts';

import { copy } from '@/copy';
import { useMachineState } from '@/machines';
import { DataFigures, useDataSpan } from '@/ui/data-used';
import { LastMinute } from '@/ui/last-minute';
import { useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage, useSay } from '@/ui/page';
import { ofWhom, useOpenPage, useOpenProgram } from '@/ui/program-rows';
import { RecordedSection } from '@/ui/recorded-section';
import { FactRow, SectionTitle } from '@/ui/rows';
import { Sheet, SheetOverPage } from '@/ui/sheet';
import { Groups, Headline, SmallFigure } from '@/ui/stage';
import { space } from '@/ui/theme';
import { useFrame, usePick, useWatch } from '@/ui/use-live';
import { TitleOfTwoColumns, TwoValuesRow } from '@/ui/values';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { networks: true, busiest: true };

export default function NetworkPage() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  useWatch(connection, NEEDS);
  return (
    <MachinePage title="Network" state={frame} live>
      {frame.live.time === 0 ? (
        <Waiting state={frame} />
      ) : (
        <Now />
      )}
    </MachinePage>
  );
}

/** The container of a program, else what else it belongs to. */
const kindOf = (program: Program) => (program.container === null ? ofWhom(program) : 'container');

function Now() {
  const { connection } = useEntry();
  const state = useMachineState(connection);
  const open = useOpenProgram();
  const now = useNow();
  const online = state.status === 'online';
  const { data: today } = useAnswer(`data today ${Math.floor(now / 300_000)}`, online, () =>
    connection.usage({ from: midnight(Date.now()), to: Date.now() }),
  );
  // It is counted per app. Without the rights for that there is nothing to add up, which is not 0 B.
  const used = sum(today ?? [], (app) => app.downBytes + app.upBytes);
  const { networks } = state.live;
  const physical = networks.filter((one) => one.physical);
  const down = speedParts(sum(physical, (one) => one.downRate));
  const samples = samplesOf(state.recent, 'networks', (live) => {
    const own = live.networks.filter((one) => one.physical);
    return [sum(own, (one) => one.downRate), sum(own, (one) => one.upRate)];
  });
  const top = niceTop(Math.max(1024, ...samples.flatMap(({ values }) => values.map(Number))), 1024);
  const { programs } = busiestPrograms(state.live);
  const using = slices(programs, 'network', 4, 0, containerOrName).slices;
  return (
    <>
      <Groups>
        <View>
          <Headline
            value={down.number}
            unit={`${down.unit} down`}
            below={`${speed(sum(physical, (one) => one.upRate))} up`}
            keys
            old={!online}
          >
            {used > 0 ? (
              <SmallFigure value={size(used)} label="today" />
            ) : null}
          </Headline>
          <LastMinute state={state} what="Download" format={speed} samples={samples} top={top} scale={{ upper: speed(top) }} />
        </View>
      </Groups>
      <Sheet>
        <Interfaces networks={networks} />
        {using.length > 0 ? (
          <View>
            <TitleOfTwoColumns title="Using it now" first="Down" last="Up" />
            {using.map((slice) => {
              // The one that uses most of what is added up under this name.
              const main = byUse(
                programs.filter((program) => containerOrName(program) === slice.name),
                'network',
              )[0]!;
              return (
                <TwoValuesRow
                  key={slice.name}
                  name={slice.name}
                  inside={main.container === null ? main.service : main.name}
                  kind={main.container === null ? 'program' : 'container'}
                  title={clean(slice.name)}
                  second={kindOf(main)}
                  first={speed(slice.downRate ?? 0)}
                  last={speed(slice.upRate ?? 0)}
                  onPress={() => open(slice.name, main.container === null ? 'app' : 'container')}
                />
              );
            })}
          </View>
        ) : null}
        <Recorded />
        <DataUsed />
      </Sheet>
    </>
  );
}

/** Each with its address. A tap shows all of them. */
function Interfaces({ networks }: { networks: Network[] }) {
  const [open, setOpen] = useState(false);
  // As it was when tapped, and kept after closing: the sheet does not empty while it leaves, or when the interface goes.
  const [picked, setPicked] = useState<Network>();
  const say = useSay();
  const virtual = networks.filter((one) => !one.physical);
  const rows = (of: Network[]) =>
    of.map((one) => (
      <TwoValuesRow
        key={one.name}
        title={clean(one.name)}
        lines={2}
        second={one.addresses?.length ? clean(addressLine(one.addresses)!) : undefined}
        secondLines={2}
        first={speed(one.downRate)}
        last={speed(one.upRate)}
        onPress={
          one.addresses?.length
            ? () => {
                setPicked(one);
                setOpen(true);
              }
            : undefined
        }
      />
    ));
  return (
    <View>
      <TitleOfTwoColumns title="Interfaces" first="Down" last="Up" />
      {rows(networks.filter((one) => one.physical))}
      {virtual.length > 0 ? (
        <View style={{ marginTop: space.groups }}>
          <SectionTitle title="Virtual" note="Not added to the total" />
          {rows(virtual)}
        </View>
      ) : null}
      <SheetOverPage visible={open} title={clean(picked?.name ?? '')} sub="Hold an address to copy it" onClose={() => setOpen(false)}>
        {picked?.addresses?.map((address) => (
          <FactRow
            key={address}
            name={address.includes(':') ? 'IPv6' : 'IPv4'}
            value={clean(address)}
            onLongPress={() => {
              setOpen(false);
              copy(clean(address)).then(() => say({ text: 'Copied' }));
            }}
          />
        ))}
      </SheetOverPage>
    </View>
  );
}

/** Of the interfaces that are added up, as the machine says now which those are. */
function Recorded() {
  const { connection } = useEntry();
  return (
    <RecordedSection
      id="network"
      by="network"
      label="Download and upload over time"
      load={async ({ range, points }) => {
        const all = await connection.history({ range, points, metrics: ['network.down_rate', 'network.up_rate'] });
        const physical = new Set(connection.state.live.networks.filter((one) => one.physical).map((one) => one.name));
        const own = all.filter(({ label }) => physical.size === 0 || physical.has(label));
        const of = (metric: string) => combine(own.filter((series) => series.metric === metric), 'sum');
        return { down: of('network.down_rate'), up: of('network.up_rate') };
      }}
      draw={({ down, up }) => {
        const [received, sent] = [summary(down), summary(up)];
        const top = niceTop(Math.max(1024, received?.peak ?? 0, sent?.peak ?? 0), 1024);
        const figure = (name: string, first: number, second: number) => {
          const { number, unit } = speedParts(first);
          return { name, value: number, unit: `${unit} down`, second: { value: speed(second), unit: 'up' } };
        };
        return {
          samples: together([down, up]),
          top,
          scale: { upper: speed(top) },
          value: ({ values: [first, second] }) =>
            (first ?? 0) >= (second ?? 0) ? `${speed(first ?? 0)} down` : `${speed(second!)} up`,
          figures:
            received && sent
              ? [figure('Average', received.average, sent.average), figure('Peak', received.peak, sent.peak)]
              : undefined,
        };
      }}
    />
  );
}

/** How many apps stand on their own, before the rest is one row. */
const MOST = 3;

function DataUsed() {
  const { connection } = useEntry();
  const open = useOpenPage();
  const choice = useDataSpan();
  const online = usePick(connection, ({ status }) => status === 'online');
  const { data, error } = useAnswer(`data ${choice.id}`, online, () => connection.usage(choice.range()));
  const apps = (data ?? [])
    .filter((app) => app.downBytes + app.upBytes > 0)
    .sort((a, b) => b.downBytes + b.upBytes - (a.downBytes + a.upBytes));
  // An app without a name is what was measured of no program.
  const named = apps.filter((app) => app.name).slice(0, MOST);
  const rest = apps.filter((app) => !named.includes(app));
  // Only those that run now say what they belong to.
  const programs = busiestPrograms(connection.state.live).programs;
  return (
    <View>
      <SectionTitle title="Data used" />
      <DataFigures
        {...choice}
        received={apps.length > 0 ? sum(apps, (app) => app.downBytes) : undefined}
        sent={apps.length > 0 ? sum(apps, (app) => app.upBytes) : undefined}
      />
      {error && !data ? <Says text={error} /> : null}
      {data && apps.length === 0 ? (
        <Says text="Nothing was counted in this time. It is counted per app, and “About this machine” says when that needs more rights." />
      ) : null}
      {named.length > 0 ? (
        <>
          <TitleOfTwoColumns title="By app" first="Received" last="Sent" keys={false} />
          {named.map((app) => {
            const running = byUse(
              programs.filter((program) => program.name === app.name),
              'network',
            )[0];
            return (
              <TwoValuesRow
                key={app.name}
                name={app.name}
                inside={running?.container ?? running?.service}
                title={clean(app.name)}
                second={running ? kindOf(running) : undefined}
                first={size(app.downBytes)}
                last={size(app.upBytes)}
                columns={['received', 'sent']}
                onPress={() => open('data', { app: app.name })}
              />
            );
          })}
          {rest.length > 0 ? (
            <TwoValuesRow
              name="+"
              title="Everything else"
              first={size(sum(rest, (app) => app.downBytes))}
              last={size(sum(rest, (app) => app.upBytes))}
              columns={['received', 'sent']}
            />
          ) : null}
        </>
      ) : null}
    </View>
  );
}
