// The settings of this browser, behind the button of the top bar. Those of one machine are under its
// tab "Settings".
import { clean } from '@pocketop/client/check.ts';
import { CURRENCIES } from '@pocketop/client/energy.ts';

import { useApp } from '../context.ts';
import { session } from '../login.ts';
import { Head } from '../machines/head.tsx';
import '../machines/machines.css';
import { Segmented } from '../parts/controls.tsx';
import { NumberField } from '../parts/form.tsx';
import { Section } from '../parts/page.tsx';
import { Facts, LinkItem } from '../parts/rows.tsx';
import { Command } from '../parts/states.tsx';
import { type Scale, setScale, setTheme, type Theme, usePrice, useScale, useTheme } from '../prefs.ts';
import { useMachine, useStatus } from '../use.ts';
import './settings.css';
import { LINK_COMMAND } from '../words.ts';

const THEMES: Record<Theme, string> = { system: 'As the system', dark: 'Dark', light: 'Light' };
const SCALES: Record<Scale, string> = { C: '°C', F: '°F' };
const NOTHING = {};

export default function BrowserSettings() {
  const theme = useTheme();
  const scale = useScale();
  const { price, keep, cost } = usePrice();
  const { connection, state } = useMachine('this', NOTHING);
  const status = useStatus(connection, state.status === 'online');
  const { owner } = useApp();
  return (
    <div className="machines-wrap">
      <Head title="Settings" second="Of this browser. Each machine has its own under its tab Settings." />
      <div className="sheet settings-browser">
        <div className="settings-column">
          <Section title="Appearance">
            <div className="settings-choice">
              <span>Theme</span>
              <Segmented label="Theme" options={THEMES} value={theme} onChange={setTheme} />
            </div>
            <div className="settings-choice">
              <span>Temperature</span>
              <Segmented label="Temperature" options={SCALES} value={scale} onChange={setScale} />
            </div>
          </Section>
          <Section title="Your devices">
            <ul className="items">
              <li>
                <LinkItem to="/settings/devices" icon="device" name="Devices" second="See what gets into your machines, and remove one everywhere" />
              </li>
              <li>
                <LinkItem to="/share" icon="scan" name="Show on another device" second="One code for all your machines" />
              </li>
            </ul>
          </Section>
          <Section title="Electricity">
            <form className="form" onSubmit={(event) => event.preventDefault()}>
              <NumberField
                label="Price of 1 kWh"
                hint="The page Power of a machine then shows what its energy costs."
                error={price.text && !cost ? 'Write a price such as 0.30.' : null}
                maxLength={12}
                value={price.text}
                onChange={(text) => keep({ ...price, text })}
                unit={price.currency}
                units={CURRENCIES}
                onUnit={(currency) => keep({ ...price, currency })}
              />
            </form>
          </Section>
        </div>
        <div className="settings-column">
          {/* A device of the owner gets in again at once, so signing out would mean nothing. */}
          {owner ? null : (
            <Section title="Sign-in">
              <p className="quiet">Signing out takes the access of this browser away. To come back, open a new link from this command:</p>
              <Command text={LINK_COMMAND} />
              <div className="actions">
                <button className="button" onClick={() => void session.signOut()}>
                  Sign out
                </button>
              </div>
            </Section>
          )}
          <Section title="Pocketop">
            <Facts
              rows={[
                !!status && ['Version on this computer', clean(status.version)],
                [
                  'Licences',
                  <a className="settings-link" href="/licenses.txt" target="_blank" rel="noreferrer">
                    Simple Icons, Lucide, Geist
                  </a>,
                ],
              ]}
            />
          </Section>
        </div>
      </div>
    </div>
  );
}
