// The network: now, per interface and by program, what was recorded, and how much data each app used.
import { clean } from '@pocketop/client/check.ts';
import { gaps } from '@pocketop/client/events.ts';
import { size, speed, speedParts } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { busiestPrograms, containerOrName, slices } from '@pocketop/client/programs.ts';
import { summary } from '@pocketop/client/range.ts';
import { combine } from '@pocketop/client/series.ts';
import type { Network, Program, UsageTotal } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { LiveGraph } from '../live-graph.tsx';
import { Icon, ProgramMark } from '../parts.tsx';
import { RecordedGraph } from '../parts/graph.tsx';
import { SpeedHead } from '../parts/heads.tsx';
import { graphOf } from '../parts/live-data.ts';
import { Section } from '../parts/page.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, Nothing, Waiting } from '../parts/states.tsx';
import { type Column, Table } from '../parts/table.tsx';
import { say } from '../parts/toast.tsx';
import { useAsk, useWatch } from '../use.ts';
import { dataFigures, DataSpans, rangeOf, type DataSpan } from './data-span.tsx';
import { Detail, Recorded } from './shared.tsx';

const NEEDS = { networks: true, busiest: true };

export default function NetworkPage() {
  const { connection, state, online, now } = useScreen();
  useWatch(NEEDS);
  const { live, recent, alerts } = state;

  if (!live.time) {
    return (
      <Detail title="Network">
        <Waiting />
      </Detail>
    );
  }
  const physical = live.networks.filter((one) => one.physical);
  const virtual = live.networks.filter((one) => !one.physical);
  const { programs } = busiestPrograms(live);

  return (
    <Detail
      title="Network"
      stage={
        physical.length > 0 ? (
          <>
            <div className="stage">
              <SpeedHead chip="network" live={live} recent={recent} alerts={alerts} connection={connection} online={online} now={now} />
            </div>
            <LiveGraph name="Download and upload" data={graphOf('network', live, recent)} />
          </>
        ) : null
      }
    >
      {live.networks.length === 0 ? <Nothing>This machine shows no network interfaces.</Nothing> : null}
      <div className="details-two">
        {live.networks.length > 0 ? (
          <div className="details-stack">
            {physical.length > 0 ? (
              <Section title="Interfaces">
                <Interfaces label="Interfaces" rows={physical} />
              </Section>
            ) : null}
            {virtual.length > 0 ? (
              <Section title="Virtual" aside={<span className="quiet">Not added to the total</span>}>
                <Interfaces label="Virtual interfaces" rows={virtual} />
              </Section>
            ) : null}
          </div>
        ) : null}
        <UsingNow programs={programs} />
      </div>
      <Recorded
        metrics={['network.down_rate', 'network.up_rate']}
        by="network"
        draw={({ series, events }) => {
          // Of the interfaces that are added up, as the machine says now which those are.
          const names = new Set(physical.map((one) => one.name));
          const own = series.filter(({ label }) => names.size === 0 || names.has(label));
          const of = (metric: string) => combine(own.filter((one) => one.metric === metric), 'sum');
          const [down, up] = [of('network.down_rate'), of('network.up_rate')];
          const [received, sent] = [summary(down), summary(up)];
          const figure = (name: string, rate: number) => {
            const { number, unit } = speedParts(rate);
            return { name, value: number, unit };
          };
          return {
            figures:
              received && sent
                ? [
                    figure('Average down', received.average),
                    figure('Average up', sent.average),
                    figure('Peak down', received.peak),
                    figure('Peak up', sent.peak),
                  ]
                : [],
            main: down,
            graphs: (
              <RecordedGraph
                name="Download and upload"
                lines={[
                  { points: down, name: 'Down' },
                  { points: up, name: 'Up' },
                ]}
                format={speed}
                base={1024}
                gaps={gaps(events, down)}
              />
            ),
          };
        }}
      />
      <DataUsed programs={programs} />
    </Detail>
  );
}

const BY_NAME = { by: 'name', isDown: false };

function Interfaces({ label, rows }: { label: string; rows: Network[] }) {
  const columns: Column<Network>[] = [
    { id: 'name', name: 'Name', by: (one) => one.name },
    { id: 'down', name: 'Down', by: (one) => one.downRate, className: 'details-rate' },
    { id: 'up', name: 'Up', by: (one) => one.upRate, className: 'details-rate' },
  ];
  return (
    <Table label={label} columns={columns} rows={rows} keyOf={(one) => one.name} initial={BY_NAME} noun="interfaces" first={8} isLive>
      {(one) => (
        <tr key={one.name}>
          <th scope="row">
            <span className="details-name">{clean(one.name)}</span>
            {(one.addresses ?? []).map((address) => (
              <Address key={address} address={clean(address)} />
            ))}
          </th>
          <td className="details-rate">
            <b>{speed(one.downRate)}</b>
          </td>
          <td className="details-rate">
            <b>{speed(one.upRate)}</b>
          </td>
        </tr>
      )}
    </Table>
  );
}

/** An address that a click copies. */
const Address = ({ address }: { address: string }) => (
  <button
    className="details-address"
    aria-label={`Copy ${address}`}
    title="Copy the address"
    onClick={() =>
      navigator.clipboard.writeText(address).then(
        () => say('Copied'),
        () => say('This browser did not copy it. Select the address and copy it.'),
      )
    }
  >
    <span>{address}</span>
    <Icon name="copy" size={14} />
  </button>
);

