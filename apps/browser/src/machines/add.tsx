// Adding another machine: one that was found, one over SSH, or with the link that a command on the
// machine shows.
import { clean } from '@pocketop/client/check.ts';
import { plural } from '@pocketop/client/format.ts';
import type { IconName } from '@pocketop/client/icons.ts';
import { pairingLink, parsePairingLinks, splitHost } from '@pocketop/client/link.ts';
import type { Permissions } from '@pocketop/protocol';
import { Link, useNavigate } from '@tanstack/react-router';
import { type FormEvent, useEffect, useRef, useState } from 'react';

import { forget } from '../connections.ts';
import { useApp } from '../context.ts';
import { Icon, RingWithDot, SystemLine, Words } from '../parts.tsx';
import { Segmented } from '../parts/controls.tsx';
import { SwitchField, TextField } from '../parts/form.tsx';
import { Section } from '../parts/page.tsx';
import { Facts, Item } from '../parts/rows.tsx';
import { Command } from '../parts/states.tsx';
import { isByAccount, type Machine } from '../session.ts';
import { connectionOf, useAnswer, useMachine, useStatus } from '../use.ts';
import { troubleOf, troubleSaid } from '../words.ts';
import { Head } from './head.tsx';
import './machines.css';
import { Question, SshSaid } from './question.tsx';
import { type Found, found, send } from './requests.ts';
import { Rights } from './rights.tsx';
import { addProblem, INSTALL, linkProblem, pairCommand, type Problem, RIGHTS, type System } from './said.ts';

/**
 * What was added, and whether it was in the list before. One over SSH is `waiting` until Pocketop
 * answers there, and in no list.
 */
type Added = { machine: Machine & { waiting?: boolean }; again: boolean };
/** One machine to add: what the server is asked, and how to name it when that does not work. */
type Target = { key: string; name: string; hosts: string; body: object };
type NotAdded = { known: Machine } | { error: string; problem: Problem };
type Outcome = Added | NotAdded;
type Batch = { targets: Target[]; outcomes: Outcome[] };

function usePost() {
  const { machines, reload } = useApp();
  return async ({ name, hosts, body }: Target): Promise<Outcome> => {
    const answer = await send('POST', '/api/machines', body);
    if (answer.error === 'known') return { known: (answer.body as { machine: Machine }).machine };
    // With the port, which a firewall is told about.
    if (answer.error) return { error: answer.error, problem: addProblem(answer.error, name, hosts) };
    const machine = answer.body as Machine;
    // One that was paired again has a new key, and a connection with the old one.
    const connection = connectionOf(machine.id);
    connection.stop();
    connection.start();
    await reload();
    return { machine, again: machines.some(({ id }) => id === machine.id) };
  };
}

/** Adds one at a time, and keeps why the last one was not added. */
function useOne(onAdded: (added: Added) => void) {
  const post = usePost();
  const [busy, setBusy] = useState<string | null>(null);
  const [failed, setFailed] = useState<{ key: string; why: NotAdded } | null>(null);
  async function run(target: Target) {
    if (busy !== null) return;
    setBusy(target.key);
    setFailed(null);
    const outcome = await post(target);
    setBusy(null);
    if ('machine' in outcome) onAdded(outcome);
    else setFailed({ key: target.key, why: outcome });
  }
  return { busy, failed, run, clear: () => setFailed(null) };
}

export default function Add() {
  const post = usePost();
  const [arrived, setArrived] = useState<Added | null>(null);
  const [batch, setBatch] = useState<Batch | null>(null);

  /** One after the other: each needs a moment, and every one is told how it went. */
  async function addAll(targets: Target[]) {
    const outcomes: Outcome[] = [];
    setBatch({ targets, outcomes });
    for (const target of targets) {
      outcomes.push(await post(target));
      setBatch({ targets, outcomes: [...outcomes] });
    }
  }
  const more = () => {
    setArrived(null);
    setBatch(null);
  };

  return (
    <div className="machines-wrap">
      <Head
        title="Add a machine"
        second="This computer connects to your machines directly. There is no account and no server in between."
        actions={
          <Link to="/share" className="button">
            <Icon name="scan" size={18} />
            Show on another device
          </Link>
        }
      />
      {batch ? (
        <Several {...batch} onMore={more} />
      ) : arrived ? (
        <Arrived {...arrived} onMore={more} />
      ) : (
        <Ways onAdded={setArrived} addAll={addAll} />
      )}
    </div>
  );
}

type Ways = { onAdded: (added: Added) => void; addAll: (targets: Target[]) => void };

