// What was received and sent in a span of days: the choice of the span and its two figures.
import { midnight, sizeParts } from '@pocketop/client/format.ts';
import type { TimeRange } from '@pocketop/protocol';

import { Segmented } from '../parts/controls.tsx';

const SPANS = { today: 'Today', week: '7 days', month: '30 days' };
export const DAYS = { today: 1, week: 7, month: 30 } as const;
export type DataSpan = keyof typeof DAYS;

/** From a midnight of this computer on, until now. */
export const rangeOf = (span: DataSpan): TimeRange => ({ from: midnight(Date.now(), 1 - DAYS[span]), to: Date.now() });

export const DataSpans = ({ value, onChange }: { value: DataSpan; onChange: (value: DataSpan) => void }) => (
  <Segmented label="Span of the data" options={SPANS} value={value} onChange={onChange} />
);

export function dataFigures(span: DataSpan, total?: { received: number; sent: number }) {
  const when = span === 'today' ? 'today' : `in ${SPANS[span]}`;
  const figure = (name: string, bytes: number | undefined) => {
    if (bytes === undefined) return { name, value: '–' };
    const { number, unit } = sizeParts(bytes);
    return { name, value: number, unit };
  };
  return [figure(`Received ${when}`, total?.received), figure(`Sent ${when}`, total?.sent)];
}
