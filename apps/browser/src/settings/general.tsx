// The first page of the tab Settings: the machine's name here, how it is reached, whether it sends
// usage data, what this browser may do there, and removing it. It works without any value of the
// machine too. What is wrong with the connection is said by the frame, not here.
import { asAdministrator, deviceWord, telemetryWords, UPDATE } from '@pocketop/client/admin.ts';
import { clean } from '@pocketop/client/check.ts';
import { when } from '@pocketop/client/format.ts';
import { useNavigate } from '@tanstack/react-router';
import { type FormEvent, useContext, useState } from 'react';

import { said } from '../alerts/data.ts';
import { forget } from '../connections.ts';
import { useApp, useScreen } from '../context.ts';
import { RemovedContext } from '../machines/removed.tsx';
import { send } from '../machines/requests.ts';
import { Rights } from '../machines/rights.tsx';
import { addProblem } from '../machines/said.ts';
import { Words } from '../parts.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { SwitchField, TextField } from '../parts/form.tsx';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Answer, Command, Nothing, useMay } from '../parts/states.tsx';
import { say } from '../parts/toast.tsx';
import { isByAccount, isByPerson, MORE_RIGHTS, type Machine } from '../session.ts';
import { useAsk, useStatus } from '../use.ts';
import { waysTo } from '../ways.ts';
import { type Trouble, troubleOf } from '../words.ts';
import '../machines/machines.css';
import { SettingsNav } from './nav.tsx';

/** Why the rights are not known, where "it does not answer yet" is not the reason. */
const NO_RIGHTS: Partial<Record<Trouble, string>> = {
  revoked: 'Nothing, until you add it again.',
  certificate: 'Not known. Nothing is asked of it while its certificate is another.',
  version: 'Shows after the update.',
};

const BOTH = [
  ['usage', 'Usage data'],
  ['crashes', 'Crash reports'],
] as const;

export default function General() {
  const { machine, connection, state, online } = useScreen();
  const { computer } = useApp();
  const status = useStatus(connection, online);
  const trouble = troubleOf(state);
  const isThis = machine.id === 'this';
  const byAccount = isByAccount(machine, state.device);
  const byPerson = isByPerson(machine, state.device);
  const name = clean(machine.name);
  const ssh = machine.ssh && clean(machine.ssh);
  // How the machine lists this browser: by its ID, and until it was reached once, by its name. Over
  // SSH the ID is not one of the machine.
  const who = deviceWord(state.device === 'ssh' ? '' : state.device, `${clean(computer).slice(0, 55)}, browser`);
  const system = status?.system ?? '';
  const isOld = trouble === 'version' || (online && state.tooOldFor.length > 0);
  const update = status ? [system.startsWith('Windows') ? UPDATE.windows : UPDATE.unix] : [UPDATE.unix, UPDATE.windows];

  return (
    <div className="sheet page">
      <SettingsNav at="general" />
      {isOld ? (
        <div className="machines-notice" role="alert">
          <h2>{trouble === 'version' ? 'How to update' : `Update Pocketop on ${name}`}</h2>
          <p>
            {trouble === 'version'
              ? `Run the command that installed it once more, on ${name} and on this computer.`
              : `${name} has an older version, so some pages of it show nothing. Run the command that installed it once more there.`}{' '}
            Config, history and paired devices stay.
          </p>
          {update.map((command) => (
            <Command key={command} text={command} />
          ))}
        </div>
      ) : null}
      <div className="machines-edit">
        <div className="machines-column">
          {isThis ? null : <Rename key={machine.name} machine={machine} />}
          {/* How it is doing is said by the head of the frame. */}
          {isThis ? null : (
            <Section title="Connection">
              <Facts
                rows={waysTo(machine, state).map(({ name, to }) => [
                  name,
                  to.map(({ text, isUsed }) => (
                    <div key={text}>
                      {isUsed ? <b>In use: </b> : null}
                      {text}
                    </div>
                  )),
                ])}
              />
              {machine.hosts?.length && machine.ssh ? (
                <p className="quiet">Its addresses come first. SSH is used while none of them works.</p>
              ) : null}
              {/* Where nothing comes, the frame has "Try again" above. */}
              {online ? (
                <div className="actions">
                  <button
                    className="button"
                    onClick={() => {
                      connection.stop();
                      connection.start();
                    }}
                  >
                    Connect again
                  </button>
                </div>
              ) : null}
            </Section>
          )}
          <Usage />
        </div>

        <div className="machines-column">
          <Section title="What this browser may do">
            {isThis ? (
              <p className="quiet">This page acts with your own rights, never with more than you have in a terminal.</p>
            ) : online ? (
              <Rights permissions={state.permissions} />
            ) : (
              <Nothing>{(trouble && NO_RIGHTS[trouble]) ?? 'Shows when the machine answers.'}</Nothing>
            )}
            {!isThis && byAccount ? <p className="quiet">Over SSH, that is what the account of {ssh} may do there.</p> : null}
            {byPerson ? (
              <p className="quiet">
                <Words text={MORE_RIGHTS} />
              </p>
            ) : null}
            {byAccount || byPerson || trouble === 'revoked' || trouble === 'certificate' ? null : (
              <>
                <p className="quiet">
                  {system.startsWith('Windows')
                    ? `To give rights, open a terminal on ${name} as administrator and run this. It asks which.`
                    : `To give rights, run this on ${name}. It asks which.`}
                </p>
                <Command text={asAdministrator(`pocketop devices allow ${who}`, system).command} />
                <p className="quiet">To take rights away:</p>
                <Command text={asAdministrator(`pocketop devices deny ${who}`, system).command} />
              </>
            )}
          </Section>
          {isThis ? (
            <Hide />
          ) : (
            // Over SSH alone, the machine holds no key of this browser.
            <Remove machine={machine} who={who} isKept={!!machine.hosts?.length && !machine.joined && trouble !== 'revoked'} />
          )}
        </div>
      </div>
    </div>
  );
}

