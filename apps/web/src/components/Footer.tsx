import { Link } from "@tanstack/react-router";
import { GITHUB } from "#/lib/site";

const DOCS = [
  ["Install", "install"],
  ["Terminal interface", "tui"],
  ["Android app", "android"],
  ["Alerts", "alerts"],
] as const;

export function Footer() {
  return (
    <footer className="mt-auto bg-stage text-sm text-quiet">
      <div className="wrap flex flex-wrap justify-between gap-x-16 gap-y-10 border-t border-line py-14 [&_a]:py-1.5 [&_a:hover]:text-text">
        <p className="max-w-[34ch]">
          <span className="block font-semibold text-text">Pocketop</span>
          <span className="mt-1.5 block">
            Free software under the GPL-3.0. No accounts, no cloud, and nothing is sent to its authors.
          </span>
        </p>
        <nav aria-label="Footer" className="grid grid-cols-2 gap-x-16">
          <div className="flex flex-col">
            {DOCS.map(([text, page]) => (
              <Link key={page} to="/docs/$" params={{ _splat: page }}>
                {text}
              </Link>
            ))}
          </div>
          <div className="flex flex-col">
            <Link to="/download">Download</Link>
            <a href={GITHUB}>Source</a>
            <a href={`${GITHUB}/releases`}>Releases</a>
            <a href={`${GITHUB}/issues`}>Report a problem</a>
          </div>
        </nav>
      </div>
    </footer>
  );
}
