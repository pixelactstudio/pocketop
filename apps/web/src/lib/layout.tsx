import type { BaseLayoutProps } from "fumadocs-ui/layouts/shared";
import { GITHUB } from "#/lib/site";

export function baseOptions(): BaseLayoutProps {
  return {
    nav: {
      title: (
        <>
          <Bars /> Pocketop
        </>
      ),
    },
    githubUrl: GITHUB,
    links: [
      { text: "Download", url: "/download" },
      { text: "Frontends", url: "/frontends" },
      { text: "Docs", url: "/docs", active: "nested-url" },
    ],
  };
}

/** The mark of the app icon. */
function Bars() {
  return (
    <svg viewBox="296 316 432 360" className="h-4 w-auto" fill="none" strokeLinecap="round" strokeWidth="72" aria-hidden="true">
      <path className="stroke-fd-primary" d="M332 640v-96M452 640v-216M692 640v-152" />
      <path stroke="currentColor" d="M572 640v-288" />
    </svg>
  );
}
