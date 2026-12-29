// The list of receivers, the places that get the messages, and the quiet hours. One opens beside it.
import { rulesTo } from '@pocketop/client/alerting.ts';
import { clean, cleanText } from '@pocketop/client/check.ts';
import { kindLabel, KINDS, RECEIVERS } from '@pocketop/client/receivers.ts';
import { plural } from '@pocketop/client/format.ts';
import { Link } from '@tanstack/react-router';

import { useScreen } from '../context.ts';
import { Icon, ProgramMark } from '../parts.tsx';
import { ListDetail, useOpenDetail } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import { Item, LinkItem } from '../parts/rows.tsx';
import { Failed, NotAllowed, Nothing, TooOld, useMay, Waiting } from '../parts/states.tsx';
import { said, useReceivers, useRules } from './data.ts';
import { AlertsNav } from './nav.tsx';
import { QuietHours } from './quiet.tsx';
import './alerts.css';

export default function Receivers() {
  const { machine, state, online } = useScreen();
  const may = useMay('alerts');
  const open = useOpenDetail();
  const receivers = useReceivers();
  const rules = useRules().data;
  const isOld = state.tooOldFor.includes('rules');
  return (
    <ListDetail back={{ to: '/machines/$id/alerts/receivers', params: { id: machine.id } }}>
      <div className="page">
        <AlertsNav
          at="receivers"
          action={
            may && !isOld ? (
              <Link {...open} to="/machines/$id/alerts/receivers/new" params={{ id: machine.id }} className="button">
                <Icon name="add" size={18} />
                New receiver
              </Link>
            ) : undefined
          }
        />
        <Section title="Where messages go">
          {isOld ? (
            <TooOld says="Receivers can be seen and changed here with a newer version." />
          ) : receivers.data ? (
            <>
              {receivers.data.length ? (
                <ul className="items">
                  {receivers.data.map(({ name, kind, inFile, problem }) => (
                    <li key={name}>
                      <LinkItem
                        {...open}
                        to="/machines/$id/alerts/receivers/$name"
                        params={{ id: machine.id, name }}
                        mark={<ProgramMark name={kind} inside={null} />}
                        name={clean(name)}
                        second={
                          <>
                            {[kindLabel(kind), inFile && 'in the config file'].filter(Boolean).join(', ')}
                            {problem === null ? null : (
                              <span className="alerts-fires critical alerts-broken">Does not work: {cleanText(problem, 300)}</span>
                            )}
                          </>
                        }
                        value={rules && <span className="quiet">{plural(rulesTo(rules, name).length, 'rule')}</span>}
                      />
                    </li>
                  ))}
                </ul>
              ) : (
                <>
                  <p>There is no receiver, so nobody gets a message.</p>
                  <ul className="items" aria-label="Kinds of receivers">
                    {KINDS.map((kind) => (
                      <li key={kind}>
                        <Item mark={<ProgramMark name={kind} inside={null} />} name={RECEIVERS[kind].label} second={RECEIVERS[kind].about} />
                      </li>
                    ))}
                  </ul>
                </>
              )}
              {may ? null : <NotAllowed right="alerts" />}
            </>
          ) : receivers.failed ? (
            <Failed text={said(receivers.failed)} onRetry={receivers.reload} />
          ) : online ? (
            <Waiting />
          ) : (
            <Nothing>Shows when the machine is back.</Nothing>
          )}
        </Section>
        {state.tooOldFor.includes('recording') ? null : (
          <Section title="When messages wait">
            <QuietHours />
          </Section>
        )}
      </div>
    </ListDetail>
  );
}