function Ways({ onAdded, addAll }: Ways) {
  const { machines } = useApp();
  // Asked again when the list changes: what is in it now is not found any more.
  const looked = useAnswer('found', true, found, 0, undefined, machines.length);
  const list = looked.data;
  const isLooking = !list && !looked.failed;
  const hasFound = !!list && (list.this || list.tailscale.length > 0 || list.ssh.length > 0);
  // Folded while there is a shorter way, unless the user says otherwise.
  const [chosen, setChosen] = useState<boolean | null>(null);
  const isLinkOpen = chosen ?? (!isLooking && !hasFound);
  const [system, setSystem] = useState<System>('Linux');
  const systems = (
    <Segmented label="System of the machine" options={{ Linux: 'Linux', Windows: 'Windows', macOS: 'macOS' }} value={system} onChange={setSystem} />
  );

  return (
    <div className="sheet machines-add">
      <div className="machines-column">
        {isLooking ? (
          <p className="machines-looking" role="status">
            Looking for machines in Tailscale and your SSH config…
          </p>
        ) : hasFound ? (
          <FoundMachines list={list!} onAdded={onAdded} addAll={addAll} />
        ) : (
          <p className="machines-looking">Nothing was found in Tailscale or your SSH config.</p>
        )}
        {isLooking ? null : (
          <p className="quiet">Machine missing? Pocketop has to be installed there, with access for devices turned on.</p>
        )}
        <Section title="Over SSH">
          <Ssh onAdded={onAdded} />
        </Section>
      </div>
      <div className="machines-column">
        <details className="machines-fold" open={isLinkOpen} onToggle={(event) => setChosen(event.currentTarget.open)}>
          <summary>
            <span className="words">
              <h2>With a link</h2>
              <span>Run a command on the machine and paste what it shows.</span>
            </span>
            <Icon name="next" />
          </summary>
          <WithLink system={system} systems={systems} onAdded={onAdded} addAll={addAll} />
        </details>
        <Section title="Not installed yet?" aside={isLinkOpen ? undefined : systems}>
          <Command text={INSTALL[system]} />
          <p className="quiet">
            <Words text="It downloads the latest release, compares its checksum and installs it. Then add the machine here." />
          </p>
        </Section>
      </div>
    </div>
  );
}

/** Why a machine was not added, and what to do. */
function Why({ why, isLink = false }: { why: NotAdded; isLink?: boolean }) {
  if ('known' in why) {
    const name = clean(why.known.name);
    return (
      <div className="machines-problem" role="alert">
        <h3>{isLink ? 'This link is from this computer itself' : 'It is here already'}</h3>
        <p>It is in the list, as {name}.</p>
        <Link to="/machines/$id" params={{ id: why.known.id }} className="button">
          Open {name}
        </Link>
      </div>
    );
  }
  const { problem } = why;
  return (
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
  );
}

function FoundMachines({ list, onAdded, addAll }: Ways & { list: Found }) {
  const { computer } = useApp();
  const { busy, failed, run } = useOne(onAdded);

  const entry = (target: Target, icon: IconName, name: string, second?: string) => (
    <li key={target.key}>
      <Item
        icon={icon}
        name={name}
        second={second}
        value={
          <button className="button" aria-label={busy === target.key ? undefined : `Add ${target.key === 'this' ? 'this computer' : name}`} aria-disabled={busy !== null} onClick={() => void run(target)}>
            {busy === target.key ? 'Adding…' : 'Add'}
          </button>
        }
      />
      {failed?.key === target.key ? <Why why={failed.why} /> : null}
    </li>
  );
  const tailnet = list.tailscale.map(({ name, host }) => ({
    key: `tailscale ${host}`,
    name: clean(name),
    hosts: host,
    body: { tailscale: host },
  }));

  return (
    <>
      {list.this ? (
        <Section title="Here">
          <ul className="items">
            {entry({ key: 'this', name: 'This computer', hosts: '', body: { this: true } }, 'laptop', 'This computer', clean(computer))}
          </ul>
        </Section>
      ) : null}
      {tailnet.length > 0 ? (
        <Section
          title="In your Tailscale"
          aside={
            tailnet.length > 1 ? (
              <button className="button primary" onClick={() => addAll(tailnet)}>
                Add all
              </button>
            ) : undefined
          }
        >
          <ul className="items">
            {tailnet.map((target) => entry(target, 'machine', target.name, splitHost(target.hosts)?.host ?? clean(target.hosts)))}
          </ul>
        </Section>
      ) : null}
      {list.ssh.length > 0 ? (
        <Section title="From your SSH config">
          <ul className="items">
            {/* No "Add all": each may ask for a password. */}
            {list.ssh.map(({ name }) => entry({ key: `ssh ${name}`, name: clean(name), hosts: clean(name), body: { ssh: name } }, 'shell', clean(name)))}
          </ul>
        </Section>
      ) : null}
    </>
  );
}

