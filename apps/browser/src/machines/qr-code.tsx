// A link as a QR code, dark on white in both themes, with the light margin that a scanner needs.
import { qr } from '@pocketop/client/qr.ts';
import { useMemo } from 'react';

const MARGIN = 4;

export function QrCode({ text, label }: { text: string; label: string }) {
  const modules = useMemo(() => qr(text), [text]);
  if (!modules) return <p role="alert">This is too much for one code. Copy the link instead, or choose fewer machines.</p>;
  const size = modules.length + 2 * MARGIN;
  const path = modules
    .flatMap((row, y) => row.map((dark, x) => (dark ? `M${x + MARGIN} ${y + MARGIN}h1v1h-1z` : '')))
    .join('');
  return (
    <svg
      className="machines-qr"
      // Four pixels for a module where there is room, so that a large code can still be scanned.
      style={{ maxWidth: Math.max(360, size * 4) }}
      viewBox={`0 0 ${size} ${size}`}
      shapeRendering="crispEdges"
      role="img"
      aria-label={label}
    >
      <rect width={size} height={size} fill="#fff" />
      <path d={path} fill="#000" />
    </svg>
  );
}
