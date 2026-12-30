import { StyleSheet, View } from 'react-native';
import Animated, { FadeIn } from 'react-native-reanimated';

import { Chips } from '../button.tsx';
import { useClip } from '../carousel.tsx';
import { MS } from '../motion.ts';
import { EventRow, SectionTitle } from '../rows.tsx';
import { Text } from '../text.tsx';
import { space } from '../theme.ts';

/** With the words of the agent. */
const EVENTS = [
  { title: 'backup.service started', time: '08:02', icon: 'service' },
  { title: 'postgres was killed because memory ran out', time: '06:41' },
  { title: 'ffmpeg of jellyfin.service crashed 3 times in 12 minutes', time: '03:12' },
  { title: 'node opened TCP port 3000 to the network', time: '02:20', icon: 'ports' },
  { title: 'node in the container web crashed', time: '01:55' },
  { title: 'smbd.service was restarted', time: '01:05', icon: 'service' },
  { title: 'firefox crashed', time: '00:32' },
] as const;

/** All events, then only the crashes. */
const TIMES = [1600, 3200];

export function Crashes() {
  const only = useClip(TIMES, 1) === 1;
  return (
    <View>
      <Text kind="title" style={styles.title}>
        Events
      </Text>
      <Chips
        label="Which events"
        options={['All', 'Crashes', 'Services', 'Ports']}
        value={only ? 'Crashes' : 'All'}
        onChange={() => {}}
        top={0}
        bottom={8}
      />
      <Animated.View key={String(only)} entering={FadeIn.duration(MS.change)}>
        <SectionTitle title="Today" />
        {EVENTS.filter((event) => !only || !('icon' in event)).map((event) => (
          <EventRow key={event.time} severity={'icon' in event ? 'info' : 'warning'} {...event} />
        ))}
      </Animated.View>
    </View>
  );
}

const styles = StyleSheet.create({ title: { padding: space.margin } });
