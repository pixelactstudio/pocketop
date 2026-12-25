// What each type of receiver needs, and the settings that come out of a form.
import type { ReceiverSettings } from '@pocketop/protocol';

export type Kind = ReceiverSettings['type'];

export type ReceiverField = {
  key: string;
  label: string;
  placeholder?: string;
  optional?: true;
  /** Hidden while typing. */
  secret?: true;
  input?: 'url' | 'email' | 'numeric';
  lines?: true;
};

export type ReceiverKind = {
  label: string;
  /** Below the label in the list of kinds. */
  about: string;
  /** On the button that types the settings again. */
  replace: string;
  fields: ReceiverField[];
};

export const RECEIVERS: Record<Kind, ReceiverKind> = {
  ntfy: {
    label: 'ntfy',
    about: 'An address with a topic',
    replace: 'Replace address and token',
    fields: [
      { key: 'url', label: 'Address with the topic', placeholder: 'https://ntfy.sh/my-secret-topic', input: 'url' },
      { key: 'token', label: 'Token, if the topic needs one', optional: true, secret: true },
    ],
  },
  telegram: {
    label: 'Telegram',
    about: 'A bot and a chat',
    replace: 'Replace token and chat',
    fields: [
      { key: 'token', label: 'Token of the bot, from @BotFather', secret: true },
      { key: 'chat', label: 'Chat ID. The chat must have written to the bot before', placeholder: '123456789' },
    ],
  },
  discord: {
    label: 'Discord',
    about: 'A webhook address',
    replace: 'Replace the webhook address',
    fields: [
      { key: 'url', label: 'Webhook address', placeholder: 'https://discord.com/api/webhooks/…', input: 'url' },
    ],
  },
  slack: {
    label: 'Slack',
    about: 'A webhook address',
    replace: 'Replace the webhook address',
    fields: [
      { key: 'url', label: 'Webhook address', placeholder: 'https://hooks.slack.com/services/…', input: 'url' },
    ],
  },
  gotify: {
    label: 'Gotify',
    about: 'An address and a token',
    replace: 'Replace address and token',
    fields: [
      { key: 'url', label: 'Address', placeholder: 'https://gotify.example.com', input: 'url' },
      { key: 'token', label: 'Token of an application, not of a client', secret: true },
    ],
  },
  email: {
    label: 'Email',
    about: 'A mail server',
    replace: 'Replace the mail server',
    fields: [
      { key: 'host', label: 'Mail server', placeholder: 'smtp.example.com', input: 'url' },
      { key: 'port', label: 'Port, if it is not the usual one', placeholder: '587', optional: true, input: 'numeric' },
      { key: 'user', label: 'User, if the server needs a login', optional: true, input: 'email' },
      { key: 'password', label: 'Password, if the server needs a login', optional: true, secret: true },
      { key: 'from', label: 'From', placeholder: 'me@example.com', input: 'email' },
      { key: 'to', label: 'To, separated by commas', placeholder: 'me@example.com', input: 'email' },
    ],
  },
  webhook: {
    label: 'Webhook',
    about: 'Any address, JSON or text',
    replace: 'Replace address and body',
    fields: [
      { key: 'url', label: 'Address', placeholder: 'https://example.com/hook', input: 'url' },
      { key: 'body', label: 'Body, if it is not the usual JSON', placeholder: '{"text": "{message}"}', optional: true, lines: true },
    ],
  },
};

export const KINDS = Object.keys(RECEIVERS) as Kind[];

/** Null when this app does not know the type. */
export function knownKind(kind: string): Kind | null {
  return KINDS.find((known) => known === kind) ?? null;
}

export function kindLabel(kind: string): string {
  const known = knownKind(kind);
  return known ? RECEIVERS[known].label : kind;
}

/** The agent would replace a receiver that has this name already, without a question. */
export function nameProblem(name: string, taken: string[]): string | null {
  if (!name.trim()) return 'The receiver needs a name.';
  return taken.includes(name.trim()) ? `There is already a receiver “${name.trim()}”.` : null;
}

/** A string says what is wrong. It never repeats what was typed, which can be a secret. */
export function receiverOf(type: Kind, values: Record<string, string>): ReceiverSettings | string {
  const text = (key: string) => (values[key] ?? '').trim();
  const missing = RECEIVERS[type].fields.find(({ key, optional }) => !optional && !text(key));
  if (missing) return `Still empty: ${missing.label}.`;
  const url = text('url');
  switch (type) {
    case 'ntfy':
      return { type, url, token: text('token') || null };
    case 'telegram':
      return { type, token: text('token'), chat: text('chat') };
    case 'discord':
    case 'slack':
      return { type, url };
    case 'gotify':
      return { type, url, token: text('token') };
    case 'webhook':
      return { type, url, body: text('body') ? values.body! : null };
    case 'email': {
      const port = text('port') ? Number(text('port')) : null;
      // The agent ends the connection when a number does not fit.
      if (port !== null && !(Number.isInteger(port) && port >= 1 && port <= 65535)) {
        return 'The port has to be a number from 1 to 65535.';
      }
      const to = text('to')
        .split(/[,;\n]/)
        .map((address) => address.trim())
        .filter(Boolean);
      const [user, password] = [text('user') || null, values.password || null];
      return { type, host: text('host'), port, user, password, from: text('from'), to };
    }
  }
}
