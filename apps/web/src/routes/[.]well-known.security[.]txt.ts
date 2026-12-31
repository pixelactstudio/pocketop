import { createFileRoute } from "@tanstack/react-router";
import { asText } from "#/lib/markdown";
import { GITHUB, SITE } from "#/lib/site";

const DAYS = 360;

/** Where to report a vulnerability, see https://securitytxt.org. Each deployment moves the date on. */
export const Route = createFileRoute("/.well-known/security.txt")({
  server: {
    handlers: {
      GET: () =>
        asText(`Contact: ${GITHUB}/security/advisories/new
Contact: mailto:hello@pixelactstudio.com
Expires: ${new Date(Date.now() + DAYS * 86_400_000).toISOString()}
Preferred-Languages: en
Canonical: ${SITE}/.well-known/security.txt
Policy: ${GITHUB}/blob/main/SECURITY.md
`),
    },
  },
});
