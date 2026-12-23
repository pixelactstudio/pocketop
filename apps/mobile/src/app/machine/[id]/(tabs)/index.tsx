import { useState } from 'react';
import { ScrollView, StyleSheet, View } from 'react-native';
import type { Gpu } from '@pocketop/protocol';


import { bytes, celsius, duration, percentage, rate } from '@/lib/format';
import { percent, sum, type Sample } from '@/lib/live';
import { useMachineState } from '@/machines';
import { Cores, Trend } from '@/ui/graph';
import { Button, Card, Fact, Icon, Meter, styles as shared, Text } from '@/ui/kit';
import { ConnectionNote, useAnswer, useEntry } from '@/ui/machine';
import { useColors } from '@/ui/theme';

const NEEDS = {
  cpu: true,
  memory: true,
  disks: true,
  networks: true,
  temperatures: true,
  batteries: true,
  gpus: true,
};

const SENSORS = 5;

export default function Overview() {
  const { connection } = useEntry();
  const colors = useColors();
  const state = useMachineState(connection, NEEDS);
  const { live, trend } = state;
  const { cpu, memory, disks, networks, gpus, batteries } = live;
  const online = state.status === 'online';
  const { data: status } = useAnswer('status', online, () => connection.status());
  const [allSensors, setAllSensors] = useState(false);

  const physical = networks.filter((network) => network.physical);
  const sensors = [...live.temperatures].sort((a, b) => b.celsius - a.celsius);
  const empty = live.time === 0;

  return (
    <ScrollView contentContainerStyle={shared.content}>
      <ConnectionNote state={state} empty={empty} />
      {empty ? null : (
        <Text size="small" color="muted" style={shared.center}>
          {[status?.system, `up ${duration(live.uptimeSecs)}`].filter(Boolean).join(' · ')}
        </Text>
      )}

      {cpu ? (
        <Card title="CPU" right={<Text size="title">{percentage(cpu.usage)}</Text>}>
          <Trend samples={trend} lines={[{ of: 'cpu', color: 'first' }]} scale="percent" />
          <Cores cores={cpu.cores} />
          <Text size="small" color="muted">
            {[cpu.model, cpu.load && `load ${cpu.load.map((load) => load.toFixed(2)).join('  ')}`]
              .filter(Boolean)
              .join('\n')}
          </Text>
        </Card>
      ) : null}

      {memory ? (
        <Card
          title="Memory"
          right={<Text size="title">{percentage(percent(memory.used, memory.total))}</Text>}
        >
          <Trend samples={trend} lines={[{ of: 'memory', color: 'first' }]} scale="percent" />
          <Fact name="Used" value={`${bytes(memory.used)} of ${bytes(memory.total)}`} />
          {memory.swapTotal > 0 ? (
            <Fact name="Swap" value={`${bytes(memory.swapUsed)} of ${bytes(memory.swapTotal)}`} />
          ) : null}
        </Card>
      ) : null}

      {disks.length > 0 ? (
        <Card title="Disks">
          <Flow
            samples={trend}
            names={['Read', 'Write']}
            of={['read', 'write']}
            values={[sum(disks, (disk) => disk.readRate), sum(disks, (disk) => disk.writeRate)]}
          />
          {disks.map((disk) => (
            <View key={disk.mount} accessible style={styles.item}>
              <View style={shared.between}>
                <Text numberOfLines={1} ellipsizeMode="middle" style={shared.grow}>
                  {disk.mount}
                </Text>
                <Text>{percentage(percent(disk.used, disk.total))}</Text>
              </View>
              <Meter percent={percent(disk.used, disk.total)} />
              <Text size="small" color="muted">
                {bytes(Math.max(0, disk.total - disk.used))} free of {bytes(disk.total)}
              </Text>
            </View>
          ))}
        </Card>
      ) : null}

      {physical.length > 0 ? (
        <Card title="Network">
          <Flow
            samples={trend}
            names={['Down', 'Up']}
            of={['down', 'up']}
            values={[sum(physical, (network) => network.downRate), sum(physical, (network) => network.upRate)]}
          />
          {physical.length > 1
            ? physical.map(({ name, downRate, upRate }) => (
                <Fact key={name} name={name} value={`${rate(downRate)} down · ${rate(upRate)} up`} />
              ))
            : null}
        </Card>
      ) : null}

      {gpus.map((gpu, index) => (
        <Card
          key={index}
          title={gpu.name}
          right={
            <Text size={gpu.asleep ? 'body' : 'title'} color={gpu.asleep ? 'muted' : 'ink'}>
              {gpu.asleep ? 'Asleep' : gpu.usage === null ? '' : percentage(gpu.usage)}
            </Text>
          }
        >
          {gpu.asleep || gpu.usage === null ? null : <Meter percent={gpu.usage} />}
          <GpuFacts gpu={gpu} />
        </Card>
      ))}

      {sensors.length > 0 ? (
        <Card title="Temperatures">
          {sensors.slice(0, allSensors ? undefined : SENSORS).map((sensor, index) => (
            <View key={`${sensor.label} ${index}`} accessible style={shared.between}>
              <Text color="muted" numberOfLines={1} style={shared.grow}>
                {sensor.label}
              </Text>
              {sensor.critical !== null && sensor.celsius >= sensor.critical - 5 ? (
                <Icon name="warning" size={18} color={colors.warning} />
              ) : null}
              <Text>{celsius(sensor.celsius)}</Text>
            </View>
          ))}
          {sensors.length > SENSORS ? (
            <Button
              label={allSensors ? 'Show fewer' : `Show all ${sensors.length}`}
              onPress={() => setAllSensors(!allSensors)}
            />
          ) : null}
        </Card>
      ) : null}

      {batteries.map((battery, index) => (
        <Card
          key={index}
          title={batteries.length > 1 ? `Battery ${index + 1}` : 'Battery'}
          right={<Text size="title">{percentage(battery.percent)}</Text>}
        >
          <Text color="muted">
            {[
              { charging: 'Charging', discharging: 'On battery', full: 'Full', idle: 'Not charging' }[battery.state],
              battery.watts !== null && battery.watts > 0 && `${battery.watts.toFixed(1)} W`,
              battery.secondsLeft !== null &&
                `${duration(battery.secondsLeft)} ${battery.state === 'charging' ? 'until full' : 'left'}`,
            ]
              .filter(Boolean)
              .join(' · ')}
          </Text>
        </Card>
      ))}

      {status && status.problems.length > 0 ? (
        <Card title="Pocketop cannot read everything">
          {status.problems.map((problem) => (
            <View key={problem} style={[shared.row, styles.top]}>
              <Icon name="info" size={20} />
              <Text size="small" style={shared.grow}>
                {problem}
              </Text>
            </View>
          ))}
        </Card>
      ) : null}
    </ScrollView>
  );
}

