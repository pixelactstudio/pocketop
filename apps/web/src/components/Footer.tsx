import { Link } from "@tanstack/react-router";
import { GITHUB } from "#/lib/site";

export function Footer() {
  return (
    <footer className="mt-auto border-t">
      <div className="mx-auto flex w-full max-w-(--fd-layout-width) flex-wrap items-center justify-between gap-x-8 gap-y-3 px-4 py-8 text-sm text-fd-muted-foreground">
        <p>Free software under the GPL-3.0</p>
        <nav aria-label="Footer" className="flex flex-wrap gap-x-6 gap-y-2 [&>a]:py-1 [&>a:hover]:text-fd-foreground">
          <Link to="/download">Download</Link>
          <Link to="/docs/$" params={{ _splat: "" }}>
            Docs
          </Link>
          <a href={GITHUB}>Source</a>
          <a href={`${GITHUB}/issues`}>Report a problem</a>
        </nav>
      </div>
    </footer>
  );
}
