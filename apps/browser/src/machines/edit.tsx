// One machine in this page: its name here, what this browser may do there, how it is reached, and
// removing it.
import { asAdministrator, UPDATE } from '@pocketop/client/admin.ts';
import { clean } from '@pocketop/client/check.ts';
import { uptime, when } from '@pocketop/client/format.ts';
import { Link, useParams } from '@tanstack/react-router';
import { type FormEvent, useState } from 'react';

import { useApp } from '../context.ts';
import { forget } from '../connections.ts';
import { NoPage } from '../pages.tsx';
import { Icon, Words } from '../parts.tsx';
import { askFirst } from '../parts/dialog.tsx';
import { TextField } from '../parts/form.tsx';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Command, Nothing, NotAllowed } from '../parts/states.tsx';
import { say } from '../parts/toast.tsx';
import type { Machine } from '../session.ts';
import { useMachine, useNow, useStatus } from '../use.ts';
import { type Trouble, TROUBLE, troubleOf, troubleSaid } from '../words.ts';
import { Head } from './head.tsx';
import './machines.css';
import { send } from './requests.ts';
import { Rights } from './rights.tsx';
import { addProblem } from './said.ts';

const NEEDS = { cpu: true, memory: true, disks: true };

/** Why the rights are not known, where "it does not answer yet" is not the reason. */
const NO_RIGHTS: Partial<Record<Trouble, string>> = {
  revoked: 'Nothing, until you add it again.',
  certificate: 'Not known. Nothing is asked of it while its certificate is another.',
  version: 'Shows after the update.',
};

/** What is left to say about a machine that was removed. `who` is null when it refuses the key. */
type Removed = { id: string; name: string; who: string | null };

export default function Edit() {
  const { id } = useParams({ strict: false });
  const { machines } = useApp();
  const [removed, setRemoved] = useState<Removed | null>(null);
  if (removed && removed.id === id) return <Gone {...removed} />;
  const machine = machines.find((one) => one.id === id);
  if (!machine) return <NoPage title={TROUBLE.unknown.title} />;
  return <Editor key={machine.id} machine={machine} onRemoved={setRemoved} />;
}

function Gone({ name, who }: Removed) {
  return (
    <div className="machines-wrap">
      <Head title={`${name} was removed`} />
      <div className="sheet machines-one" role="status">
        <p>This page has forgotten it.</p>
        {who ? (
          <>
            <p>
              {name} still lets the key of this browser in until you revoke it there. Run on {name}:
            </p>
            <Command text={`pocketop devices revoke ${who}`} />
          </>
        ) : null}
        <Link to="/" className="button">
          Back to the machines
        </Link>
      </div>
    </div>
  );
}

