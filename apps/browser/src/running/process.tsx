// One process: what it uses now, what it is, what started it, its family, and ending it.
import { aboutProgram } from '@pocketop/client/alert-me.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { clock, coresParts, count, plural, share, size, sizeParts, speedParts, when } from '@pocketop/client/format.ts';
import { percent } from '@pocketop/client/live.ts';
import { appName } from '@pocketop/client/measures.ts';
import { familyOf, rowsOf, sumOf } from '@pocketop/client/programs.ts';
import { readable } from '@pocketop/client/rules.ts';
import { shortService } from '@pocketop/client/running.ts';
import { portsText, splitPath } from '@pocketop/client/used.ts';
import type { Process, ProcessDetails } from '@pocketop/protocol';
import { Link, useParams, useSearch } from '@tanstack/react-router';
import { Fragment, type ReactNode, useRef } from 'react';

import { useScreen } from '../context.ts';
import { ProgramMark } from '../parts.tsx';
import { DetailHead, useOpenDetail } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import { Facts, Fold, Item, LinkItem } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, Command, Failed, NotAllowed, Nothing, useMay, Waiting } from '../parts/states.tsx';
import { useAsk, useWatch } from '../use.ts';
import { same } from './end.ts';
import { AlertMe, LastMinute, SpanChoice, Tree, useEnd, useLinks, UseGraphs, usePast, useUse } from './shared.tsx';
import './running.css';

/** More is not read by anyone, and each is a row. */
const MOST_FILES = 300;

export default function ProcessPage() {
  const { pid = '0' } = useParams({ strict: false });
  const { started = 0 } = useSearch({ strict: false }) as { started?: number };
  return <One key={`${pid} ${started}`} pid={Number(pid)} started={started} />;
}

function One({ pid, started }: { pid: number; started: number }) {
  const { state, online } = useScreen();
  useWatch({ processes: true, cpu: true, memory: true, ports: true, services: true });
  const last = useRef<{ process: Process; endedAt: number | null }>(null);
  // A link without a start takes the one that has the PID when the page opens, and stays with it.
  const wanted = started || last.current?.process.started;
  const process = state.live.processes.find((one) => one.pid === pid && (!wanted || one.started === wanted));
  if (process) last.current = { process, endedAt: null };
  else if (last.current && last.current.endedAt === null && state.live.processes.length) {
    last.current.endedAt = state.live.time;
  }

  if (process) return <Running process={process} />;
  if (!state.live.processes.length) {
    return (
      <>
        <DetailHead title={`Process ${pid}`} />
        {online ? <Waiting /> : <Nothing>Shows when the machine is back.</Nothing>}
      </>
    );
  }
  return <Ended pid={pid} was={last.current} />;
}

function Ended({ pid, was }: { pid: number; was: { process: Process; endedAt: number | null } | null }) {
  return (
    <>
      <DetailHead title={was ? clean(was.process.name) : `Process ${pid}`} second={was ? `Process ${pid}` : undefined} />
      <Nothing>
        {was ? `This process has ended${was.endedAt === null ? '' : `, at ${clock(was.endedAt)}`}.` : 'This process is not running any more.'}
      </Nothing>
      {was ? <Records name={was.process.name} /> : null}
    </>
  );
}

