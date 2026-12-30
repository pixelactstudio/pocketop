// The number of the tab History and its lanes, which share one moment that a finger moves. Only this
// part renders while the finger moves.
import { useState, type ReactNode } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Gap } from '@pocketop/client/events.ts';
import { clock, day } from '@pocketop/client/format.ts';
import { gapWords, momentText, ticksOf } from '@pocketop/client/measures.ts';
import type { Curves } from '@pocketop/client/past.ts';

import { isShortCover } from '../lib/form.ts';
import { useSettings } from '../settings.ts';
import { IconButton } from './button.tsx';
import { Stage } from './fold.tsx';
import { Lanes, LOW_PLOT, type Happened, type LaneData } from './graphs/lanes.tsx';
import { lanesOf, LONG_STEP, stepOf, type Recorded } from './history-data.ts';
import { useForm } from './panes.ts';
import { useOpenPage } from './program-rows.tsx';
import { Headline } from './stage.tsx';
import { space } from './theme.ts';

/**
 * The stage of the tab. Two columns above the fold of a phone on a table, with the number and `above`
 * below the fold.
 */
export function Timeline({
  above,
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
  /** Which span is shown, to choose another. */
  above: ReactNode;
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
  const { form, width, height } = useForm();
  const table = form === 'table';
  const short = form === 'phone' && isShortCover(width, height);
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

  const headline = (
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
  );
  const half = Math.ceil(lanes.length / 2);
  const graphs = (part: readonly LaneData[]) => (
    <Lanes
      range={data.range}
      lanes={part}
      // The list below has the events too.
      events={table || short ? undefined : events}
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
      plot={form !== 'phone' ? 'fit' : short ? LOW_PLOT : undefined}
      rows={table ? half : undefined}
      grip={!table}
    />
  );

  return (
    <Stage
      after={
        table ? (
          <View style={styles.foot}>
            <View style={styles.column}>{headline}</View>
            <View style={styles.column}>{above}</View>
          </View>
        ) : null
      }
    >
      {table ? null : above}
      {table ? null : headline}
      {table ? (
        <View style={styles.columns}>
          <View style={styles.column}>{graphs(lanes.slice(0, half))}</View>
          <View style={styles.column}>{graphs(lanes.slice(half))}</View>
        </View>
      ) : (
        graphs(lanes)
      )}
    </Stage>
  );
}

const styles = StyleSheet.create({
  arrows: { flexDirection: 'row', alignSelf: 'center' },
  columns: { flexDirection: 'row', flexGrow: 1, columnGap: 2 * space.margin },
  column: { flex: 1 },
  foot: { flexDirection: 'row', alignItems: 'center', paddingTop: space.margin },
});
