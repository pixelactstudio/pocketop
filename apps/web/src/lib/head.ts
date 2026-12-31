import { SITE } from "#/lib/site";

/** What search engines and the preview of a shared link show of a page. `path` is the one address that counts. */
export const headOf = (path: string, title: string, description?: string) => ({
  meta: [
    { title },
    { name: "description", content: description },
    { property: "og:title", content: title },
    { property: "og:description", content: description },
    { property: "og:url", content: SITE + path },
  ],
  links: [{ rel: "canonical", href: SITE + path }],
});
