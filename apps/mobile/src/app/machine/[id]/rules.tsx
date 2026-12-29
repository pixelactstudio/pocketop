// The alert rules of a machine, grouped by where they come from, each with its switch.
import { useState } from 'react';
import type { AlertRule } from '@pocketop/protocol';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { testsOf } from '@pocketop/client/condition.ts';
import type { State } from '@pocketop/client/connection.ts';
import { capital } from '@pocketop/client/said.ts';
import { ruleLine } from '@pocketop/client/sentence.ts';

import { useAlerts } from '@/machines';
import { useSettings } from '@/settings';
import { Result, RuleRow } from '@/ui/alerts';
import { IconButton } from '@/ui/button';
import type { IconName } from '@/ui/icon';
import { useAct, useAnswer, useEntry } from '@/ui/machine';
import { useNow } from '@/ui/now';
import { MachinePage, MayNot, OLD_RULES, OldMachine } from '@/ui/page';
import { useOpenPage } from '@/ui/program-rows';
import { SectionTitle, WaitingRow } from '@/ui/rows';
import { SheetList } from '@/ui/sheet-list';
import { useFrame } from '@/ui/use-live';
import { Says } from '@/ui/waiting';

const GROUPS = [
  { title: 'Your own', sources: ['own'] },
  { title: 'Come with Pocketop', sources: ['preset', 'changed'] },
  { title: 'In the config file', sources: ['file'] },
];

/** The sign of what a rule watches, by the first word of its condition. */
const SIGNS: Record<string, IconName> = {
  cpu: 'processor',
  memory: 'memory',
  swap: 'memory',
  disk: 'disk',
  network: 'network',
  temperature: 'heat',
  fan: 'heat',
  gpu: 'graphics',
  battery: 'battery',
  process: 'running',
  service: 'service',
  container: 'container',
};

function signOf(when: string): IconName {
  const condition = testsOf(when);
  const word = (condition?.state ?? condition?.tests[0]?.what)?.split(/[. ]/)[0];
  return (word && SIGNS[word]) || 'rules';
}

type Item = { title: string } | { rule: AlertRule } | { end: true };

export default function Rules() {
  const { connection } = useEntry();
  const frame = useFrame(connection);
  if (frame.old) {
    return (
      <MachinePage title="Rules" state={frame}>
        <OldMachine says={OLD_RULES} state={frame} />
      </MachinePage>
    );
  }
  return <List state={frame} />;
}

function List({ state }: { state: State }) {
  const { connection } = useEntry();
  const open = useOpenPage();
  const online = state.status === 'online';
  const may = state.permissions.alerts;
  const rules = useAnswer(`rules ${state.edits}`, online, () => connection.rules());
  const alerts = useAlerts(connection);
  const { scale } = useSettings();
  const now = useNow();
  const { problem, act } = useAct();
  // A switch shows at once what was asked for, until the machine has answered.
  const [asked, setAsked] = useState<{ of: AlertRule[] | null; on: Record<string, boolean> }>({ of: null, on: {} });
  const pending = asked.of === rules.data ? asked.on : {};

  const data = rules.data ?? [];
  const groups: Item[] = GROUPS.flatMap(({ title, sources }) => {
    const own = data.filter(({ source }) => sources.includes(source));
    return own.length > 0 ? [{ title }, ...own.map((rule) => ({ rule }))] : [];
  });
  const items: Item[] = rules.data ? [...groups, { end: true }] : groups;

  const change = async (name: string, on: boolean) => {
    setAsked({ of: rules.data, on: { ...pending, [name]: on } });
    if (!(await act({ type: 'switchRule', name, on }))) setAsked({ of: rules.data, on: {} });
  };

  const row = (rule: AlertRule) => {
    const { settings, source, on } = rule;
    const alert = alerts.find((alert) => alert.rule === settings.name) ?? null;
    return (
      <RuleRow
        icon={signOf(settings.when)}
        name={capital(clean(settings.name))}
        when={cleanText(ruleLine(rule, alert, now, scale), 200)}
        on={pending[settings.name] ?? on}
        firing={alert && alert.severity !== 'info' ? alert.severity : undefined}
        onChange={may && online && source !== 'file' ? (next) => change(settings.name, next) : undefined}
        onPress={() => open('rule', { name: settings.name })}
      />
    );
  };

  /** Below the last rule. */
  const end = (
    <>
      {data.length === 0 ? <Says text="There are no rules. This machine watches for nothing." /> : null}
      {problem ? <Result kind="wrong" text={problem} /> : null}
      {may || !online ? null : <MayNot missing="alerts" state={state} />}
    </>
  );

  return (
    <MachinePage
      title="Rules"
      state={state}
      scrolls={false}
      actions={may && online ? <IconButton icon="add" label="Add a rule" onPress={() => open('rule')} /> : undefined}
    >
      <SheetList
        data={items}
        keyExtractor={(item) => ('title' in item ? item.title : 'rule' in item ? `rule ${item.rule.settings.name}` : 'end')}
        extraData={[asked, alerts, now, scale, may, problem]}
        renderItem={({ item }) =>
          'title' in item ? <SectionTitle title={item.title} /> : 'rule' in item ? row(item.rule) : end
        }
        empty={
          rules.error ? (
            <Says text={cleanText(rules.error, 300)} onRetry={rules.reload} />
          ) : !online && state.status !== 'connecting' ? (
            <Says text={state.problem ?? 'The machine cannot be reached.'} />
          ) : (
            <>
              <WaitingRow />
              <WaitingRow />
              <WaitingRow />
              <WaitingRow />
            </>
          )
        }
      />
    </MachinePage>
  );
}
