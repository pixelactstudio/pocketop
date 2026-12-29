// What was received and sent in a span of days: the choice of the span and its two figures.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { TimeRange } from '@pocketop/protocol';
import { midnight, sizeParts } from '@pocketop/client/format.ts';

import { Segments } from './button.tsx';
import { TwoFigures } from './graphs/frame.tsx';
import { useNow } from './now.ts';
import { space } from './theme.ts';

const SPANS = ['Today', '7 days', '30 days'] as const;
const DAYS = { Today: 1, '7 days': 7, '30 days': 30 } as const;

export function useDataSpan() {
  const [span, setSpan] = useState<(typeof SPANS)[number]>('Today');
  const now = useNow();
  const days = DAYS[span];
  // From a midnight on, so that the days are those of the phone.
  const range = (): TimeRange => ({ from: midnight(Date.now(), 1 - days), to: Date.now() });
  // Not `key`, which React takes for its own.
  return { span, setSpan, days, range, id: `${span} ${Math.floor(now / 300_000)}` };
}

export function DataFigures({
  span,
  setSpan,
  received,
  sent,
}: Pick<ReturnType<typeof useDataSpan>, 'span' | 'setSpan'> & {
  /** Undefined until the machine has answered. */
  received?: number;
  sent?: number;
}) {
  const when = span === 'Today' ? 'today' : `in ${span}`;
  const figure = (name: string, bytes?: number) => {
    if (bytes === undefined) return { name, value: '–' };
    const { number, unit } = sizeParts(bytes);
    return { name, value: number, unit };
  };
  return (
    <>
      <View style={styles.spans}>
        <Segments label="Span of the data" options={SPANS} value={span} onChange={setSpan} />
      </View>
      <View style={styles.figures}>
        <TwoFigures figures={[figure(`Received ${when}`, received), figure(`Sent ${when}`, sent)]} />
      </View>
    </>
  );
}

const styles = StyleSheet.create({
  spans: { paddingHorizontal: space.margin, paddingTop: 4, paddingBottom: 16 },
  figures: { paddingBottom: space.inner },
});