/** This computer is not removed, only left out of the list. */
function Hide() {
  const { reload } = useApp();
  const navigate = useNavigate();
  const [isBusy, setBusy] = useState(false);

  async function hide() {
    if (isBusy) return;
    setBusy(true);
    const { error } = await send('DELETE', '/api/machines/this');
    setBusy(false);
    if (error) return say('This computer was not hidden. Try again.');
    await navigate({ to: '/' });
    await reload();
    say('This computer is hidden. Add it again under Add a machine.');
  }

  return (
    <Section title="Hide">
      <p>This page can leave this computer out of its list. You can add it again under Add a machine.</p>
      <div className="actions">
        <button className="button" aria-disabled={isBusy} onClick={() => void hide()}>
          Hide from this page
        </button>
      </div>
    </Section>
  );
}

/** Whether it sends usage data and crash reports. */
function Usage() {
  const { machine, connection, state, online, now } = useScreen();
  const name = clean(machine.name);
  const knows = !state.tooOldFor.includes('telemetry');
  const telemetry = useAsk('telemetry', () => (knows ? connection.telemetry() : Promise.resolve(null)), { every: 60_000 });
  const status = useStatus(connection, online);
  const windows = status?.system.startsWith('Windows') ? ' in a terminal as administrator' : '';
  const may = useMay('settings');
  const turn = (which: 'usage' | 'crashes', on: boolean) => {
    connection
      .act({ type: 'setTelemetry', [which]: on })
      .catch((error: unknown) => say(`${name} did not accept it: ${said(error)}`))
      .finally(telemetry.reload);
  };
  return (
    <Section title="Usage data">
      {!knows ? (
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
                {may
                  ? BOTH.map(([which, label]) => (
                      <SwitchField
                        key={which}
                        label={label}
                        hint={!sent[which] && sent.inFile.includes(which) ? 'Off in the config file' : undefined}
                        checked={sent[which]}
                        disabled={!online || (!sent[which] && sent.inFile.includes(which))}
                        onChange={(on) => turn(which, on)}
                      />
                    ))
                  : null}
                <Facts
                  rows={[
                    ...(may ? [] : BOTH.map(([which, label]): [string, string] => [label, word(sent[which], which)])),
                    sent.lastSent !== null && ['Last sent', when(sent.lastSent, now)],
                  ]}
                />
                {sent.inFile.length > 0 ? (
                  <p className="quiet">What is off in the config file can only be turned on there, on {name}.</p>
                ) : may ? null : (
                  <p className="quiet">
                    To turn it {isOn ? 'off' : 'on'}, run this on {name}
                    {windows}:
                  </p>
                )}
                {!may && (isOn || sent.inFile.length === 0) ? <Command text={`pocketop telemetry ${isOn ? 'off' : 'on'}`} /> : null}
              </>
            );
          }}
        </Answer>
      )}
    </Section>
  );
}

