// What the screens of this area share: values in a table and the addresses of their details.
import { speedParts, type Amount } from '@pocketop/client/format.ts';
import { appName } from '@pocketop/client/measures.ts';

import { useScreen } from '../context.ts';
import type { Which } from './end.ts';

/** A row shows nothing for less than this, such as a byte now and then. */
const LEAST_RATE = 1024;

export const rateParts = (bytesPerSecond: number | null): Amount | null =>
  bytesPerSecond === null || bytesPerSecond < LEAST_RATE ? null : speedParts(bytesPerSecond);

export const Value = ({ of }: { of: Amount | null }) =>
  of ? (
    <>
      <b>{of.number}</b> <span className="quiet">{of.unit}</span>
    </>
  ) : (
    <span className="dash">–</span>
  );

/** The props of a link to the details of something that runs. */
export function useLinks() {
  const { id } = useScreen().machine;
  return {
    process: ({ pid, started }: Pick<Which, 'pid' | 'started'>) =>
      ({ to: '/machines/$id/running/process/$pid', params: { id, pid: String(pid) }, search: { started } }) as const,
    app: (name: string) => ({ to: '/machines/$id/running/app/$name', params: { id, name: appName(name) } }) as const,
    service: (name: string) => ({ to: '/machines/$id/running/service/$name', params: { id, name } }) as const,
    container: (name: string) => ({ to: '/machines/$id/running/container/$name', params: { id, name } }) as const,
  };
}
