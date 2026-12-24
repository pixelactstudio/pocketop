/** A picture of the app, 412 by 917, in the outline of a phone. */
export function Phone({ src, alt, className = "" }: { src: string; alt: string; className?: string }) {
  return (
    <div className={`shrink-0 rounded-[2.9rem] bg-[#050505] p-2 ring-1 ring-[#4a4a4a] ${className}`}>
      <img src={src} alt={alt} width={412} height={917} loading="lazy" className="w-full rounded-[2.4rem]" draggable={false} />
    </div>
  );
}
