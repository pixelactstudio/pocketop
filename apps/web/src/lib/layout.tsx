import type { BaseLayoutProps } from "fumadocs-ui/layouts/shared";
import { GITHUB } from "#/lib/site";

export function baseOptions(): BaseLayoutProps {
  return {
    nav: {
      title: (
        <>
          <Mark /> Pocketop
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

/** The mark in the colors of the theme. */
export function Mark() {
  return (
    <svg viewBox="0 0 48 48" className="size-4.5 *:transition-[fill] *:duration-450" aria-hidden="true">
      <path className="fill-mark-light" d="M18.962 0.535L2.205 34.049A24 24 0 0 1 18.962 0.535Z" />
      <path className="fill-mark" d="M23.701 0.002A24 24 0 0 1 35.618 3L14.171 45.895A24 24 0 0 1 4.622 38.159Z" />
      <path className="fill-mark-deep" d="M38.97 5.241A24 24 0 0 1 17.975 47.231Z" />
    </svg>
  );
}
