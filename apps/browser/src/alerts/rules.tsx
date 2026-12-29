// The list of alert rules, in their groups. A rule opens beside it.
import { RULE_GROUPS, signOf } from '@pocketop/client/alerting.ts';
import { clean } from '@pocketop/client/check.ts';
import { capital } from '@pocketop/client/said.ts';
import { ruleLine } from '@pocketop/client/sentence.ts';
import type { AlertRule } from '@pocketop/protocol';
import { Link } from '@tanstack/react-router';
import { useState } from 'react';

import { useScreen } from '../context.ts';
import { Icon } from '../parts.tsx';
import { ListDetail, useOpenDetail } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import { LinkItem } from '../parts/rows.tsx';
import { Failed, NotAllowed, Nothing, TooOld, useMay, Waiting } from '../parts/states.tsx';
import { say } from '../parts/toast.tsx';
import { useScale } from '../prefs.ts';
import { said, useRules } from './data.ts';
import { AlertsNav } from './nav.tsx';
import './alerts.css';

function Row({ rule }: { rule: AlertRule }) {
  const { machine, connection, state, online, now } = useScreen();
  const scale = useScale();
  const may = useMay('alerts');
  const open = useOpenDetail();
  const [switched, setSwitched] = useState<{ of: AlertRule; on: boolean } | null>(null);
  const { name, when } = rule.settings;
  const alert = state.alerts.find((one) => one.rule === name) ?? null;
  const isOn = switched?.of === rule ? switched.on : rule.on;
  const switchIt = (on: boolean) => {
    setSwitched({ of: rule, on });
    connection.act({ type: 'switchRule', name, on }).catch((error: unknown) => {
      setSwitched(null);
      say(`${clean(machine.name)} did not accept it: ${said(error)}`);
    });
  };
  return (
    <li className="alerts-row">
      <LinkItem
        {...open}
        to="/machines/$id/alerts/rules/$name"
        params={{ id: machine.id, name }}
        icon={signOf(when)}
        name={capital(clean(name))}
        second={
          <span className={alert ? `alerts-fires ${alert.severity}` : ''}>{clean(ruleLine(rule, alert, now, scale))}</span>
        }
      />
      {may && rule.source !== 'file' ? (
        <input
          type="checkbox"
          role="switch"
          className="toggle"
          aria-label={`${capital(clean(name))}, rule`}
          disabled={!online}
          checked={isOn}
          onChange={(event) => switchIt(event.target.checked)}
        />
      ) : (
        <span className="quiet">{rule.on ? 'On' : 'Off'}</span>
      )}
    </li>
  );
}

export default function Rules() {
  const { machine, state, online } = useScreen();
  const may = useMay('alerts');
  const open = useOpenDetail();
  const rules = useRules();
  const isOld = state.tooOldFor.includes('rules');
  return (
    <ListDetail back={{ to: '/machines/$id/alerts/rules', params: { id: machine.id } }}>
      <div className="page">
        <AlertsNav
          at="rules"
          action={
            may && !isOld ? (
              <Link {...open} to="/machines/$id/alerts/rules/new" params={{ id: machine.id }} className="button">
                <Icon name="add" size={18} />
                New rule
              </Link>
            ) : undefined
          }
        />
        {isOld ? (
          <TooOld says="Alert rules can be seen and changed here with a newer version." />
        ) : rules.data ? (
          <>
            {rules.data.length === 0 ? <Nothing>There is no rule.</Nothing> : null}
            {RULE_GROUPS.map(({ title, sources }) => {
              const own = rules.data!.filter(({ source }) => sources.includes(source));
              if (!own.length) return null;
              return (
                <Section key={title} title={title}>
                  <ul className="items">
                    {own.map((rule) => (
                      <Row key={rule.settings.name} rule={rule} />
                    ))}
                  </ul>
                </Section>
              );
            })}
            {may ? null : <NotAllowed right="alerts" />}
          </>
        ) : rules.failed ? (
          <Failed text={said(rules.failed)} onRetry={rules.reload} />
        ) : online ? (
          <Waiting />
        ) : (
          <Nothing>Shows when the machine is back.</Nothing>
        )}
      </div>
    </ListDetail>
  );
}
