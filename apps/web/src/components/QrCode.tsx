import { encode } from "uqr";

/** Always dark on white, whatever the theme: some cameras cannot read it the other way round. */
export function QrCode({ text, label, className = "" }: { text: string; label: string; className?: string }) {
  const { data, size } = encode(text, { border: 0 });
  const path = data
    .flatMap((row, y) => row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : "")))
    .join("");
  return (
    <div className={`rounded-3xl bg-white p-4 ${className}`}>
      <svg viewBox={`0 0 ${size} ${size}`} shapeRendering="crispEdges" role="img" aria-label={label} className="block w-full">
        <path d={path} fill="#161616" />
      </svg>
    </div>
  );
}
