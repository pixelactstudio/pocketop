// One container: what it uses, its processes, what was recorded, and when it started and stopped.
import { clean, cleanText } from '@pocketop/client/check.ts';
import { coresParts, plural, share, sizeParts, speedParts, type Amount } from '@pocketop/client/format.ts';
import { percent } from '@pocketop/client/live.ts';
import { sumOf, type Measure } from '@pocketop/client/programs.ts';
import { isInFile } from '@pocketop/client/recording.ts';
import { portsText } from '@pocketop/client/used.ts';
import type { Container, Process } from '@pocketop/protocol';
import { Link, useParams } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { ProgramMark } from '../parts.tsx';
import { DetailHead } from '../parts/detail.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, Command, Nothing, useMay, Waiting } from '../parts/states.tsx';
import { useAsk, useWatch } from '../use.ts';
import { Last30Days, LastMinute, SpanChoice, Tree, UseGraphs, usePast, useSettled, useUse } from './shared.tsx';
import './running.css';

const LINE = 'containers = true';

/** The processes name the container, or its short ID while the name is not known. */
const belongs = (name: string, id?: string) => (process: Process) =>
  process.container === name || (id !== undefined && process.container === id);

export default function ContainerPage() {
  const { name = '' } = useParams({ strict: false });
  return <One key={name} name={name} />;
}

function One({ name }: { name: string }) {
  const { state, online } = useScreen();
  useWatch({ containers: true, processes: true, ports: true, cpu: true, memory: true });
  const settled = useSettled(online);
  const container = state.live.containers.find((one) => one.name === name);
  if (container) return <Known container={container} />;
  return (
    <>
      <DetailHead title={clean(name)} />
      {!online ? (
        <Nothing>Shows when the machine is back.</Nothing>
      ) : settled ? (
        <Nothing>This container is not there any more.</Nothing>
      ) : (
        <Waiting />
      )}
    </>
  );
}

function Known({ container }: { container: Container }) {
  const { machine, state } = useScreen();
  const { name, id, running } = container;
  const members = state.live.processes.filter(belongs(name, id));
  const use = sumOf(members);
  // The engine says how much CPU and memory it has, the rest comes from its processes.
  const cpu = container.cpu ?? use.cpu;
  const memory = container.memory ?? use.memory;
  const threads = state.live.cpu?.cores.length ?? 0;
  const total = state.live.memory?.total ?? 0;
  const pids = new Set(members.map(({ pid }) => pid));
  const ports = portsText(
    state.live.ports.filter((port) => port.pid !== null && pids.has(port.pid)),
    clean(machine.name),
  );
  const title = clean(name);
  const figure = (word: string, { number, unit }: Amount) => ({ name: word, value: number, unit });
  const measured = use.downRate !== null || use.upRate !== null;

  return (
    <>
      <DetailHead
        title={title}
        second={cleanText(container.image, 200)}
        mark={<ProgramMark name={name} inside={container.image} kind="container" />}
      />
      <p className="running-state">
        <span>{running ? 'Running' : 'Stopped'}</span>
        <span className={container.status.includes('(unhealthy)') ? 'running-bad' : 'quiet'}>
          {cleanText(container.status, 120)}
        </span>
      </p>
      {running ? (
        <>
          <div className="running-figures">
            <Figures
              figures={[
                figure('CPU', coresParts(cpu)),
                figure('Memory', sizeParts(memory)),
                members.length ? figure('Disk', speedParts(use.readRate + use.writeRate)) : { name: 'Disk', value: '–' },
                measured
                  ? figure('Network', speedParts((use.downRate ?? 0) + (use.upRate ?? 0)))
                  : { name: 'Network', value: '–' },
              ]}
            />
          </div>
          {threads > 0 && total > 0 ? (
            <p className="quiet">
              {share(cpu / threads)} of the CPU, {share(percent(memory, total))} of the memory
            </p>
          ) : null}
          <LastMinute
            name={title}
            of={(live) => live.processes.filter(belongs(name, id))}
            own={(live, measure: Measure) => {
              const found = live.containers.find((one) => one.name === name);
              return measure === 'cpu' ? found?.cpu : measure === 'memory' ? found?.memory : null;
            }}
          />
          {members.length ? (
            <Section title="Processes" aside={<span className="quiet">{plural(members.length, 'process', 'processes')}</span>}>
              <Tree processes={members} first={5} />
            </Section>
          ) : null}
        </>
      ) : null}

      <Section title="This container">
        <Facts
          rows={[
            ['Image', cleanText(container.image, 200)],
            // A published port is held by Docker outside the container, so finding none says nothing.
            ports !== 'None' && [
              'Open ports',
              <Link key="p" className="running-link" to="/machines/$id/running/ports" params={{ id: machine.id }}>
                {ports}
              </Link>,
            ],
            ['ID', clean(id)],
          ]}
        />
      </Section>

      <Records container={container} />
    </>
  );
}

/** What was recorded of it, or why nothing is. */
function Records({ container: { name, running } }: { container: Container }) {
  const { connection, state } = useScreen();
  const past = usePast('Day');
  const use = useUse(past, 'container', name);
  const knows = !state.tooOldFor.includes('recording');
  const recording = useAsk(`recording ${knows}`, async () => (knows ? connection.recording() : null), {
    version: state.edits,
  });
  const found = recording.data;
  const isOff = !!found && !(found.values.containers && found.values.history);

  return (
    <>
      {use.knows ? (
        <Section title="Recorded">
          <SpanChoice past={past} />
          <Answer of={use} height={560}>
            {(data) => <UseGraphs name={clean(name)} use={data} />}
          </Answer>
        </Section>
      ) : null}
      {isOff ? (
        <NotRecorded
          isFixed={isInFile(found, 'containers') || !found.values.history}
          onTurnedOn={recording.reload}
        />
      ) : (
        <Last30Days kind="container" name={name} state={running ? 'running' : 'stopped'} />
      )}
    </>
  );
}

/** `isFixed` when the config file says it, or nothing at all is recorded. */
function NotRecorded({ isFixed, onTurnedOn }: { isFixed: boolean; onTurnedOn: () => void }) {
  const { machine, connection } = useScreen();
  const may = useMay('settings') && !isFixed;
  const why = 'This machine does not record when containers start and stop.';
  const ask = () =>
    askFirst({
      title: `Record containers on ${clean(machine.name)}?`,
      text: 'For this, Pocketop needs access to the socket of Docker or Podman. That amounts to full control of the machine.',
      action: 'Turn on',
      working: 'Turning it on…',
      done: 'Containers are recorded from now on',
      run: async () => {
        // The values of now, so that nothing else changes.
        const { values } = await connection.recording();
        await connection.setRecording(values, { ...values, containers: true });
        onTurnedOn();
      },
    });
  return (
    <Section title="Last 30 days">
      <div className="note">
        <p className="quiet">{may ? why : `${why} To begin, set this in its config file, under [collectors]:`}</p>
        {may ? (
          <button className="button" onClick={ask}>
            Record it from now on
          </button>
        ) : (
          <Command text={LINE} />
        )}
      </div>
    </Section>
  );
}
