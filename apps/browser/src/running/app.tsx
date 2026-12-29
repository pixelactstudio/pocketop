// One program: what its processes use now, ending them, and what was recorded for it.
import { placeName } from '@pocketop/client/addresses.ts';
import { aboutProgram } from '@pocketop/client/alert-me.ts';
import { clean } from '@pocketop/client/check.ts';
import { clock, coresParts, cpuHours, date, plural, share, size, sizeParts, speedParts, weekday } from '@pocketop/client/format.ts';
import { sum } from '@pocketop/client/live.ts';
import { appName } from '@pocketop/client/measures.ts';
import { sumOf } from '@pocketop/client/programs.ts';
import { shortService } from '@pocketop/client/running.ts';
import type { Run, UsageTotal } from '@pocketop/protocol';
import { Link, useParams } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { ProgramMark } from '../parts.tsx';
import { DetailHead, useOpenDetail } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import { Facts, Fold, Item, LinkItem } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, NotAllowed, useMay } from '../parts/states.tsx';
import { useAsk, useWatch } from '../use.ts';
import { AlertMe, SpanChoice, Tree, useEnd, useLinks, UseGraphs, usePast, useUse } from './shared.tsx';
import './running.css';

const ADDRESSES = 5;
/** The processes that are asked for at once. */
const MOST_RUNS = 100;

export default function App() {
  const { name = '' } = useParams({ strict: false });
  return <Program key={name} name={appName(name)} />;
}

function Program({ name }: { name: string }) {
  const { connection, state, online } = useScreen();
  // The question before ending names the services that stop with it.
  useWatch({ processes: true, cpu: true, memory: true, services: true });
  const links = useLinks();
  const mayKill = useMay('kill');
  const end = useEnd();
  const past = usePast('Week');
  const use = useUse(past, 'app', name);
  const processes = state.live.processes.filter((one) => appName(one.name) === name);
  const isRunning = processes.length > 0;

  const recorded = useAsk(
    `app ${name} ${past.key}`,
    async () => {
      const range = past.range();
      const older = connection.state.tooOldFor;
      const [all, remote, runs] = await Promise.all([
        connection.usage(range),
        connection.usage(range, name),
        older.includes('runs') ? ([] as Run[]) : connection.runs(range, name, MOST_RUNS),
      ]);
      const traffic = (one: UsageTotal) => one.downBytes + one.upBytes;
      const most = remote
        .filter((one) => traffic(one) > 0)
        .sort((a, b) => traffic(b) - traffic(a))
        .slice(0, ADDRESSES);
      const names = older.includes('names')
        ? new Map<string, string>()
        : await connection.names(most.map((one) => one.name)).catch(() => new Map<string, string>());
      return {
        total: all.find((one) => one.name === name) ?? null,
        cpu: sum(all, (one) => one.cpuMs),
        addresses: most.map((one) => ({ ...one, shown: names.get(one.name) ?? one.name })),
        runs,
      };
    },
    { every: past.every && 5 * 60_000 },
  );
  // What a program that does not run now is shows in the processes of its busiest step.
  const busiest = isRunning ? undefined : use.data?.points.toSorted((a, b) => b.cpuMs - a.cpuMs)[0];
  const then = useAsk(`then ${name} ${busiest?.time}`, async () =>
    busiest ? connection.processesAt(Math.round(busiest.time + busiest.lasting / 2)) : null,
  );
  const known = processes[0] ?? then.data?.processes.find((one) => appName(one.name) === name);
  const total = sumOf(processes);
  const measured = total.downRate !== null || total.upRate !== null;
  const title = clean(name);

  return (
    <>
      <DetailHead
        title={title}
        second={
          isRunning ? plural(processes.length, 'process', 'processes') : state.live.processes.length ? 'Not running now' : undefined
        }
        mark={<ProgramMark name={name} inside={known?.container ?? known?.service ?? null} />}
        actions={
          mayKill && isRunning ? (
            <button className="button danger" disabled={!online} onClick={() => end(title, processes)}>
              {processes.length > 1 ? 'End all' : 'End process'}
            </button>
          ) : undefined
        }
      />
      {isRunning ? (
        <>
          <div className="running-figures">
            <Figures
              figures={[
                { name: 'CPU', value: coresParts(total.cpu).number, unit: coresParts(total.cpu).unit },
                { name: 'Memory', value: sizeParts(total.memory).number, unit: sizeParts(total.memory).unit },
                { name: 'Disk', ...asFigure(total.readRate + total.writeRate) },
                { name: 'Network', ...asFigure(measured ? (total.downRate ?? 0) + (total.upRate ?? 0) : null) },
              ]}
            />
          </div>
          <Section title="Processes now">
            <Tree processes={processes} inList />
          </Section>
        </>
      ) : null}

      <Section title="Recorded">
        <SpanChoice past={past} />
        <Answer of={recorded} rows={3}>
          {({ total, cpu }) =>
            total ? (
              <Facts
                rows={[
                  ['CPU time', cpu > 0 ? `${cpuHours(total.cpuMs)}, ${share((total.cpuMs / cpu) * 100)} of all` : cpuHours(total.cpuMs)],
                  ['Memory', `${size(total.memoryAverage)}, at most ${size(total.memoryPeak)}`],
                  ['Disk', `${size(total.readBytes)} read, ${size(total.writtenBytes)} written`],
                  ['Data', `${size(total.upBytes)} sent, ${size(total.downBytes)} received`],
                ]}
              />
            ) : null
          }
        </Answer>
        {use.knows ? (
          <Answer of={use} height={560}>
            {(data) => <UseGraphs name={title} use={data} />}
          </Answer>
        ) : null}
      </Section>

      {recorded.data?.addresses.length ? (
        <Section title="Addresses">
          <ul className="items">
            {recorded.data.addresses.map((one) => (
              <li key={one.name}>
                <Item
                  name={clean(one.shown)}
                  second={[placeName(one.name), `${size(one.downBytes)} received, ${size(one.upBytes)} sent`]
                    .filter(Boolean)
                    .join(', ')}
                />
              </li>
            ))}
          </ul>
        </Section>
      ) : null}

      {recorded.data?.runs.length ? <Runs runs={recorded.data.runs} /> : null}

      {known ? (
        <Section title="This program">
          <Facts
            rows={[
              known.container !== null && [
                'Container',
                <Link key="c" className="running-link" {...links.container(known.container)}>
                  {clean(known.container)}
                </Link>,
              ],
              known.container === null &&
                known.service !== null && [
                  'Service',
                  <Link key="s" className="running-link" {...links.service(known.service)}>
                    {clean(shortService(known.service))}
                  </Link>,
                ],
              ['User', clean(known.user)],
            ]}
          />
        </Section>
      ) : null}

      <AlertMe wishes={aboutProgram(name)} />
      {!mayKill && isRunning ? <NotAllowed right="kill" /> : null}
    </>
  );
}

