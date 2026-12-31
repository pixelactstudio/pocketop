// The disks: what is read and written now and by whom, how full each one is, and what was recorded.
// One of them opens beside the list.
import { clean } from '@pocketop/client/check.ts';
import { gaps } from '@pocketop/client/events.ts';
import { plural, share, speed, speedParts } from '@pocketop/client/format.ts';
import { percent } from '@pocketop/client/live.ts';
import { diskWords } from '@pocketop/client/measures.ts';
import { busiestPrograms, slices } from '@pocketop/client/programs.ts';
import { summary } from '@pocketop/client/range.ts';
import { combine } from '@pocketop/client/series.ts';

import { useScreen } from '../context.ts';
import { LiveGraph } from '../live-graph.tsx';
import { ListDetail, useOpenDetail } from '../parts/detail.tsx';
import { RecordedGraph } from '../parts/graph.tsx';
import { Sign, SpeedHead } from '../parts/heads.tsx';
import { fullestFirst, graphOf } from '../parts/live-data.ts';
import { PageHead, Section } from '../parts/page.tsx';
import { LinkItem } from '../parts/rows.tsx';
import { Nothing, NotYet, useCame, Waiting } from '../parts/states.tsx';
import { useWatch } from '../use.ts';
import { worstAbout } from '../words.ts';
import { Recorded, UsingRates } from './shared.tsx';

const NEEDS = { disks: true, busiest: true, temperatures: true };

export default function Disks() {
  const { machine, connection, state, online, gone, now } = useScreen();
  useWatch(NEEDS);
  const came = useCame('disks');
  const open = useOpenDetail();
  const { live, recent, alerts } = state;
  const { disks } = live;
  const { programs } = busiestPrograms(live);
  const using = slices(programs, 'disk', programs.length, 0).slices.map((one) => ({
    name: one.name,
    isContainer: false,
    program: programs.find((program) => program.name === one.name),
    first: one.readRate,
    second: one.writeRate,
  }));

  return (
    <>
      <div className="details-top details-disks-top">
        <PageHead title="Disks" />
      </div>
      {gone || !disks.length ? null : (
        <div className="details-stage details-disks-stage">
          <div className="stage">
            <SpeedHead chip="disks" live={live} recent={recent} alerts={alerts} connection={connection} online={online} now={now} />
          </div>
          <LiveGraph name="Reading and writing" data={graphOf('disks', live, recent)} />
        </div>
      )}
      <ListDetail back={{ to: '/machines/$id/disks', params: { id: machine.id } }}>
        <div className="page">
          {!live.time ? (
            <Waiting />
          ) : disks.length === 0 ? (
            came ? (
              <Nothing>This machine shows no disks.</Nothing>
            ) : (
              <NotYet />
            )
          ) : (
            <Section
              title={plural(disks.length, 'disk')}
              aside={disks.length > 4 ? <span className="quiet">fullest first</span> : null}
            >
              <ul className="items">
                {fullestFirst(live).map((disk) => {
                  const words = diskWords(disk);
                  return (
                    <li key={disk.mount}>
                      <LinkItem
                        {...open}
                        to="/machines/$id/disks/$mount"
                        params={{ id: machine.id, mount: disk.mount }}
                        icon="disk"
                        name={clean(disk.mount)}
                        second={`${words.fill}, ${words.activity}`}
                        value={
                          <>
                            <Sign of={worstAbout(alerts, disk.mount)} />
                            <b>{share(percent(disk.used, disk.total))}</b>
                          </>
                        }
                      />
                    </li>
                  );
                })}
              </ul>
            </Section>
          )}
          <UsingRates label="Using the disks now" rows={using} columns={['Read', 'Written']} />
          <Recorded
            metrics={['disk.read_rate', 'disk.write_rate']}
            by="disk"
            draw={({ series, events }) => {
              const of = (metric: string) => combine(series.filter((one) => one.metric === metric), 'sum');
              const [read, written] = [of('disk.read_rate'), of('disk.write_rate')];
              const [reads, writes] = [summary(read), summary(written)];
              const figure = (name: string, rate: number) => {
                const { number, unit } = speedParts(rate);
                return { name, value: number, unit };
              };
              return {
                figures:
                  reads && writes
                    ? [
                        figure('Average read', reads.average),
                        figure('Average written', writes.average),
                        figure('Peak read', reads.peak),
                        figure('Peak written', writes.peak),
                      ]
                    : [],
                main: combine(series, 'sum'),
                graphs: (
                  <RecordedGraph
                    name="Reading and writing"
                    lines={[
                      { points: read, name: 'Read' },
                      { points: written, name: 'Written' },
                    ]}
                    format={speed}
                    base={1024}
                    gaps={gaps(events, read)}
                  />
                ),
              };
            }}
          />
        </div>
      </ListDetail>
    </>
  );
}
