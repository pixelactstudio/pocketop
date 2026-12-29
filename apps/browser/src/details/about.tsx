// About this machine: what cannot be measured there and how to change that, what it is, what
// Pocketop uses, whether it sends usage data, and what this browser may do.
import { DOCKER_ACCESS, telemetryWords, UPDATE } from '@pocketop/client/admin.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import {
  capacity,
  clock,
  dateAndYear,
  offsetName,
  partOf,
  plural,
  share,
  size,
  sizeParts,
  uptime,
  when,
} from '@pocketop/client/format.ts';
import { isLongterm } from '@pocketop/client/kernels.ts';
import { splitHost } from '@pocketop/client/link.ts';
import { batteryWords } from '@pocketop/client/measures.ts';
import { containerProblem, minutesAhead, sizeBytes } from '@pocketop/client/recording.ts';
import { Fragment } from 'react';

import { useScreen } from '../context.ts';
import { Rights } from '../machines/rights.tsx';
import { Words } from '../parts.tsx';
import { Section } from '../parts/page.tsx';
import { Facts, LinkItem } from '../parts/rows.tsx';
import { Figures } from '../parts/stage.tsx';
import { Answer, Command, Nothing } from '../parts/states.tsx';
import { useAsk, useNow, useWatch } from '../use.ts';
import { Detail } from './shared.tsx';

const NEEDS = { cpu: true, memory: true, disks: true, networks: true, gpus: true, batteries: true };

/** A long one of IPv6 breaks after a colon, and is still copied as it is. */
const Address = ({ text }: { text: string }) => (
  <div>
    {text.split(':').map((part, i) => (
      <Fragment key={i}>
        {i ? (
          <>
            :<wbr />
          </>
        ) : null}
        {part}
      </Fragment>
    ))}
  </div>
);

/** What a sentence of the agent says to run. Only of this computer: another machine says what it likes. */
const commandsIn = (text: string) => text.split('`').filter((part, i) => i % 2 && /^(sudo|pocketop) /.test(part));