function Ssh({ onAdded }: { onAdded: Ways['onAdded'] }) {
  const [text, setText] = useState('');
  const { busy, failed, run, clear } = useOne(onAdded);
  const destination = text.trim();
  const why = failed?.why;
  const isUnusable = !!why && 'error' in why && why.error === 'destination';

  function add(event: FormEvent) {
    event.preventDefault();
    if (destination) void run({ key: 'ssh', name: destination, hosts: destination, body: { ssh: destination } });
  }

  return (
    <>
      <p>Needs Pocketop installed there. It opens no port, and uses the rights of that account.</p>
      <form className="form" onSubmit={add} noValidate>
        <TextField
          label="Server"
          value={text}
          onChange={(next) => {
            setText(next);
            clear();
          }}
          placeholder="me@server"
          autoCapitalize="none"
          error={isUnusable ? why.problem.help.replaceAll('`', '') : null}
        />
        <button className="button" disabled={!destination} aria-disabled={busy !== null}>
          {busy ? 'Adding…' : 'Add'}
        </button>
      </form>
      {why && !isUnusable ? <Why why={why} /> : null}
    </>
  );
}

function WithLink({ system, systems, onAdded, addAll }: Ways & { system: System; systems: React.ReactNode }) {
  // All of them at first: it is one's own machine, and each can be switched off.
  const [rights, setRights] = useState<Partial<Permissions>>(() => Object.fromEntries(RIGHTS.map(({ key }) => [key, true])));
  const command = pairCommand(rights, system);
  const hasRights = command !== 'pocketop pair';

  return (
    <div className="machines-fold-body">
      <div className="section-head">
        <h3>On the machine, run</h3>
        <div className="aside">{systems}</div>
      </div>
      <Command text={command} />
      <p className="quiet">
        It asks how this computer reaches the machine{hasRights ? '' : ' and what this browser may do there'}. Then it shows a QR code and a
        link. The link works once, for five minutes. Copy all of it.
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
        </p>
      ) : null}
      <Paste onAdded={onAdded} addAll={addAll} />
    </div>
  );
}

function Paste({ onAdded, addAll }: Ways) {
  const [text, setText] = useState('');
  const { busy, failed, run, clear } = useOne(onAdded);
  const parsed = parsePairingLinks(text);
  const links = typeof parsed === 'string' ? [] : parsed;
  // Each machine of a link for several is posted as its own.
  const targets = links.map((link) => ({
    key: link.fingerprint,
    name: link.name,
    hosts: link.hosts.join(', '),
    body: { link: pairingLink(link) },
  }));
  const [one] = links;

  function add(event: FormEvent) {
    event.preventDefault();
    if (targets.length > 1) addAll(targets);
    else if (targets[0]) void run(targets[0]);
  }

  return (
    <>
      <form className="form machines-paste" onSubmit={add} noValidate>
        <TextField
          label="Pairing link"
          value={text}
          onChange={(next) => {
            setText(next);
            clear();
          }}
          placeholder="pocketop://pair?…"
          hint="It stands below the QR code in the terminal."
          error={text.trim() ? linkProblem(text) : null}
        />
        {links.length > 1 ? (
          <p role="status">
            <b>{plural(links.length, 'machine')}:</b> {links.map(({ name }) => name).join(', ')}
          </p>
        ) : one ? (
          <Facts
            rows={[
              ['Name', one.name],
              [one.hosts.length > 1 ? 'Addresses' : 'Address', one.hosts.map((host) => splitHost(host)!.host).join(', ')],
            ]}
          />
        ) : null}
        <button className="button primary" disabled={!one} aria-disabled={busy !== null}>
          {busy ? 'Pairing…' : links.length > 1 ? `Add ${plural(links.length, 'machine')}` : 'Add the machine'}
        </button>
      </form>
      {failed ? <Why why={failed.why} isLink /> : null}
    </>
  );
}

