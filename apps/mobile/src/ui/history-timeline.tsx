// The number of the tab History and its lanes, which share one moment that a finger moves. Only this
// part renders while the finger moves.
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Gap } from '@pocketop/client/events.ts';
import { clock, day } from '@pocketop/client/format.ts';
import { gapWords, momentText, ticksOf } from '@pocketop/client/measures.ts';
import type { Curves } from '@pocketop/client/past.ts';

import { useSettings } from '../settings.ts';
import { IconButton } from './button.tsx';
import { Lanes, type Happened } from './graphs/lanes.tsx';
import { lanesOf, LONG_STEP, stepOf, type Recorded } from './history-data.ts';
import { useOpenPage } from './program-rows.tsx';
import { Headline } from './stage.tsx';

export function Timeline({
  data,
  curves,
  gaps,
  moment,
  since,
  earlier,
  onRest,
  onShift,
  onYear,
  lost = false,
}: {
  data: Recorded;
  curves: Curves;
  gaps: Gap[];
  /** Null stands at the newest value. */
  moment: number | null;
  /** When the records begin, if that is within what is shown. */
  since: number | null;
  /** Whether there is something before what is shown. */
  earlier: boolean;
  /** Where the finger came to rest. Null at the newest value of the stretch that ends now. */
  onRest: (moment: number | null) => void;
  onShift: (by: 1 | -1) => void;
  onYear: () => void;
  /** Nothing new comes, so the newest value is not of now. */
  lost?: boolean;
}) {
  const open = useOpenPage();
  const { scale } = useSettings();
  const lanes = lanesOf(curves, gaps, scale, (page) => open(page));
  const last = curves.cpu.at(-1)?.time ?? data.range.to;
  const [finger, setFinger] = useState<number | null>(null);
  const [from, setFrom] = useState(moment);
  if (from !== moment) {
    setFrom(moment);
    setFinger(null);
  }
  const [held, setHeld] = useState(false);
  const shown = finger ?? moment ?? last;
  const step = stepOf(curves);
  const now = data.live && shown >= last;
  // The last value stands at the start of its step. As "now" it is read at the end of what was asked.
  const at = now ? data.range.to : shown;
  const events: Happened[] = data.events.map(({ time, severity }) => ({ time, severity }));
  const off = gaps.map((gap) => ({ from: gap.from, to: gap.to, ...gapWords(gap, data.range.to) }));

  return (
    <View>
      <Headline
        name={day(at)}
        value={clock(at)}
        unit={now ? (lost ? undefined : 'now') : step >= LONG_STEP ? `to ${clock(shown + step)}` : undefined}
        below={since === null ? undefined : `Recorded since ${clock(since)}`}
        onPress={onYear}
      >
        {held ? null : (
          <View style={styles.arrows}>
            <IconButton icon="earlier" label={`One ${data.span.toLowerCase()} earlier`} off={!earlier} onPress={() => onShift(-1)} />
            <IconButton icon="next" label={`One ${data.span.toLowerCase()} later`} off={data.live} onPress={() => onShift(1)} />
          </View>
        )}
      </Headline>
      <Lanes
        range={data.range}
        lanes={lanes}
        events={events}
        onOpenEvents={() => open('events')}
        ticks={ticksOf(data.span, data.range).ticks}
        moment={shown}
        onMoment={setFinger}
        onRest={(time) => {
          setFinger(time);
          onRest(data.live && time >= last ? null : time);
        }}
        onHold={setHeld}
        heldLabel={(time) => momentText(data.span, time)}
        gaps={off}
      />
    </View>
  );
}

const styles = StyleSheet.create({ arrows: { flexDirection: 'row', alignSelf: 'center' } });
