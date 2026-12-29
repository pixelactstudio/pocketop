// What both screens draw: icons, the logo, the ring of a machine, the marks of programs and systems.
import { ICONS, type IconName } from '@pocketop/client/icons.ts';
import { isLongterm, shortKernel } from '@pocketop/client/kernels.ts';
import { markOf, SIGN_OF, type Fallback, type Kind } from '@pocketop/client/kinds.ts';
import { Fragment, useSyncExternalStore } from 'react';

export function Icon({ name, size = 20, className = '' }: { name: IconName; size?: number; className?: string }) {
  const line = size >= 24 ? 1.8 : size >= 18 ? 1.6 : 1.5;
  return (
    <svg
      className={`icon ${className}`}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={(line * 24) / size}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={ICONS[name]} />
    </svg>
  );
}

const BARS = [
  'M18.962 0.535L2.205 34.049A24 24 0 0 1 18.962 0.535Z',
  'M23.701 0.002A24 24 0 0 1 35.618 3L14.171 45.895A24 24 0 0 1 4.622 38.159Z',
  'M38.97 5.241A24 24 0 0 1 17.975 47.231Z',
];

export const LogoMark = ({ size, one = false }: { size: number; one?: boolean }) => (
  <svg width={size} height={size} viewBox="0 0 48 48" aria-hidden="true">
    {BARS.map((d, i) => (
      <path key={i} d={d} fill={`var(${one ? '--mark' : `--logo${i + 1}`})`} />
    ))}
  </svg>
);

// The logos are large, so they are a file of their own that is asked for after the first paint.
type Logos = typeof import('@pocketop/client/logos.ts');
let logos: Logos | null = null;
let asked = false;
const waiting = new Set<() => void>();

function subscribeLogos(listener: () => void) {
  waiting.add(listener);
  if (!asked) {
    asked = true;
    requestAnimationFrame(() =>
      setTimeout(async () => {
        logos = await import('@pocketop/client/logos.ts');
        for (const tell of waiting) tell();
      }),
    );
  }
  return () => waiting.delete(listener);
}

const useLogos = () => useSyncExternalStore(subscribeLogos, () => logos);

const Filled = ({ path, size }: { path: string | undefined; size: number }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <path d={path} />
  </svg>
);

/** Before the name of an operating system. Windows has no free logo, so it shows a laptop. */
export function SystemSign({ system }: { system: string }) {
  const found = useLogos();
  if (/windows/i.test(system)) return <Icon name="laptop" size={14} />;
  const names = Object.keys(found?.SYSTEMS ?? {}) as (keyof Logos['SYSTEMS'])[];
  const name = names.find((one) => system.toLowerCase().includes(one.toLowerCase())) ?? 'Linux';
  return <Filled path={found?.SYSTEMS[name]} size={14} />;
}

export function SystemLine({ system, kernel }: { system: string; kernel: string | null }) {
  return (
    <span className="sys">
      <SystemSign system={system} />
      <span className="os">{system}</span>
      {kernel ? (
        <span className="kernel">
          {shortKernel(kernel)}
          {isLongterm(kernel, system) ? (
            <abbr className="lts" title="long term support">
              LTS
            </abbr>
          ) : null}
        </span>
      ) : null}
    </span>
  );
}

/** Logos that are not 22 large: one that fills its square is smaller, a wide or thin one larger. */
const LOGO_SIZES: Record<string, number> = {
  ffmpeg: 20,
  tailscale: 20,
  docker: 24,
  mariadb: 24,
  minio: 24,
  ollama: 24,
  openjdk: 24,
  php: 24,
  postgresql: 24,
};

export function ProgramMark({ name, inside, kind }: { name: string; inside: string | null; kind?: Fallback }) {
  const found = useLogos();
  const token = markOf(name, inside, kind);
  return (
    <span className="mark">
      {token === 'pocketop' ? (
        <LogoMark size={24} one />
      ) : token.startsWith('.') ? (
        <span className="quiet">
          <Icon name={SIGN_OF[token.slice(1) as Kind]} />
        </span>
      ) : (
        <Filled path={found?.logoPath(token)} size={LOGO_SIZES[token] ?? 22} />
      )}
    </span>
  );
}

/** CPU now as a part of the whole machine, in percent. Blue, from 75 amber, from 90 red. */
export function Ring({ value, big = false }: { value: number | null; big?: boolean }) {
  const box = big ? 56 : 40;
  const stroke = big ? 4 : 3;
  const circle = { cx: box / 2, cy: box / 2, r: (box - stroke) / 2, fill: 'none', strokeWidth: stroke };
  const around = 2 * Math.PI * circle.r;
  const share = Math.min(1, Math.max(0, (value ?? 0) / 100));
  const color = share >= 0.9 ? 'critical' : share >= 0.75 ? 'warning-fill' : 'accent';
  return (
    <span className={`load-ring ${big ? 'big' : ''}`}>
      <svg width={box} height={box} aria-hidden="true">
        <circle {...circle} stroke="var(--track)" />
        {share > 0 ? (
          <circle
            {...circle}
            stroke={`var(--${color})`}
            strokeLinecap="round"
            strokeDasharray={`${share * around} ${around}`}
            transform={`rotate(-90 ${box / 2} ${box / 2})`}
          />
        ) : null}
      </svg>
      {value === null ? <i /> : <b>{Math.floor(value)}</b>}
    </span>
  );
}

/** At the ring of a machine where a rule fires. Critical is larger and has a mark, so not only colour. */
function AlertDot({ severity }: { severity: 'critical' | 'warning' }) {
  const isCritical = severity === 'critical';
  return (
    <svg className="alert-dot" width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
      <circle cx="10" cy="10" r={isCritical ? 10 : 8} className="ground" />
      <circle cx="10" cy="10" r={isCritical ? 7 : 5} fill={`var(--${isCritical ? 'critical' : 'warning-fill'})`} />
      {isCritical ? (
        <>
          <path d="M10 6.9V10.4" stroke="var(--on-badge-critical)" strokeWidth="1.8" strokeLinecap="round" />
          <circle cx="10" cy="13" r="1" fill="var(--on-badge-critical)" />
        </>
      ) : null}
    </svg>
  );
}

export const RingWithDot = (props: { value: number | null; big?: boolean; alert?: 'critical' | 'warning' }) => (
  <span className="ring-place">
    <Ring value={props.value} big={props.big} />
    {props.alert ? <AlertDot severity={props.alert} /> : null}
  </span>
);

/** A sentence in which a command stands between back quotes. */
export const Words = ({ text }: { text: string }) =>
  text.split('`').map((part, i) => (i % 2 ? <code key={i}>{part}</code> : <Fragment key={i}>{part}</Fragment>));
