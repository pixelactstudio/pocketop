// The requests that change which machines the page has. See the contract of `pocketop web`.
import { session, tokenNow } from '../login.ts';

/** `error` is null when it worked, and `network` when `pocketop web` did not answer. */
export async function send(
  method: 'POST' | 'PATCH' | 'DELETE',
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
