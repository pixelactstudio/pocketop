import { createRootRoute, HeadContent, Outlet, Scripts } from "@tanstack/react-router";
import { RootProvider } from "fumadocs-ui/provider/tanstack";
import { Consent } from "#/components/Consent";
import { StaticSearch } from "#/components/Search";
import { SITE } from "#/lib/site";
import appCss from "#/styles/app.css?url";

const TITLE = "Pocketop: the featherweight system monitor with a perfect memory";
const DESCRIPTION =
  "A tiny system monitor for Linux and Windows. A year of history, alerts, an Android app, and a terminal interface that you can replace. No accounts, no cloud.";

export const Route = createRootRoute({
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1" },
      { title: TITLE },
      { name: "description", content: DESCRIPTION },
      { property: "og:title", content: TITLE },
      { property: "og:description", content: DESCRIPTION },
      { property: "og:image", content: `${SITE}/preview.png` },
      { name: "twitter:card", content: "summary_large_image" },
    ],
    links: [
      { rel: "stylesheet", href: appCss },
      { rel: "icon", type: "image/svg+xml", href: "/icon.svg" },
      { rel: "apple-touch-icon", href: "/apple-touch-icon.png" },
    ],
  }),
  component: Root,
});

function Root() {
  return (
    <html lang="en" suppressHydrationWarning>
      <head>
        <HeadContent />
      </head>
      <body className="flex min-h-screen flex-col">
        <RootProvider search={{ SearchDialog: StaticSearch }} theme={{ disableTransitionOnChange: false }}>
          <Consent />
          <Outlet />
        </RootProvider>
        <Scripts />
      </body>
    </html>
  );
}