/** Two rates that share a graph, such as reading and writing. */
function Flow({
  samples,
  names,
  of: [first, second],
  values,
}: {
  samples: Sample[];
  names: [string, string];
  of: ['read', 'write'] | ['down', 'up'];
  values: [number, number];
}) {
  const colors = useColors();
  return (
    <>
      <View style={styles.flow}>
        {names.map((name, index) => (
          <View key={name} accessible style={shared.row}>
            <View style={[styles.key, { backgroundColor: index === 0 ? colors.first : colors.second }]} />
            <Text color="muted">{name}</Text>
            <Text>{rate(values[index]!)}</Text>
          </View>
        ))}
      </View>
      <Trend
        samples={samples}
        lines={[
          { of: first, color: 'first' },
          { of: second, color: 'second' },
        ]}
        scale="bytes"
      />
    </>
  );
}

function GpuFacts({ gpu }: { gpu: Gpu }) {
  return (
    <>
      {gpu.memoryUsed === null ? null : (
        <Fact
          name="Memory"
          value={bytes(gpu.memoryUsed) + (gpu.memoryTotal === null ? '' : ` of ${bytes(gpu.memoryTotal)}`)}
        />
      )}
      {gpu.celsius === null ? null : <Fact name="Temperature" value={celsius(gpu.celsius)} />}
      {gpu.watts === null ? null : <Fact name="Power" value={`${gpu.watts.toFixed(0)} W`} />}
    </>
  );
}

const styles = StyleSheet.create({
  item: { gap: 6 },
  top: { alignItems: 'flex-start' },
  flow: { flexDirection: 'row', flexWrap: 'wrap', columnGap: 24, rowGap: 4 },
  key: { width: 10, height: 10, borderRadius: 5 },
});
