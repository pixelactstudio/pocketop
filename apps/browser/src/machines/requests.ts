// The requests about which machines the page has. See the contract of `pocketop web`.
import { session, tokenNow } from '../login.ts';

/** `error` is null when it worked, and `network` when `pocketop web` did not answer. */
export async function send(
  method: 'GET' | 'POST' | 'PATCH' | 'DELETE',
  path: string,
  body?: object,
): Promise<{ error: string | null; body: unknown }> {
  const token = tokenNow();
  try {
    const response = await fetch(path, {
      method,
      headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' },
      body: body && JSON.stringify(body),
    });
    if (response.status === 401) session.ended(token);
    if (response.status === 204) return { error: null, body: null };
    const answer = (await response.json()) as { error?: unknown };
    return { error: response.ok ? null : typeof answer.error === 'string' ? answer.error : 'failed', body: answer };
  } catch {
    return { error: 'network', body: null };
  }
}

/** What the page does not have yet. `this`: the computer of the page is hidden and can come back. */
export type Found = { this: boolean; tailscale: { name: string; host: string }[]; ssh: { name: string }[] };

export async function found(): Promise<Found> {
  const { error, body } = await send('GET', '/api/found');
  const { tailscale, ssh, this: hidden } = (body ?? {}) as Partial<Found>;
  if (error || !Array.isArray(tailscale) || !Array.isArray(ssh)) throw new Error(error ?? 'failed');
  return { this: hidden === true, tailscale, ssh };
}