/** Why a change did not work, as a sentence. */
const whyNot = (error: string, name: string) =>
  error === 'name' ? 'Type a name' : error === 'unknown' ? 'This machine is not here any more' : addProblem(error, name, '').title;

function Rename({ machine }: { machine: Machine }) {
  const { reload } = useApp();
  const [name, setName] = useState(machine.name);
  const [problem, setProblem] = useState<string | null>(null);
  const [isBusy, setBusy] = useState(false);

  async function save(event: FormEvent) {
    event.preventDefault();
    if (isBusy) return;
    if (!name.trim()) return setProblem('Type a name');
    setBusy(true);
    const { error } = await send('PATCH', `/api/machines/${machine.id}`, { name });
    if (!error) say('Saved');
    else setProblem(whyNot(error, machine.name));
    await reload();
    setBusy(false);
  }

  return (
    <Section title="Name">
      <form className="form" onSubmit={save} noValidate>
        <TextField
          label="Name"
          value={name}
          maxLength={64}
          onChange={(next) => {
            setName(next);
            setProblem(null);
          }}
          error={problem}
          hint="Only this page uses the name. The machine keeps its own."
        />
        <button className="button" disabled={name === machine.name} aria-disabled={isBusy}>
          {isBusy ? 'Saving…' : 'Save'}
        </button>
      </form>
    </Section>
  );
}

function Remove({
  machine,
  who,
  isKept,
}: {
  machine: Machine;
  who: string;
  /** The machine holds a key of this browser, which only a command there takes away. */
  isKept: boolean;
}) {
  const { reload } = useApp();
  const onRemoved = useContext(RemovedContext);
  const name = clean(machine.name);
  const command = `pocketop devices revoke ${who}`;

  async function remove() {
    const { error } = await send('DELETE', `/api/machines/${machine.id}`);
    // One that another tab removed is gone as well.
    if (error && error !== 'unknown') {
      await reload();
      throw new Error(whyNot(error, name));
    }
    onRemoved({ id: machine.id, name, who: isKept ? who : null });
    await reload();
    forget(machine.id);
  }

  return (
    <Section title="Remove">
      {!isKept ? (
        <p className="quiet">
          {machine.hosts?.length && !machine.joined
            ? `Removing forgets ${name} and the key for it on this computer. ${name} refuses that key already.`
            : `Removing forgets ${name} on this computer. Nothing changes on ${name}.`}
        </p>
      ) : (
        <>
          <p className="quiet">
            Removing forgets {name} and the key for it on this computer. It does not take the access away on {name}: that still lets
            this key in until you run there:
          </p>
          <Command text={command} />
          <p className="quiet">
            <Words text="`pocketop devices` lists the devices that may connect." />
          </p>
        </>
      )}
      <div className="actions">
        <button
          className="button danger"
          onClick={() =>
            askFirst({
              title: `Remove ${name}?`,
              text: !isKept ? (
                `This page forgets ${name}.`
              ) : (
                <>
                  This page forgets {name} and the key for it. {name} is not changed and still lets this key in, until you run{' '}
                  <code>{command}</code> there.
                </>
              ),
              action: 'Remove',
              working: 'Removing…',
              danger: true,
              run: remove,
            })
          }
        >
          Remove this machine
        </button>
      </div>
    </Section>
  );
}
