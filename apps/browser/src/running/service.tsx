// One service: whether it runs, what it uses, the end of its log, and restarting it.
import { aboutService } from '@pocketop/client/alert-me.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { MachineSaid } from '@pocketop/client/connection.ts';
import { coresParts, plural, since, sizeParts } from '@pocketop/client/format.ts';
import { asked } from '@pocketop/client/log.ts';
import { sumOf } from '@pocketop/client/programs.ts';
import { readable } from '@pocketop/client/rules.ts';
import { shortService } from '@pocketop/client/running.ts';
import { portsText } from '@pocketop/client/used.ts';
import type { Process, Service } from '@pocketop/protocol';
import { Link, useParams } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { ProgramMark } from '../parts.tsx';
import { DetailHead } from '../parts/detail.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { Section } from '../parts/page.tsx';
import { Facts, LinkItem } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, NotAllowed, Nothing, useMay, Waiting } from '../parts/states.tsx';
import { useAsk, useWatch } from '../use.ts';
import { notRestarted } from './end.ts';
import { LogRow } from './log-row.tsx';
import { STATE_WORDS } from './services.tsx';
import { AlertMe, Last30Days, LastMinute, Tree, useLinks, useSettled } from './shared.tsx';
import './running.css';

/** How many lines of the log stand here. */
const LINES = 8;

/** What runs in a container belongs to it, and not to the service of the engine. */
const belongs = (name: string) => (process: Process) => process.service === name && process.container === null;

export default function ServicePage() {
  const { name = '' } = useParams({ strict: false });
  return <One key={name} name={name} />;
}

function One({ name }: { name: string }) {
  const { state, online } = useScreen();
  useWatch({ services: true, processes: true, ports: true });
  const settled = useSettled(online);
  const service = state.live.services.find((one) => one.name === name);
  if (service) return <Known service={service} />;
  return (
    <>
      <DetailHead title={clean(shortService(name))} />
      {!online ? (
        <Nothing>Shows when the machine is back.</Nothing>
      ) : settled ? (
        <Nothing>{state.live.services.length ? 'This service is not there any more.' : 'This machine shows no services.'}</Nothing>
      ) : (
        <Waiting />
      )}
    </>
  );
}

function Known({ service }: { service: Service }) {
  const { machine, connection, state, online, now } = useScreen();
  const { name } = service;
  const links = useLinks();
  const may = useMay('services');
  const short = clean(shortService(name));
  const failed = service.state === 'failed';
  const runs = service.state === 'running' || service.state === 'changing';
  const members = state.live.processes.filter(belongs(name));
  const use = sumOf(members);
  const cpu = coresParts(use.cpu);
  const memory = sizeParts(service.memory ?? use.memory);
  const pids = new Set(members.map(({ pid }) => pid));
  const ports = portsText(
    state.live.ports.filter((port) => port.pid !== null && pids.has(port.pid)),
    clean(machine.name),
  );
  const main = state.live.processes.find((one) => one.pid === service.pid);

  const restart = () =>
    askFirst({
      title: `Restart ${short}?`,
      text: `On ${clean(machine.name)}. It is not available until it is up again.`,
      action: 'Restart',
      working: 'Restarting…',
      done: `${short} was restarted`,
      run: async () => {
        try {
          await connection.act({ type: 'restartService', name });
        } catch (error) {
          const why = error instanceof Error ? error.message : String(error);
          const system = (await connection.status().catch(() => null))?.system ?? '';
          throw new Error(notRestarted(why, name, system, error instanceof MachineSaid, clean(machine.name)));
        }
      },
    });

  return (
    <>
      <DetailHead
        title={short}
        second={cleanText(service.description, 200) || undefined}
        mark={<ProgramMark name={shortService(name)} inside={name} kind="service" />}
        actions={
          may ? (
            <button className={failed ? 'button primary' : 'button'} disabled={!online} onClick={restart}>
              Restart
            </button>
          ) : undefined
        }
      />
      <p className="running-state">
        <span className={failed ? 'running-bad' : undefined}>{STATE_WORDS[service.state]}</span>
        {service.since === null ? null : <span className="quiet">{since(service.since, now)}</span>}
      </p>
      {runs ? (
        <>
          <div className="running-figures">
            <Figures
              figures={[
                { name: 'CPU', value: cpu.number, unit: cpu.unit },
                { name: 'Memory', value: memory.number, unit: memory.unit },
              ]}
            />
          </div>
          <LastMinute name={short} of={(live) => live.processes.filter(belongs(name))} />
          {members.length ? (
            <Section title="Processes" aside={<span className="quiet">{plural(members.length, 'process', 'processes')}</span>}>
              <Tree processes={members} first={5} />
            </Section>
          ) : null}
        </>
      ) : null}

      <Log name={name} />

      <Section title="This service">
        <Facts
          rows={[
            [
              'Main process',
              main && (
                <Link className="running-link" {...links.process(main)}>
                  {clean(main.name)} {main.pid}
                </Link>
              ),
            ],
            [
              'Open ports',
              ports === 'None' ? (
                ports
              ) : (
                <Link className="running-link" to="/machines/$id/running/ports" params={{ id: machine.id }}>
                  {ports}
                </Link>
              ),
            ],
            ['Starts with the system', service.enabled === null ? null : service.enabled ? 'Yes' : 'No'],
            ['Restarted by itself', service.restarts === null ? null : plural(service.restarts, 'time')],
          ]}
        />
      </Section>

      <AlertMe wishes={aboutService(name)} />
      <Last30Days kind="service" name={name} state={runs ? 'running' : failed ? 'failed' : 'stopped'} />
      {may ? null : <NotAllowed right="services" />}
    </>
  );
}

/** Its last lines, and the way to all of them. */
function Log({ name }: { name: string }) {
  const { machine, connection, state } = useScreen();
  const may = useMay('logs');
  const knows = !state.tooOldFor.includes('logs');
  const lines = useAsk(
    `log ${name} ${may} ${knows}`,
    async () => {
      if (!may || !knows) return [];
      const { query, keeps } = asked({ source: name, severity: null, search: null });
      // A program that is not a unit is searched for by its name, and picked from what is found.
      const found = await connection.logs({ ...query, limit: query.service ? LINES : 200 });
      return found.filter(keeps).slice(-LINES);
    },
    { every: 10_000 },
  );
  if (!knows) return null;
  const all = { to: '/machines/$id/logs', params: { id: machine.id }, search: { service: name } } as const;
  if (!may) {
    return (
      <Section title="Log">
        <ul className="items">
          <li>
            <LinkItem {...all} icon="lock" name="Log" second="This browser may not read it" />
          </li>
        </ul>
      </Section>
    );
  }
  return (
    <Section
      title="Log"
      aside={
        <Link className="running-link" {...all}>
          All lines
        </Link>
      }
    >
      <Answer of={{ ...lines, failed: lines.failed && readable(lines.failed) }} rows={3}>
        {(found) =>
          found.length ? (
            <div className="running-tail">
              {found.map((line, i) => (
                <LogRow key={`${line.time} ${i}`} line={line} />
              ))}
            </div>
          ) : (
            <Nothing>It wrote nothing that is still kept.</Nothing>
          )
        }
      </Answer>
    </Section>
  );
}
