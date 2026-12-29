/** Where the stars stand, in percent, and how large they are. The same for everyone and at every visit. */
const STARS = Array.from({ length: 90 }, (_, index) => {
  const part = (step: number) => (index * step) % 1;
  return { x: part(0.618034) * 100, y: part(0.754878) ** 1.4 * 100, size: 1 + Math.round(part(0.569841) * 20) / 10 };
  // None behind the title and its text, where they look like full stops, and none in front of the moon.
}).filter(({ x, y }) => !(x < 66 && y > 10 && y < 39));

/** Where a star falls, and how many seconds after the page came. Above the text, or right of it. */
const SHOOTING = [
  { left: "92%", top: "7%", delay: 2 },
  { left: "58%", top: "3%", delay: 6.5 },
  { left: "104%", top: "16%", delay: 10 },
];

/** The sky behind the page while it shows the nightly builds. */
export function Night() {
  return (
    <div aria-hidden="true" className="night-sky">
      <div className="glow" />
      <div className="glow" />
      {STARS.map(({ x, y, size }, index) => (
        <span
          key={index}
          // On small screens, the text and the moon take the whole width.
          className={`star ${index % 2 ? "" : "twinkle"} ${y > 10 && y < 50 ? "max-sm:hidden" : ""}`}
          style={{
            left: `${x}%`,
            top: `${y}%`,
            width: size,
            height: size,
            opacity: 0.25 + size * 0.2,
            animationDelay: `${-index * 0.7}s`,
            animationDuration: `${3 + (index % 5)}s`,
          }}
        />
      ))}
      {SHOOTING.map(({ left, top, delay }) => (
        <span key={left} className="shooting" style={{ left, top, animationDelay: `${delay}s` }} />
      ))}
      <div className="moon top-20 right-[6%] w-20 md:top-24 md:right-[36%] md:w-28">
        <div className="halo" />
        <svg viewBox="0 0 24 24" fill="#ddd6ff">
          <path d="M20.6 14.9A9 9 0 0 1 9.1 3.4a9 9 0 1 0 11.5 11.5Z" />
        </svg>
      </div>
    </div>
  );
}
