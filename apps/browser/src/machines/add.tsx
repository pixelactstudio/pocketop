// Adding another machine: the command to run there, and the link that it shows.
import { clean } from '@pocketop/client/check.ts';
import { parsePairingLink, splitHost } from '@pocketop/client/link.ts';
import { Link } from '@tanstack/react-router';
import { type FormEvent, useState } from 'react';

import { useApp } from '../context.ts';
import { Icon, RingWithDot, SystemLine, Words } from '../parts.tsx';
import { Segmented } from '../parts/controls.tsx';
import { SwitchField, TextField } from '../parts/form.tsx';
import { Section } from '../parts/page.tsx';
import { Facts } from '../parts/rows.tsx';
import { Command, NotAllowed } from '../parts/states.tsx';
import type { Machine } from '../session.ts';
import { connectionOf, useMachine, useStatus } from '../use.ts';
import { LINK_COMMAND, troubleOf, troubleSaid } from '../words.ts';
import { Head } from './head.tsx';
import './machines.css';
import { send } from './requests.ts';
import { Rights } from './rights.tsx';
import { addProblem, INSTALL, linkProblem, pairCommand, type Problem, RIGHTS, type System } from './said.ts';

/** What was added, and whether it was in the list before. */
type Added = { machine: Machine; again: boolean };

export default function Add() {
  const { fresh, control } = useApp();
  const [system, setSystem] = useState<System>('Linux');
  const [rights, setRights] = useState<Partial<Record<(typeof RIGHTS)[number]['key'], boolean>>>({});
  const command = pairCommand(rights, system);
  const hasRights = command !== 'pocketop pair';
  const needsControl = hasRights && !control && RIGHTS.some(({ key }) => key !== 'logs' && rights[key]);

  return (
    <div className="machines-wrap">
      <Head title="Add a machine" second="This computer connects to your machines directly. There is no account and no server in between." />
      <div className="sheet machines-add">
        <Section
          title="On the machine, run"
          className="machines-run"
          aside={
            <Segmented label="System of the machine" options={{ Linux: 'Linux', Windows: 'Windows', macOS: 'macOS' }} value={system} onChange={setSystem} />
          }
        >
          <Command text={command} />
          <p className="quiet">
            It asks how this computer reaches the machine{hasRights ? '' : ' and what this browser may do there'}. Then it shows a QR code and
            a link. The link works once, for five minutes. Copy all of it.
          </p>
          <fieldset className="machines-rights">
            <legend>What may this browser do there, besides looking?</legend>
            {RIGHTS.map(({ key, name, hint }) => (
              <SwitchField
                key={key}
                label={name}
                hint={hint}
                checked={!!rights[key]}
                onChange={(on) => setRights((before) => ({ ...before, [key]: on }))}
              />
            ))}
          </fieldset>
          {hasRights ? (
            <p className="quiet">
              {system === 'Windows' ? (
                'Only an administrator can give rights: open the terminal as administrator.'
              ) : (
                <Words text="Only an administrator can give rights, so the command starts with `sudo`." />
              )}
              {needsControl ? (
                <>
                  {' '}
                  <Words text={`This sign-in may not change anything. To use these rights in this page, open a link from \`${LINK_COMMAND} --control\`.`} />
                </>
              ) : null}
            </p>
          ) : null}
        </Section>

        <Section title="Paste the link" className="machines-paste">
          {fresh ? <Paste /> : <NotAllowed right="machines" />}
        </Section>

        <Section title="Not installed yet?" className="machines-install">
          <Command text={INSTALL[system]} />
          <p className="quiet">
            <Words text="It downloads the latest release, compares its checksum and installs it. Then run `pocketop pair` there." />
          </p>
        </Section>
      </div>
    </div>
  );
}