function Running({ process }: { process: Process }) {
  const { machine, connection, state, online, now } = useScreen();
  const { pid, started } = process;
  const links = useLinks();
  const openDetail = useOpenDetail();
  const mayKill = useMay('kill');
  const end = useEnd();
  const knows = !state.tooOldFor.includes('details');
  const details = useAsk(`details ${pid} ${started} ${knows}`, async () => (knows ? connection.details(pid, started) : null));
  const found = details.data;

  const { cpu, memory, processes } = state.live;
  const threads = cpu?.cores.length ?? 0;
  const name = clean(process.name);
  const where = process.container ?? (process.service === null ? null : shortService(process.service));
  const ports = portsText(found?.ports ?? state.live.ports.filter((port) => port.pid === pid), clean(machine.name));
  const family = familyOf(process, processes);
  const members = rowsOf(family.branches).map((row) => row.process);
  const total = sumOf(members);
  const usedCpu = coresParts(process.cpu);
  const usedMemory = sizeParts(process.memory);
  const rate = (value: number | null) => {
    if (value === null) return { value: '–' };
    const { number, unit } = speedParts(value);
    return { value: number, unit };
  };
  const network =
    process.downRate === null && process.upRate === null ? null : (process.downRate ?? 0) + (process.upRate ?? 0);

  return (
    <>
      <DetailHead
        title={name}
        second={`Process ${pid}${where === null ? '' : ` in ${clean(where)}`}`}
        mark={<ProgramMark name={process.name} inside={process.container ?? process.service} />}
        actions={
          mayKill ? (
            <button className="button danger" disabled={!online} onClick={() => end(name, [process])}>
              End process
            </button>
          ) : undefined
        }
      />
      <div className="running-figures">
        <Figures
          figures={[
            { name: 'CPU', value: usedCpu.number, unit: usedCpu.unit },
            { name: 'Memory', value: usedMemory.number, unit: usedMemory.unit },
            { name: 'Disk', ...rate(process.readRate + process.writeRate) },
            { name: 'Network', ...rate(network) },
          ]}
        />
      </div>
      {threads > 0 && memory ? (
        <p className="quiet">
          {share(process.cpu / threads)} of the CPU, {share(percent(process.memory, memory.total))} of the memory
        </p>
      ) : null}
      <LastMinute name={name} of={(live) => live.processes.filter((one) => same(one, process))} />

      <Section title="This process">
        <Facts
          rows={[
            ['Running since', when(started * 1000, now)],
            ['User', clean(process.user)],
            process.container !== null && [
              'Container',
              <Link key="c" className="running-link" {...links.container(process.container)}>
                {clean(process.container)}
              </Link>,
            ],
            process.container === null &&
              process.service !== null && [
                'Service',
                <Link key="s" className="running-link" {...links.service(process.service)}>
                  {clean(shortService(process.service))}
                </Link>,
              ],
            ['Started by', <StartedBy key="p" process={process} details={found} />],
            ['Threads', found?.threads],
            ['Program', found?.program && cleanText(found.program, 1000)],
            ['Folder', found?.directory && cleanText(found.directory, 1000)],
            ['Control group', found?.group && cleanText(found.group, 1000)],
            [
              'Open ports',
              ports === 'None' ? (
                ports
              ) : (
                <Link key="o" className="running-link" to="/machines/$id/running/ports" params={{ id: machine.id }}>
                  {ports}
                </Link>
              ),
            ],
            ['Open files', found && (found.fileCount ?? found.files?.length ?? '–')],
            ['Connections', found && count(found.connectionCount)],
          ]}
        />
        {details.failed && !found ? <Failed text={readable(details.failed)} onRetry={details.reload} /> : null}
        {knows ? null : <Nothing>Its files and more show after an update of Pocketop on {clean(machine.name)}.</Nothing>}
      </Section>

      {(found?.command || process.command) && (
        <Section title="Command">
          {/* What another machine says is not offered to be copied with one click. */}
          {machine.id === 'this' ? (
            <Command text={cleanText(found?.command || process.command, 4000)} />
          ) : (
            <div className="command">
              <code>{cleanText(found?.command || process.command, 4000)}</code>
            </div>
          )}
        </Section>
      )}

      {members.length > 1 ? (
        <Section
          title="Family"
          aside={<span className="quiet">{plural(members.length, 'process', 'processes')}</span>}
        >
          <p className="quiet">
            {family.kind === 'process'
              ? family.starter
                ? `Started by ${clean(family.starter.name)}.`
                : ''
              : `All of the ${family.kind} ${clean(family.name)}.`}{' '}
            Together {coresParts(total.cpu).number} {coresParts(total.cpu).unit} and {size(total.memory)}.
          </p>
          <Tree processes={members} inList />
        </Section>
      ) : null}

      {found?.files?.length ? <Files files={found.files} count={found.fileCount ?? found.files.length} /> : null}
      {found?.connections.length ? <Connections of={found} /> : null}

      <Records name={process.name}>
        <ul className="items">
          <li>
            <LinkItem
              {...openDetail}
              {...links.app(process.name)}
              icon="program"
              name={`Every ${clean(appName(process.name))}`}
              second="Now and in this time"
            />
          </li>
        </ul>
      </Records>

      <AlertMe
        wishes={aboutProgram(
          process.name,
          { cpu: process.cpu, memory: process.memory },
          { threads: cpu?.cores.length, memory: memory?.total },
        )}
      />
      {mayKill ? null : <NotAllowed right="kill" />}
    </>
  );
}

