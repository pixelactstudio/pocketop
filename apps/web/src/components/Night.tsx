/** Where the stars stand, in percent, and how large they are. The same for everyone and at every visit. */
const STARS = Array.from({ length: 90 }, (_, index) => {
  const part = (step: number) => (index * step) % 1;
  return { x: part(0.618034) * 100, y: part(0.754878) ** 1.4 * 100, size: 1 + Math.round(part(0.569841) * 20) / 10 };
  // None behind the title and its text, where they look like full stops, and none in front of the moon.
}).filter(({ x, y }) => !(x < 66 && y > 10 && y < 39));

/** The sky behind the page while it shows the nightly builds. */
export function Night() {
  return (
    <div aria-hidden="true" className="night-sky">
      {STARS.map(({ x, y, size }, index) => (
        <span
          key={index}
          // On small screens, the text and the moon take the whole width.
          className={`${index % 4 === 0 ? "twinkle" : ""} ${y > 10 && y < 50 ? "max-sm:hidden" : ""}`}
          style={{
            left: `${x}%`,
            top: `${y}%`,
            width: size,
            height: size,
            opacity: 0.25 + size * 0.2,
            animationDelay: `${-index * 0.7}s`,
          }}
        />
      ))}
      <Moon className="absolute top-20 right-[6%] w-20 text-[#ddd6ff] drop-shadow-[0_0_2.5rem_#8b7bff] md:top-24 md:right-[36%] md:w-28" />
    </div>
  );
}

export function Moon({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" className={className}>
      <path d="M20.6 14.9A9 9 0 0 1 9.100 3.400a9 9 0 1 0 11.500 11.500Z" />
    </svg>
  );
}
