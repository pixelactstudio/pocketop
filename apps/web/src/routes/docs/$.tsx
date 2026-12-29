import { createFileRoute, notFound } from "@tanstack/react-router";
import { createServerFn } from "@tanstack/react-start";
import { staticFunctionMiddleware } from "@tanstack/start-static-server-functions";
import { DocsBody, DocsDescription, DocsPage, DocsTitle } from "fumadocs-ui/layouts/docs/page";
import { Suspense, use } from "react";
import { PageActions } from "#/components/Assistants";
import { components } from "#/components/mdx";
import { docs, source } from "#/lib/source";

const pageOf = createServerFn({ method: "GET" })
  .validator((slugs: string[]) => slugs)
  .middleware([staticFunctionMiddleware])
  .handler(async ({ data: slugs }) => {
    const page = source.getPage(slugs);
    if (!page) throw notFound();
    return { path: page.path, title: page.data.title, description: page.data.description };
  });

export const Route = createFileRoute("/docs/$")({
  component: Page,
  loader: async ({ params }) => {
    const data = await pageOf({ data: params._splat?.split("/").filter(Boolean) ?? [] });
    await docs.getPage(data.path)?.preload();
    return data;
  },
  head: ({ loaderData }) => ({
    meta: loaderData
      ? [
          { title: `${loaderData.title} · Pocketop` },
          { name: "description", content: loaderData.description },
        ]
      : [],
  }),
});

function Content({ path }: { path: string }) {
  const page = docs.getPage(path);
  if (!page) throw notFound();
  const { toc } = use(page.load());
  const MDX = page.body;
  return (
    <DocsPage toc={toc}>
      <header className="grid items-center gap-x-6 gap-y-3 border-b pb-6 md:grid-cols-[minmax(0,1fr)_auto]">
        <DocsTitle>{page.title}</DocsTitle>
        <DocsDescription className="mb-1 text-pretty md:col-span-full md:row-start-2 md:mb-0">{page.description}</DocsDescription>
        <PageActions path={path} />
      </header>
      <DocsBody>
        <MDX components={components} />
      </DocsBody>
    </DocsPage>
  );
}

function Page() {
  const { path } = Route.useLoaderData();
  return (
    <Suspense>
      <Content path={path} />
    </Suspense>
  );
}
