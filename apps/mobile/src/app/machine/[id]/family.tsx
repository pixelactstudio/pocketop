// What a process belongs to: its container, its service, or the processes that started each other,
// with all of them below each other.
import { useLocalSearchParams } from 'expo-router';
import { memo, useState } from 'react';
import { StyleSheet, View } from 'react-native';
import type { Process } from '@pocketop/protocol';
import { clean } from '@pocketop/client/check.ts';
import { cores, coresParts, plural, size, sizeParts } from '@pocketop/client/format.ts';
import { familyOf, MEASURES, type Family, type Measure } from '@pocketop/client/programs.ts';
import { shortService, shownValues } from '@pocketop/client/running.ts';
import { capital } from '@pocketop/client/said.ts';
import { inHeldTree, treeRows } from '@pocketop/client/used.ts';

import { LAST_PROCESS, numberOf } from '@/lib/links';
import { useMachineState } from '@/machines';
import { Chips } from '@/ui/button';
import { KeyLine } from '@/ui/graphs/frame';
import { LABELS } from '@/ui/live-use';
import { LogText } from '@/ui/logs';
import { useAnswer, useEntry } from '@/ui/machine';
import { MachinePage } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { ProcessRow, SectionTitle, TreeRow } from '@/ui/rows';
import { SheetList, useHeld } from '@/ui/sheet-list';
import { Headline, SmallFigure } from '@/ui/stage';
import { space, useTheme } from '@/ui/theme';
import { useFrame } from '@/ui/use-live';
import { Says, Waiting } from '@/ui/waiting';

const NEEDS = { processes: true };
const CHIPS = ['cpu', 'memory'] as const;

export default function FamilyPage() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  return (
    <MachinePage title="Family" state={frame} live scrolls={false}>
      <Body />
    </MachinePage>
  );
}

function Body() {
  const params = useLocalSearchParams<{ pid?: string; started?: string }>();
  const [pid, started] = [numberOf(params.pid, LAST_PROCESS) ?? 0, numberOf(params.started) ?? 0];
  const { connection } = useEntry();
  const state = useMachineState(connection, NEEDS);
  const theme = useTheme();
  const [chosen, setChosen] = useState<Measure>('cpu');
  const old = state.status !== 'online';
  const { processes } = state.live;
  const own = processes.find((one) => one.pid === pid && one.started === started);
  const family = own ? familyOf(own, processes) : null;
  const { shown: rows, touch } = useHeld(family ? treeRows(family.branches, chosen) : [], chosen, inHeldTree);
  // The path of the control group, which only the close look says.
  const { data: details } = useAnswer(
    !state.tooOldFor.includes('details') && own ? `group ${pid} ${started}` : null,
    !old,
    () => connection.details(pid, started),
  );

  if (processes.length === 0) return <Waiting state={state} />;
  if (!own || !family) return <Says text="This process has ended." />;

  const mine = MEASURES[chosen](own);
  const all = MEASURES[chosen](family.use);
  const others = Math.max(0, all - mine);
  const total = chosen === 'cpu' ? coresParts(all) : sizeParts(all);
  const count = plural(family.use.processes, 'process', 'processes');
  const below =
    family.kind !== 'process'
      ? `${capital(family.kind)} ${clean(shortService(family.name))}, ${count}`
      : family.starter
        ? `Started by ${clean(family.starter.name)}, ${count}`
        : count;
  const group = details?.group;
  // A family of processes that nobody else started has no head above its first one.
  const hasHead = family.kind !== 'process' || family.starter !== null;

  return (
    <SheetList
      data={rows}
      keyExtractor={(row) => String(row.process.pid)}
      {...touch}
      above={
        <>
          <Headline value={total.number} unit={total.unit} below={below} old={old}>
            {chosen === 'cpu' ? (
              <SmallFigure value={size(family.use.memory)} label="memory" />
            ) : (
              <SmallFigure value={coresParts(family.use.cpu).number} label="cores" />
            )}
          </Headline>
          <View importantForAccessibility="no-hide-descendants" style={styles.bar}>
            <View style={[styles.part, { flex: mine, backgroundColor: theme.accent }]} />
            <View style={[styles.part, { flex: others, backgroundColor: theme.layer4 }]} />
          </View>
          <KeyLine
            entries={[
              { color: 'accent', name: `This process, ${chosen === 'cpu' ? cores(mine) : size(mine)}` },
              { color: 'layer4', name: `The others, ${chosen === 'cpu' ? coresParts(others).number : size(others)}` },
            ]}
          />
          <Chips
            label="What is compared"
            options={CHIPS.map((chip) => LABELS[chip])}
            value={LABELS[chosen]}
            onChange={(label) => setChosen(label === LABELS.memory ? 'memory' : 'cpu')}
          />
        </>
      }
      renderItem={({ item: { process, level, more, through }, index }) => (
        <>
          {index === 0 && hasHead ? <Head family={family} chosen={chosen} old={old} /> : null}
          <Line
            pid={process.pid}
            started={process.started}
            name={process.name}
            second={process.pid === pid ? `Process ${process.pid}, this one` : `Process ${process.pid}`}
            chosen={process.pid === pid}
            level={level}
            more={more}
            through={through}
            headless={!hasHead}
            {...shownValues(process, chosen === 'memory' ? 'Memory' : 'CPU')}
          />
          {index === rows.length - 1 && group ? (
            <View style={styles.group}>
              <SectionTitle title="Control group" />
              <View style={styles.path}>
                <LogText>{clean(group)}</LogText>
              </View>
            </View>
          ) : null}
        </>
      )}
    />
  );
}