/** A program is a container, or else named by itself: the list that leads to it. */
const Who = ({ name, program }: { name: string; program: Program | undefined }) => {
  const { machine } = useScreen();
  const isContainer = !!program?.container;
  return (
    <Link
      to={isContainer ? '/machines/$id/running/container/$name' : '/machines/$id/running/app/$name'}
      params={{ id: machine.id, name }}
      className="program"
    >
      <ProgramMark name={name} inside={program?.container ? program.name : (program?.service ?? null)} />
      <span className="words">
        <span className="title">{clean(name)}</span>
        {program ? <span className="second">{isContainer ? 'container' : clean(program.service ?? program.user)}</span> : null}
      </span>
    </Link>
  );
};

/** What sends and receives now. Without the rights to measure it, there is nothing to show. */
function UsingNow({ programs }: { programs: Program[] }) {
  const using = slices(programs, 'network', programs.length, 0, containerOrName).slices;
  if (using.length === 0) return null;
  type Row = (typeof using)[number];
  // The one that uses most of what is added up under this name.
  const main = (name: string) =>
    programs
      .filter((program) => containerOrName(program) === name)
      .sort((a, b) => (b.downRate ?? 0) + (b.upRate ?? 0) - (a.downRate ?? 0) - (a.upRate ?? 0))[0];
  const columns: Column<Row>[] = [
    { id: 'name', name: 'Name', by: (one) => one.name },
    { id: 'down', name: 'Down', by: (one) => one.downRate ?? 0, className: 'details-rate' },
    { id: 'up', name: 'Up', by: (one) => one.upRate ?? 0, className: 'details-rate' },
  ];
  return (
    <Section title="Using it now">
      <Table label="Using the network now" columns={columns} rows={using} keyOf={(one) => one.name} initial={{ by: 'down', isDown: true }} noun="programs" first={6} isLive>
        {(one) => (
          <tr key={one.name}>
            <th scope="row">
              <Who name={one.name} program={main(one.name)} />
            </th>
            <td className="details-rate">
              <b>{speed(one.downRate ?? 0)}</b>
            </td>
            <td className="details-rate">
              <b>{speed(one.upRate ?? 0)}</b>
            </td>
          </tr>
        )}
      </Table>
    </Section>
  );
}

/** The closest span of the history to each of these. */
const LOOK = { today: '24h', week: '7d', month: '30d' } as const;

/** What is counted per app: the unnamed rest is what was measured of no program. */
const OTHER = '';

function DataUsed({ programs }: { programs: Program[] }) {
  const { connection, machine } = useScreen();
  const [span, setSpan] = useState<DataSpan>('today');
  const data = useAsk(`data ${span}`, () => connection.usage(rangeOf(span)), { every: 5 * 60_000 });
  const apps = (data.data ?? []).filter((app) => app.downBytes + app.upBytes > 0);
  const total = apps.length ? { received: sum(apps, (app) => app.downBytes), sent: sum(apps, (app) => app.upBytes) } : undefined;
  const columns: Column<UsageTotal>[] = [
    { id: 'name', name: 'App', by: (app) => app.name },
    { id: 'received', name: 'Received', by: (app) => app.downBytes, className: 'details-rate' },
    { id: 'sent', name: 'Sent', by: (app) => app.upBytes, className: 'details-rate' },
  ];
  return (
    <Section title="Data used" aside={<DataSpans value={span} onChange={setSpan} />}>
      <Figures figures={dataFigures(span, total)} />
      <Answer of={data}>
        {() =>
          apps.length === 0 ? (
            <Nothing>Nothing was counted in this time. It is counted per app, and About says when that needs more rights.</Nothing>
          ) : (
            <Table label="Data used by app" columns={columns} rows={apps} keyOf={(app) => app.name} initial={{ by: 'received', isDown: true }} noun="apps" first={10}>
              {(app) => {
                const running = programs.find((program) => program.name === app.name);
                return (
                  <tr key={app.name}>
                    <th scope="row">
                      {app.name === OTHER ? (
                        <span className="program">
                          <ProgramMark name="+" inside={null} />
                          <span className="words">
                            <span className="title">Everything else</span>
                          </span>
                        </span>
                      ) : (
                        // What the history shows of an app: when it sent and received, and with whom.
                        <Link to="/machines/$id/history/usage" params={{ id: machine.id }} search={{ range: LOOK[span], app: app.name }} className="program">
                          <ProgramMark name={app.name} inside={running?.container ?? running?.service ?? null} />
                          <span className="words">
                            <span className="title">{clean(app.name)}</span>
                            {running ? (
                              <span className="second">{clean(running.container ? 'container' : (running.service ?? running.user))}</span>
                            ) : null}
                          </span>
                        </Link>
                      )}
                    </th>
                    <td className="details-rate">
                      <b>{size(app.downBytes)}</b>
                    </td>
                    <td className="details-rate">
                      <b>{size(app.upBytes)}</b>
                    </td>
                  </tr>
                );
              }}
            </Table>
          )
        }
      </Answer>
    </Section>
  );
}
