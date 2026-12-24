const FILES = import.meta.glob<string>("../images/icons/*.svg", { eager: true, query: "?url", import: "default" });

/** A mark in the color of the text, or the first letter when there is no picture. */
export function Icon({ name, className = "size-5" }: { name: string; className?: string }) {
  const file = FILES[`../images/icons/${name}.svg`];
  if (!file) return <span aria-hidden="true">{name[0]!.toUpperCase()}</span>;
  return (
    <span
      aria-hidden="true"
      className={`block shrink-0 bg-current mask-contain mask-center mask-no-repeat ${className}`}
      style={{ maskImage: `url("${file}")` }}
    />
  );
}

/** The plate that a mark stands on in a list. */
export function Plate({ name }: { name: string }) {
  return (
    <span className="grid size-11 shrink-0 place-items-center rounded-xl bg-raised font-semibold">
      <Icon name={name} />
    </span>
  );
}
