// Why a connection shows no live values, in the words of this page. `state.problem` has those of
// the phone.
import type { State } from '@pocketop/client/connection.ts';

const isHere = (host: string) => host === '127.0.0.1' || host === 'localhost' || host.endsWith('.localhost');

/**
 * What starts `pocketop web` for a page at `host`. On another device that is Tailscale's way: the
 * plain one only answers on the computer itself.
 */
export const webCommand = (host = '127.0.0.1'): string => (isHere(host) ? 'pocketop web' : 'pocketop web --tailscale on');

/** What gives a link, for a browser that Pocketop does not recognise by itself. */
export const linkCommand = (host?: string): string => `${webCommand(host)} --link`;

/** What to do in a browser at `host` that is not signed in. */
export const signInHelp = (host = '127.0.0.1'): string =>
  isHere(host)
    ? `Run \`${linkCommand(host)}\` on the computer and open the new link.`
    : `Sign this device in to Tailscale with the same account as the computer, then reload. If that does not work, run \`${linkCommand(host)}\` on the computer and open the link.`;

const host = globalThis.location?.hostname;
export const WEB_COMMAND = webCommand(host);
export const LINK_COMMAND = linkCommand(host);
export const SIGN_IN_HELP = signInHelp(host);

export type Trouble =
  | 'connecting'
  | 'stopped'
  | 'failed'
  | 'limit'
  | 'unknown'
  | 'login'
  | 'offline'
  | 'revoked'
  | 'stranger'
  | 'certificate'
  | 'version'
  | 'asking'
  | 'ssh'
  | 'sshLogin'
  | 'sshMissing'
  | 'moved';

/** What the server says in `denied` or the socket, when the page has words for it. */
const REASONS = ['limit', 'unknown', 'login', 'offline', 'revoked', 'stranger', 'certificate', 'version', 'ssh', 'sshLogin', 'sshMissing', 'moved'];

/** Null while the values are live. */
export function troubleOf({ status, tried, ahead, ask }: Pick<State, 'status' | 'tried' | 'ahead'> & Partial<Pick<State, 'ask'>>): Trouble | null {
  // Nothing goes on until the user answers, whatever happened before.
  if (ask) return 'asking';
  // Until the first update after `welcome`, what is on the screen is from the connection before.
  if (status === 'online') return ahead === null ? 'connecting' : null;
  if (status !== 'offline' && status !== 'refused') return 'connecting';
  const reason = tried.at(-1)?.reason;
  if (reason === 'network') return 'stopped';
  return reason !== undefined && REASONS.includes(reason) ? (reason as Trouble) : 'failed';
}

/** `{name}` stands for the machine, see `troubleSaid`. */
export const TROUBLE: Record<Trouble, { short: string; title: string; help: string }> = {
  connecting: { short: 'Connecting', title: 'Connecting', help: '' },
  stopped: {
    short: 'Offline',
    title: 'Pocketop web does not answer',
    help: `Run \`${WEB_COMMAND}\` on the computer again. This page comes back by itself.`,
  },
  failed: {
    short: 'No answer',
    title: 'Pocketop could not open {name}',
    help: 'Look at the terminal where `pocketop web` runs. Then try again.',
  },
  limit: {
    short: 'Too many pages',
    title: 'Too many pages are open',
    help: 'Close other Pocketop tabs. This page tries again in a minute.',
  },
  unknown: { short: 'Unknown', title: 'There is no machine with this name', help: '' },
  login: { short: 'Signed out', title: 'You are signed out', help: SIGN_IN_HELP },
  offline: {
    short: 'Offline',
    title: '{name} does not answer',
    help: 'Check that it is on, that Pocketop runs on it, and that this computer reaches it, for example over Tailscale. This page tries again by itself.',
  },
  revoked: {
    short: 'Not paired',
    title: '{name} does not know this browser any more',
    help: 'Run `pocketop pair` on it and add it again.',
  },
  stranger: {
    short: 'Not let in',
    title: '{name} does not let this computer in any more',
    help: 'Run `pocketop devices trust` on it to let your own devices look again, or pair with it.',
  },
  certificate: {
    short: 'Other certificate',
    title: 'Something else answers for {name}',
    help: 'Its certificate is not the one from pairing, so nothing was sent to it and nothing from it is shown. This happens when Pocketop was installed on the machine again. It also happens when another computer answers at that address, by mistake or to pass for it. If you did not install it again, find out why before you go on. If you did, remove the machine here and add it again.',
  },
  version: {
    short: 'Update needed',
    title: '{name} and this page do not speak the same version',
    help: 'Update Pocketop on both computers. Then try again.',
  },
  asking: { short: 'Waits for your answer', title: '{name} waits for your answer', help: '' },
  ssh: {
    short: 'SSH failed',
    title: 'SSH to {name} did not work',
    help: 'Check that it is on, and that `ssh` reaches it from the computer of this page. This page tries again by itself.',
  },
  sshLogin: {
    short: 'SSH login failed',
    title: 'SSH did not let you in to {name}',
    help: 'The password was wrong, no key was accepted, or the question was closed. Try again.',
  },
  sshMissing: {
    short: 'No Pocketop there',
    title: 'Pocketop is not installed on {name}',
    help: 'SSH got in, but found no `pocketop` there. Install it with this command, then try again.',
  },
  moved: {
    short: 'In the list already',
    title: '{name} is in the list already',
    help: 'It is the same machine as another one, which now has this way over SSH too.',
  },
};

/** The words of a trouble about one machine. `name` is null for this computer. */
export function troubleSaid(trouble: Trouble, name: string | null) {
  const { short, title, help } = TROUBLE[trouble];
  // A machine's name stays as it is written, also at the start of a sentence.
  const named = (text: string) =>
    text.startsWith('{name}') && name === null ? text.replace('{name}', 'This computer') : text.replace('{name}', () => name ?? 'this computer');
  return { short, title: named(title), help: named(help) };
}

/** The alert that a machine shows: the worst one that says more than an info. */
export const worst = <T extends { severity: string }>(alerts: readonly T[]) =>
  (alerts.find(({ severity }) => severity === 'critical') ?? alerts.find(({ severity }) => severity === 'warning')) as
    | (T & { severity: 'critical' | 'warning' })
    | undefined;

/** The worst alert about one thing, such as a disk that fails and is full. */
export const worstAbout = <T extends { severity: string; subject: string }>(alerts: readonly T[], subject: string) =>
  worst(alerts.filter((alert) => alert.subject === subject));

/** What an engine says when a container was told to stop: by Ctrl+C or by the engine. */
const WAS_STOPPED = ['0', '130', '143'];

/** `Failed (137), 3 days ago` for `Exited (137) 3 days ago`. What is not known stays as the engine says it. */
export function containerSaid(status: string): { said: string; isBad: boolean } {
  const [, code, ago] = /^Exited \((\d+)\) (.+)$/.exec(status) ?? [];
  if (code && ago) {
    const isBad = !WAS_STOPPED.includes(code);
    return { said: `${isBad ? `Failed (${code})` : 'Stopped'}, ${ago}`, isBad };
  }
  const [, time, health] = /^(Up .+?)(?: \((.+)\))?$/.exec(status) ?? [];
  return { said: time ? [time, health].filter(Boolean).join(', ') : status, isBad: health === 'unhealthy' };
}