const asFigure = (rate: number | null) => {
  if (rate === null) return { value: '–' };
  const { number, unit } = speedParts(rate);
  return { value: number, unit };
};

/** `Wed 02:00 to 03:40`, `Wed 08:02 to now`. */
function ranFor({ started, ended }: Run, now: number): string {
  const at = (time: number) => `${now - time < 6 * 86_400_000 ? weekday(time) : date(time)} ${clock(time)}`;
  if (ended === null) return `${at(started)} to now`;
  return `${at(started)} to ${ended - started < 86_400_000 ? clock(ended) : at(ended)}`;
}

function Runs({ runs }: { runs: Run[] }) {
  const { machine, now } = useScreen();
  const links = useLinks();
  const openDetail = useOpenDetail();
  return (
    <Section title="Processes in this time">
      <Fold items={runs} keyOf={(run) => `${run.pid} ${run.started}`} label="Processes in this time">
        {(run) => (
          <LinkItem
            {...(run.ended === null
              ? { ...openDetail, ...links.process({ pid: run.pid, started: Math.floor(run.started / 1000) }) }
              : {
                  to: '/machines/$id/history/at/$time' as const,
                  params: { id: machine.id, time: String(Math.round((run.started + run.ended) / 2)) },
                })}
            name={ranFor(run, now)}
            second={`Process ${run.pid}, ${cpuHours(run.cpuMs)} of CPU time, at most ${size(run.memoryPeak)}`}
          />
        )}
      </Fold>
    </Section>
  );
}