/** How it goes, for more than one machine. */
function Several({ targets, outcomes, onMore }: Batch & { onMore: () => void }) {
  const isDone = outcomes.length === targets.length;
  const added = outcomes.filter((outcome) => 'machine' in outcome).length;
  return (
    <div className="sheet machines-one">
      <h2 role="status">
        {isDone ? `${added} of ${plural(targets.length, 'machine')} added` : `Adding ${outcomes.length + 1} of ${targets.length}…`}
      </h2>
      <ul className="items machines-several">
        {targets.map(({ key, name }, i) => {
          const outcome = outcomes[i];
          const machine = outcome && 'machine' in outcome ? outcome.machine : null;
          return (
            <li key={key}>
              <Item
                icon={machine ? 'done' : outcome ? 'warning' : 'machine'}
                name={name}
                second={machine ? 'Added' : outcome ? 'Not added' : i === outcomes.length ? 'Adding…' : 'Waiting'}
                value={
                  machine ? (
                    <Link to="/machines/$id" params={{ id: machine.id }} className="button" aria-label={`Open ${name}`}>
                      Open
                    </Link>
                  ) : undefined
                }
              />
              {outcome && !('machine' in outcome) ? <Why why={outcome} /> : null}
            </li>
          );
        })}
      </ul>
      {isDone ? (
        <div className="actions">
          <Link to="/" className="button primary">
            All machines
          </Link>
          <button className="button" onClick={onMore}>
            Add more
          </button>
        </div>
      ) : null}
    </div>
  );
}

/** The machine that was just added, with what this browser may do on it. Over SSH, what SSH asks first. */
function Arrived({ machine, again, onMore }: Added & { onMore: () => void }) {
  const { connection, state } = useMachine(machine.id, { cpu: true });
  const online = state.status === 'online';
  const status = useStatus(connection, online);
  const trouble = troubleOf(state);
  const name = clean(machine.name);
  const said = trouble && trouble !== 'connecting' ? troubleSaid(trouble, name) : null;
  const navigate = useNavigate();
  const { reload } = useApp();
  const isAdded = useRef(!machine.waiting);
  if (online) isAdded.current = true;
  useEffect(() => {
    if (online && machine.waiting) void reload();
  }, [online]);
  // Whoever leaves before it answered does not get it added later. With a timer, as `StrictMode`
  // runs this once while the screen stays.
  const leaving = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => {
    clearTimeout(leaving.current);
    return () => {
      leaving.current = setTimeout(() => isAdded.current || forget(machine.id));
    };
  }, []);
  // It turned out to be one of the list, so that one is shown.
  useEffect(() => {
    if (state.moved) void navigate({ to: '/machines/$id', params: { id: state.moved }, replace: true });
  }, [state.moved]);

  return (
    <div className="sheet machines-one">
      <div className="machines-arrived">
        <div className="machines-who">
          <RingWithDot value={online && state.live.cpu ? state.live.cpu.usage : null} big />
          <div>
            <h2>{name}</h2>
            {status ? <SystemLine system={clean(status.system)} kernel={status.kernel && clean(status.kernel)} /> : null}
          </div>
        </div>
        <p role="status">
          {again
            ? `${name} was here already, so it stays one machine and keeps its name.`
            : isAdded.current
              ? `${name} is added.`
              : said && !state.ask
                ? `${name} is not added.`
                : `${name} is added once Pocketop answers there.`}
        </p>
        {state.ask ? (
          <Question ask={state.ask} destination={machine.ssh} />
        ) : online ? (
          <>
            <h3 className="machines-may">What this browser may do there</h3>
            {machine.ssh && isByAccount(machine, state.device) ? (
              <p className="quiet">
                <Words text={`Over SSH, this is what the account of \`${clean(machine.ssh)}\` may do.`} />
              </p>
            ) : null}
            <Rights permissions={state.permissions} />
          </>
        ) : said ? (
          <div className="machines-problem" role="alert">
            <h3>{said.title}</h3>
            <p>
              <Words text={said.help} />
            </p>
            <SshSaid trouble={trouble!} detail={state.detail} destination={machine.ssh} />
            <button className="button" onClick={() => connection.start()}>
              Try again
            </button>
          </div>
        ) : (
          <p className="quiet" role="status">
            Connecting…
          </p>
        )}
        <div className="actions">
          {isAdded.current ? (
            <Link to="/machines/$id" params={{ id: machine.id }} className={state.ask ? 'button' : 'button primary'}>
              Open {name}
            </Link>
          ) : null}
          <button className="button" onClick={onMore}>
            {isAdded.current ? 'Add another' : 'Back'}
          </button>
        </div>
      </div>
    </div>
  );
}
