import { View } from 'react-native';

import { useClip } from '../carousel.tsx';
import { TwoFigures } from '../graphs/frame.tsx';
import { RecordedGraph } from '../graphs/recorded.tsx';
import { SectionTitle } from '../rows.tsx';

/** The turns in each half hour from 08:00 to 20:00. */
const RPM = [0, 0, 900, 1100, 1000, 1200, 1100, 1000, 1300, 2600, 3900, 4200, 4100, 3200, 1900, 1400, 1200, 1100, 1000, 1200, 1100, 900, 900, 0, 0];
const SAMPLES = RPM.map((rpm, half) => ({ time: half / 2, values: [rpm] }));
const clock = (hour: number) => `${String(8 + Math.floor(hour)).padStart(2, '0')}:${hour % 1 ? '30' : '00'}`;
const turns = (rpm: number) => `${rpm.toLocaleString('en')} rpm`;

/** A quiet moment, then up to the loudest one. */
const MOMENTS = [2, 4, 4.5, 5, 5.5];
const TIMES = [1400, 250, 250, 250, 2200];

export function Fans() {
  const moment = MOMENTS[useClip(TIMES, TIMES.length - 1)]!;
  return (
    <View>
      <SectionTitle title="Processor fan" />
      <TwoFigures
        figures={[
          { name: 'Average', value: turns(1452) },
          { name: 'Highest', value: turns(4200) },
        ]}
      />
      <RecordedGraph
        range={{ from: 0, to: 12 }}
        samples={SAMPLES}
        top={5000}
        scale={{ upper: turns(5000) }}
        ticks={[1, 4, 7, 10].map((time) => ({ time, label: clock(time) }))}
        moment={moment}
        format={(time) => [clock(time), turns(RPM[time * 2]!)]}
        onMoment={() => {}}
        label="Turns of a fan over a day"
      />
    </View>
  );
}