/** The container, the service or the process that the family is. */
function Head({ family, chosen, old }: { family: Family; chosen: Measure; old: boolean }) {
  const open = useOpenPage();
  const { kind, name, starter, use } = family;
  const first: Process | undefined = family.branches[0]?.process;
  return (
    <ProcessRow
      name={kind === 'process' ? (starter?.name ?? name) : name}
      kind={kind === 'process' ? 'program' : kind}
      inside={kind === 'container' ? first?.name : (starter?.container ?? starter?.service)}
      title={clean(kind === 'process' ? (starter?.name ?? name) : shortService(name))}
      second={
        kind === 'process'
          ? `Process ${starter?.pid}, started them`
          : `${capital(kind)}, ${plural(use.processes, 'process', 'processes')}`
      }
      {...shownValues(use, chosen === 'memory' ? 'Memory' : 'CPU')}
      state={old ? 'old' : undefined}
      onPress={() => {
        if (kind === 'container') open('container', { name: first!.container! });
        else if (kind === 'service') open('service', { name: first!.service! });
        else if (starter) open('process', { pid: String(starter.pid), started: String(starter.started), name: starter.name });
      }}
    />
  );
}

const Line = memo(function Line({
  pid,
  started,
  name,
  second,
  chosen,
  level,
  more,
  through,
  headless,
  value,
  other,
}: {
  pid: number;
  started: number;
  name: string;
  second: string;
  chosen: boolean;
  level: number;
  more: boolean;
  through: number;
  headless: boolean;
  value: string;
  other: string;
}) {
  const open = useOpenPage();
  return (
    <TreeRow
      level={level}
      chosen={chosen}
      more={more}
      through={through}
      headless={headless}
      title={clean(name)}
      second={second}
      value={value}
      other={other}
      onPress={() => open('process', { pid: String(pid), started: String(started), name })}
    />
  );
});

const styles = StyleSheet.create({
  bar: { flexDirection: 'row', gap: 2, height: 10, borderRadius: 5, overflow: 'hidden', marginHorizontal: space.margin, marginBottom: 10 },
  part: { borderRadius: 1.5 },
  group: { paddingTop: space.stage },
  path: { paddingHorizontal: space.margin },
});