export default function About() {
  const { machine, connection, state, online } = useScreen();
  useWatch(NEEDS);
  const now = useNow(60_000);
  const { live, tooOldFor, permissions } = state;
  // Again each minute: who is connected changes, and the agent can have started anew.
  const status = useAsk('status', () => connection.status(), { every: 60_000 });
  const knowsRecording = !tooOldFor.includes('recording');
  const recording = useAsk('recording', () => (knowsRecording ? connection.recording() : Promise.resolve(null)), {
    version: state.edits,
  }).data;
  const knowsTelemetry = !tooOldFor.includes('telemetry');
  const telemetry = useAsk('telemetry', () => (knowsTelemetry ? connection.telemetry() : Promise.resolve(null)), {
    every: 60_000,
  });

  const name = clean(machine.name);
  const isThis = machine.id === 'this';
  const found = status.data;
  const system = found ? clean(found.system) : '';
  const kernel = found?.kernel ? clean(found.kernel) : null;
  const ahead = minutesAhead(found?.utcOffset, now);
  const { cpu, memory, disks, networks, gpus, batteries, uptimeSecs, time } = live;
  const addresses = (found?.addresses.length ? found.addresses : (machine.hosts ?? []).map((host) => splitHost(host)?.host ?? host)).map(
    (address) => clean(address),
  );
  // The interfaces that it can be reached over, and those with a cable or a radio.
  const reached = new Set(found?.addresses);
  const interfaces = networks.filter(
    (one) => one.addresses?.length && (one.physical || one.addresses.some((address) => reached.has(address))),
  );
  const problems = found?.problems.map((problem) => cleanText(problem, 500)) ?? [];
  // Only Linux has a socket with a group.
  const hasContainerProblem = !!found && !/^(windows|macos)/i.test(system) && containerProblem(problems) !== null;
  const most = recording && sizeBytes(recording.values.maxSize);
  const recorded =
    found &&
    [
      most ? partOf(found.databaseBytes, most) : size(found.databaseBytes),
      found.oldest !== null && `back to ${dateAndYear(found.oldest)}`,
    ]
      .filter(Boolean)
      .join(', ');
  const windows = system.startsWith('Windows') ? ' in a terminal as administrator' : '';

  const cannot = found ? (
    <Section title="Cannot be measured">
      {problems.length === 0 ? <Nothing>Nothing. Pocketop can read everything on {name}.</Nothing> : null}
      {problems.map((problem, i) => (
        <div className="note" key={`${i} ${problem}`}>
          <p>
            <Words text={problem} />
          </p>
          {isThis
            ? commandsIn(problem).map((command, j) => <Command key={j} text={command} />)
            : null}
        </div>
      ))}
      {hasContainerProblem ? (
        <div className="note">
          <p className="quiet">
            If Pocketop may not open the socket of Docker or Podman, run this for Docker on {name}. It gives Pocketop full control of
            the machine.
          </p>
          <Command text={DOCKER_ACCESS} />
        </div>
      ) : null}
    </Section>
  ) : null;

  return (
    <Detail title="About this machine" second={name}>
      {problems.length > 0 ? cannot : null}
      <div className="details-two">
        <Section title="Machine">
          <Facts
            rows={[
              ['System', system],
              kernel !== null && [
                'Kernel',
                <>
                  {kernel}{' '}
                  {isLongterm(kernel, system) ? (
                    <abbr className="lts" title="long term support">
                      LTS
                    </abbr>
                  ) : null}
                </>,
              ],
              uptimeSecs > 0 && ['Up', `${uptime(uptimeSecs)}, since ${when(time - uptimeSecs * 1000, now)}`],
              ahead !== null &&
                found?.utcOffset != null && ['Time there', `${clock(now + ahead * 60_000)}, ${offsetName(found.utcOffset)}`],
            ]}
          />
        </Section>
        {cpu || memory ? (
          <Section title="Hardware">
            <Facts
              rows={[
                cpu && ['Processor', `${clean(cpu.model)}, ${plural(cpu.cores.length, 'thread')}`],
                memory && ['Memory', capacity(memory.total)],
                memory && ['Swap', memory.swapTotal > 0 ? capacity(memory.swapTotal) : 'None'],
                ...gpus.map(
                  (gpu, i) =>
                    [
                      gpus.length > 1 ? `Graphics card ${i + 1}` : 'Graphics card',
                      [clean(gpu.name), gpu.memoryTotal && capacity(gpu.memoryTotal)].filter(Boolean).join(', '),
                    ] as const,
                ),
                ...batteries.map(
                  (battery, i) =>
                    [
                      batteries.length > 1 ? `Battery ${i + 1}` : 'Battery',
                      `${share(battery.percent)}, ${batteryWords(battery)}`,
                    ] as const,
                ),
              ]}
            />
          </Section>
        ) : null}
        {disks.length > 0 ? (
          <Section title="Disks">
            <Facts
              rows={disks.map(
                (disk) =>
                  [
                    clean(disk.mount),
                    `${capacity(disk.total)}${disk.total > 0 ? `, ${share((disk.used / disk.total) * 100)} used` : ''}`,
                  ] as const,
              )}
            />
          </Section>
        ) : null}
        {interfaces.length > 0 || addresses.length > 0 ? (
          <Section title="Network">
            <Facts
              rows={(interfaces.length > 0
                ? interfaces.map((one) => [clean(one.name), one.addresses!.map((address) => clean(address))] as const)
                : [[addresses.length > 1 ? 'Addresses' : 'Address', addresses] as const]
              ).map(([label, list]) => [label, list.map((address) => <Address key={address} text={address} />)] as const)}
            />
          </Section>
        ) : null}
        <Section title={`Pocketop on ${name}`}>
          <Answer of={status} rows={4}>
            {(agent) => (
              <>
                <Figures
                  figures={[
                    { name: 'CPU', value: agent.cpu.toFixed(1), unit: '% of one core' },
                    { name: 'Memory', value: sizeParts(agent.memory).number, unit: sizeParts(agent.memory).unit },
                  ]}
                />
                <Facts
                  rows={[
                    ['Version', clean(agent.version)],
                    !!agent.update && ['New version', `${clean(agent.update)} is out`],
                    ['Running since', when(agent.started, now)],
                    ['Connected now', String(agent.clients)],
                  ]}
                />
                {agent.update ? (
                  <>
                    <p className="quiet">To update, run this on {name}{windows}. Config, history and paired devices stay.</p>
                    <Command text={system.startsWith('Windows') ? UPDATE.windows : UPDATE.unix} />
                  </>
                ) : null}
              </>
            )}
          </Answer>
          <ul className="items">
            <li>
              <LinkItem
                to="/machines/$id/recording"
                params={{ id: machine.id }}
                icon="history"
                name="What it records"
                second={recorded || undefined}
              />
            </li>
          </ul>
        </Section>
        <Section title="Usage data">
          {!knowsTelemetry ? (
            <p className="quiet">Sends nothing: this version is older.</p>
          ) : (
            <Answer of={telemetry} rows={2}>
              {(sent) => {
                if (!sent) return null;
                const isOn = sent.usage || sent.crashes;
                const word = (on: boolean, which: string) => (on ? 'On' : sent.inFile.includes(which) ? 'Off in the config file' : 'Off');
                return (
                  <>
                    <p>{telemetryWords(sent)}</p>
                    <Facts
                      rows={[
                        ['Usage data', word(sent.usage, 'usage')],
                        ['Crash reports', word(sent.crashes, 'crashes')],
                        sent.lastSent !== null && ['Last sent', when(sent.lastSent, now)],
                      ]}
                    />
                    <p className="quiet">
                      {sent.inFile.length > 0
                        ? `What is off in the config file can only be turned on there, on ${name}.`
                        : `It is turned ${isOn ? 'off' : 'on'} on ${name}${windows}, not from a browser:`}
                    </p>
                    {isOn || sent.inFile.length === 0 ? <Command text={`pocketop telemetry ${isOn ? 'off' : 'on'}`} /> : null}
                  </>
                );
              }}
            </Answer>
          )}
        </Section>
        <Section title="What this browser may do">
          {online ? <Rights permissions={permissions} name={isThis ? null : name} /> : <Nothing>Shows when the machine answers.</Nothing>}
          {!isThis && state.device ? <Facts rows={[['ID of this browser', clean(state.device)]]} /> : null}
          <ul className="items">
            <li>
              <LinkItem to="/machines/$id/edit" params={{ id: machine.id }} icon="settings" name="Name and rights" second="How to change them" />
            </li>
          </ul>
        </Section>
        {problems.length === 0 ? cannot : null}
      </div>
    </Detail>
  );
}
