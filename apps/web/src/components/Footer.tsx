import { Link } from "@tanstack/react-router";
import { Mark } from "#/lib/layout";
import { GITHUB } from "#/lib/site";

const DOCS = [
  ["Install", "install"],
  ["Terminal interface", "tui"],
  ["Android app", "android"],
  ["Alerts", "alerts"],
] as const;

const LABS = "https://damnlabs.com";
const STUDIO = "https://pixelactstudio.com";

export function Footer() {
  return (
    <footer className="mt-auto bg-stage text-sm text-quiet">
      <div className="wrap flex flex-wrap justify-between gap-x-16 gap-y-10 py-14 [&_a:hover]:text-text">
        <div className="max-w-[38ch] space-y-3">
          <p className="flex items-center gap-2.5 text-base font-semibold text-text">
            <Mark />
            Pocketop
          </p>
          <p>Free software under the GPL-3.0. No accounts, no cloud.</p>
          <p>
            Built by{" "}
            <a href={LABS} className="font-medium text-text underline underline-offset-4">
              Damn Labs
            </a>
            , a{" "}
            <a href={STUDIO} className="font-medium text-text underline underline-offset-4">
              Pixelact Studio
            </a>{" "}
            product.
          </p>
        </div>
        <nav aria-label="Footer" className="grid grid-cols-2 gap-x-16 gap-y-10 sm:grid-cols-3 [&_a]:py-1.5">
          <div className="flex flex-col">
            <p className="py-1.5 font-medium text-text">Docs</p>
            {DOCS.map(([text, page]) => (
              <Link key={page} to="/docs/$" params={{ _splat: page }}>
                {text}
              </Link>
            ))}
          </div>
          <div className="flex flex-col">
            <p className="py-1.5 font-medium text-text">Open source</p>
            <Link to="/download">Download</Link>
            <Link to="/faces">Faces</Link>
            <a href={GITHUB}>Source</a>
            <a href={`${GITHUB}/releases`}>Releases</a>
            <a href={`${GITHUB}/issues`}>Report a problem</a>
            <Link to="/privacy">Privacy</Link>
          </div>
          <div className="flex flex-col">
            <p className="py-1.5 font-medium text-text">Damn Labs</p>
            <a href={LABS}>Damn Labs</a>
            <a href="https://commitscape.com">Commitscape</a>
            <a href="https://hexlode.damnlabs.com">Hexlode</a>
            <a href="https://envsift.damnlabs.com">EnvSift</a>
            <a href={STUDIO}>Pixelact Studio</a>
          </div>
        </nav>
      </div>
    </footer>
  );
}