function Paste() {
  const { machines, reload } = useApp();
  const [text, setText] = useState('');
  const [isBusy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [known, setKnown] = useState<Machine | null>(null);
  const [added, setAdded] = useState<Added | null>(null);

  const parsed = parsePairingLink(text);
  const link = typeof parsed === 'string' ? null : parsed;
  const addresses = link?.hosts.map((host) => splitHost(host)!.host).join(', ') ?? '';

  async function add(event: FormEvent) {
    event.preventDefault();
    if (!link || isBusy) return;
    setBusy(true);
    setProblem(null);
    setKnown(null);
    const { error, body } = await send('POST', '/api/machines', { link: text.trim() });
    if (!error) {
      const machine = body as Machine;
      // One that was paired again has a new key, and a connection with the old one.
      const connection = connectionOf(machine.id);
      connection.stop();
      connection.start();
      await reload();
      setText('');
      setAdded({ machine, again: machines.some(({ id }) => id === machine.id) });
    } else if (error === 'known') {
      setKnown((body as { machine: Machine }).machine);
    } else {
      // With the port, which a firewall is told about.
      setProblem(addProblem(error, link.name, link.hosts.join(', ')));
      // The server started again, and this sign-in may only look now.
      if (error === 'old') await reload();
    }
    setBusy(false);
  }

  if (added) return <Arrived {...added} onMore={() => setAdded(null)} />;
  return (
    <>
      <form className="form" onSubmit={add} noValidate>
        <TextField
          label="Pairing link"
          value={text}
          onChange={(next) => {
            setText(next);
            setProblem(null);
            setKnown(null);
          }}
          placeholder="pocketop://pair?…"
          hint="It stands below the QR code in the terminal."
          error={text.trim() ? linkProblem(text) : null}
        />
        {link ? (
          <Facts
            rows={[
              ['Name', link.name],
              [link.hosts.length > 1 ? 'Addresses' : 'Address', addresses],
            ]}
          />
        ) : null}
        <button className="button primary" disabled={!link} aria-disabled={isBusy}>
          {isBusy ? 'Pairing…' : 'Add the machine'}
        </button>
      </form>
      {problem ? (
        <div className={`machines-problem ${problem.isDanger ? 'danger' : ''}`} role="alert">
          <h3>
            {problem.isDanger ? <Icon name="critical" /> : null}
            {problem.title}
          </h3>
          <p>
            <Words text={problem.help} />
          </p>
          {problem.commands?.map((one) => <Command key={one} text={one} />)}
        </div>
      ) : null}
      {known ? (
        <div className="machines-problem" role="alert">
          <h3>This link is from this computer itself</h3>
          <p>It is in the list already, as {clean(known.name)}.</p>
          <Link to="/machines/$id" params={{ id: known.id }} className="button">
            Open {clean(known.name)}
          </Link>
        </div>
      ) : null}
    </>
  );
}

/** The machine that was just paired, with what this browser may do on it. */
function Arrived({ machine, again, onMore }: Added & { onMore: () => void }) {
  const { connection, state } = useMachine(machine.id, { cpu: true });
  const online = state.status === 'online';
  const status = useStatus(connection, online);
  const trouble = troubleOf(state);
  const name = clean(machine.name);
  return (
    <div className="machines-arrived">
      <div className="machines-who">
        <RingWithDot value={online && state.live.cpu ? state.live.cpu.usage : null} big />
        <div>
          <h3>{name}</h3>
          {status ? <SystemLine system={clean(status.system)} kernel={status.kernel && clean(status.kernel)} /> : null}
        </div>
      </div>
      <p role="status">{again ? `${name} was here already and is paired again. It keeps its name.` : `${name} is added.`}</p>
      {online ? (
        <>
          <h3 className="machines-may">What this browser may do there</h3>
          <Rights permissions={state.permissions} name={name} />
        </>
      ) : (
        <p className="quiet">
          {trouble === 'connecting' || !trouble ? 'Connecting…' : <Words text={troubleSaid(trouble, name).title} />}
        </p>
      )}
      <div className="actions">
        <Link to="/machines/$id" params={{ id: machine.id }} className="button primary">
          Open {name}
        </Link>
        <button className="button" onClick={onMore}>
          Add another
        </button>
      </div>
    </div>
  );
}