function Editor({ machine, onRemoved }: { machine: Machine; onRemoved: (removed: Removed) => void }) {
  const { machines, fresh } = useApp();
  const { connection, state } = useMachine(machine.id, NEEDS);
  const online = state.status === 'online';
  const status = useStatus(connection, online);
  const trouble = troubleOf(state);
  const now = useNow(10_000);
  const isThis = machine.id === 'this';
  const name = clean(machine.name);
  const { live } = state;
  const said = trouble ? troubleSaid(trouble, isThis ? null : name) : null;
  // How the machine lists this browser: by its ID, and until it was reached once, by its name.
  const who = state.device || `"${clean(machines[0]!.name).slice(0, 55)}, browser"`;
  const system = status?.system ?? '';
  const isOld = trouble === 'version' || (online && state.tooOldFor.length > 0);
  const update = status ? [system.startsWith('Windows') ? UPDATE.windows : UPDATE.unix] : [UPDATE.unix, UPDATE.windows];

  return (
    <div className="machines-wrap">
      <Head
        title={name}
        second={isThis ? 'What this browser may do' : 'Name, rights and removing'}
        back={{ to: '/machines/$id', params: { id: machine.id } }}
        backWords={`Back to ${name}`}
      />
      <div className="sheet machines-edit">
        {trouble === 'certificate' || trouble === 'revoked' || isOld ? (
          <div className={`machines-notice ${trouble === 'certificate' ? 'danger' : ''}`} role="alert">
            {trouble === 'certificate' || trouble === 'revoked' ? (
              <>
                <h2>
                  {trouble === 'certificate' ? <Icon name="critical" /> : null}
                  {said!.title}
                </h2>
                <p>
                  <Words text={said!.help} />
                </p>
                {trouble === 'revoked' ? (
                  <Link to="/add" className="button">
                    Add it again
                  </Link>
                ) : null}
              </>
            ) : (
              <>
                <h2>{trouble === 'version' ? 'Update Pocketop' : `Update Pocketop on ${name}`}</h2>
                <p>
                  {trouble === 'version'
                    ? `${said!.title}. Run the command that installed it once more, on ${name} and on this computer.`
                    : `${name} has an older version, so some pages of it show nothing. Run the command that installed it once more there.`}{' '}
                  Config, history and paired devices stay.
                </p>
                {update.map((command) => (
                  <Command key={command} text={command} />
                ))}
              </>
            )}
          </div>
        ) : null}

        <div className="machines-column">
          {isThis ? null : fresh ? (
            <Rename key={machine.name} machine={machine} />
          ) : (
            <Section title="Name">
              <NotAllowed right="machines" />
            </Section>
          )}
          <Section title="Connection">
            <Facts
              rows={[
                ['State', online && !trouble ? 'Live' : (said?.short ?? 'Connecting')],
                ['Last seen', online && !trouble ? 'Now' : live.time ? when(live.time, now) : 'Not since this page was opened'],
                !!machine.hosts && [machine.hosts.length > 1 ? 'Addresses' : 'Address', machine.hosts.join(', ')],
                ['System', system && `${clean(system)} ${clean(status!.kernel ?? '')}`],
                ['Pocketop', status && clean(status.version)],
                ['Up for', online && !trouble && live.memory ? uptime(live.uptimeSecs) : null],
              ]}
            />
            {/* The other troubles say it above. */}
            {trouble && !['certificate', 'revoked', 'version'].includes(trouble) && said!.help ? (
              <p className="quiet">
                <Words text={said!.help} />
              </p>
            ) : null}
            <div className="actions">
              {online ? (
                <Link to="/machines/$id/about" params={{ id: machine.id }} className="button">
                  About this machine
                </Link>
              ) : trouble && trouble !== 'connecting' ? (
                <button className="button" onClick={() => connection.start()}>
                  Try again
                </button>
              ) : null}
            </div>
          </Section>
        </div>

        <div className="machines-column">
          <Section title="What this browser may do">
            {online ? <Rights permissions={state.permissions} name={isThis ? null : name} /> : <Nothing>{(trouble && NO_RIGHTS[trouble]) ?? 'Shows when the machine answers.'}</Nothing>}
            {isThis ? (
              <p className="quiet">
                <Words text="It changes this computer with your own rights, never with more than you have in a terminal. The link that you signed in with says what it may do: `pocketop web --control` makes one that may change things." />
              </p>
            ) : trouble === 'revoked' || trouble === 'certificate' ? null : (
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
            <Section title="Remove">
              <p className="quiet">This computer is always in the list and cannot be removed.</p>
            </Section>
          ) : (
            <Remove machine={machine} who={who} isRevoked={trouble === 'revoked'} onRemoved={onRemoved} />
          )}
        </div>
      </div>
    </div>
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
  isRevoked,
  onRemoved,
}: {
  machine: Machine;
  who: string;
  /** The machine refuses the key already, so nothing is left to do there. */
  isRevoked: boolean;
  onRemoved: (removed: Removed) => void;
}) {
  const { fresh, reload } = useApp();
  const name = clean(machine.name);
  const command = `pocketop devices revoke ${who}`;

  async function remove() {
    const { error } = await send('DELETE', `/api/machines/${machine.id}`);
    // One that another tab removed is gone as well.
    if (error && error !== 'unknown') {
      await reload();
      throw new Error(whyNot(error, name));
    }
    onRemoved({ id: machine.id, name, who: isRevoked ? null : who });
    await reload();
    forget(machine.id);
  }

  return (
    <Section title="Remove">
      {isRevoked ? (
        <p className="quiet">
          Removing forgets {name} and the key for it on this computer. {name} refuses that key already.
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
      {fresh ? (
        <div className="actions">
          <button
            className="button danger"
            onClick={() =>
              askFirst({
                title: `Remove ${name}?`,
                text: isRevoked ? (
                  `This page forgets ${name} and the key for it.`
                ) : (
                  <>
                    This page forgets {name} and the key for it. {name} is not changed and still lets this key in, until you run{' '}
                    <code className="machines-code">{command}</code> there.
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
      ) : null}
    </Section>
  );
}
