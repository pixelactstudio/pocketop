// Alerts below each other, each with when it fired, and one time axis for all of them.
import { useState } from 'react';
import { View } from 'react-native';

import { cleanText, clean } from '../lib/check.ts';
import type { PastAlert } from '../lib/events.ts';
import { since, span, when } from '../lib/format.ts';
import { ticksOf } from '../lib/measures.ts';
import { FiredRow } from './alerts.tsx';
import { TimeAxis } from './graphs/frame.tsx';
import { useNow } from './now.ts';

export function FiredList({
  alerts,
  range,
  axis,
  named = true,
  onOpen,
}: {
  alerts: readonly PastAlert[];
  range: { from: number; to: number };
  /** What the labels below name. */
  axis: 'Week' | 'Year';
  /** Says the rule in the second line. Not where all are of the same one. */
  named?: boolean;
  onOpen: (alert: PastAlert) => void;
}) {
  const now = useNow();
  const [width, setWidth] = useState(0);
  return (
    <View onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}>
      {alerts.map((alert) => {
        const time = alert.to === null ? since(alert.from, now) : when(alert.from, now);
        return (
          <FiredRow
            key={`${alert.rule} ${alert.subject} ${alert.from}`}
            severity={alert.severity}
            title={cleanText(alert.message, 200)}
            second={named ? `${clean(alert.rule)}, ${time}` : time}
            duration={span((alert.to ?? now) - alert.from)}
            range={range}
            fired={[{ from: alert.from, to: alert.to ?? now }]}
            onPress={() => onOpen(alert)}
          />
        );
      })}
      <TimeAxis range={range} ticks={ticksOf(axis, range).ticks} width={width} />
    </View>
  );
}