/** The chain of those that started it, the nearest first. */
function StartedBy({ process, details }: { process: Process; details: ProcessDetails | null | undefined }) {
  const { state } = useScreen();
  const links = useLinks();
  const openDetail = useOpenDetail();
  const byPid = new Map(state.live.processes.map((one) => [one.pid, one]));
  const near = process.parent === null ? undefined : byPid.get(process.parent);
  const chain: [number, string][] =
    details?.parents ?? (near && near.started <= process.started ? [[near.pid, near.name]] : []);
  if (!chain.length) return null;
  return (
    <>
      {chain.map(([pid, name], i) => {
        const parent = byPid.get(pid);
        const words = `${clean(name)} ${pid}`;
        return (
          <Fragment key={pid}>
            {i ? ', ' : ''}
            {parent && parent.started <= process.started ? (
              <Link className="running-link" {...openDetail} {...links.process(parent)}>
                {words}
              </Link>
            ) : (
              words
            )}
          </Fragment>
        );
      })}
    </>
  );
}

function Files({ files, count: all }: { files: string[]; count: number }) {
  const shown = files.slice(0, MOST_FILES);
  return (
    <Section title="Open files" aside={<span className="quiet">{count(all)}</span>}>
      <Fold items={shown.map((path, i) => ({ path, i }))} keyOf={({ i }) => i} label="Open files">
        {({ path }) => {
          const file = splitPath(path);
          return <Item name={cleanText(file.name, 200)} second={cleanText(file.folder, 500)} />;
        }}
      </Fold>
      {all > shown.length ? <p className="quiet">And {count(all - shown.length)} more.</p> : null}
    </Section>
  );
}

function Connections({ of: { connections, connectionCount } }: { of: ProcessDetails }) {
  return (
    <Section title="Connections" aside={<span className="quiet">{count(connectionCount)}</span>}>
      <Fold items={connections.map((one, i) => ({ ...one, i }))} keyOf={({ i }) => i} label="Connections">
        {({ protocol, local, remote, state }) => (
          <Item
            name={cleanText(remote, 100)}
            second={cleanText(`${protocol.toUpperCase()} from ${local}, ${state.toLowerCase().replaceAll('_', ' ')}`, 200)}
          />
        )}
      </Fold>
      {connectionCount > connections.length ? (
        <p className="quiet">And {count(connectionCount - connections.length)} more.</p>
      ) : null}
    </Section>
  );
}

/** What was recorded of every process of this name. */
function Records({ name, children }: { name: string; children?: ReactNode }) {
  const past = usePast('Day');
  const program = appName(name);
  const use = useUse(past, 'app', program);
  if (!use.knows) return null;
  return (
    // A name can be longer than a heading has room for.
    <Section title={`Recorded for every ${clean(program)}`}>
      <SpanChoice past={past} />
      <Answer of={use} height={560}>
        {(data) => <UseGraphs name={clean(program)} use={data} />}
      </Answer>
      {children}
    </Section>
  );
}
