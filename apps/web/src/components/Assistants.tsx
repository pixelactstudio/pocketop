import { MarkdownCopyButton } from "fumadocs-ui/layouts/docs/page";
import { buttonVariants } from "fumadocs-ui/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "fumadocs-ui/components/ui/popover";
import { Icon } from "#/components/Icon";
import { GITHUB, SITE } from "#/lib/site";

/** Opens a new chat with this text in it. Nothing is sent before the person does that. */
export const ASSISTANTS = [
  {
    name: "ChatGPT",
    icon: "openai",
    open: (prompt: string) => `https://chatgpt.com/?${new URLSearchParams({ prompt, hints: "search" })}`,
  },
  {
    name: "Claude",
    icon: "claude",
    open: (prompt: string) => `https://claude.ai/new?${new URLSearchParams({ q: prompt })}`,
  },
];

/** What one can do with a page of the docs, besides reading it. The path is that of its file. */
export function PageActions({ path }: { path: string }) {
  // Always the public address: an assistant cannot open a preview or this computer.
  const prompt = `Read ${SITE}/docs/${path}, I want to ask questions about it.`;
  const items = [
    ...ASSISTANTS.map(({ name, icon, open }) => ({ text: `Open in ${name}`, icon, href: open(prompt) })),
    { text: "View as Markdown", icon: "markdown", href: `/docs/${path}` },
    { text: "Open in GitHub", icon: "github", href: `${GITHUB}/blob/main/docs/${path}` },
  ];
  return (
    <div className="flex shrink-0 items-center gap-2">
      <MarkdownCopyButton markdownUrl={`/docs/${path}`} />
      <Popover>
        <PopoverTrigger className={`${buttonVariants({ variant: "secondary", size: "sm" })} gap-1.5`}>
          Open in
          <svg viewBox="0 0 12 8" className="w-2.5 text-fd-muted-foreground" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="m1.5 1.75 4.5 4.5 4.5-4.5" />
          </svg>
        </PopoverTrigger>
        <PopoverContent align="end" className="flex flex-col">
          {items.map(({ text, icon, href }) => (
            <a
              key={text}
              href={href}
              target="_blank"
              rel="noreferrer noopener"
              className="flex min-h-10 items-center gap-2.5 rounded-lg px-2 text-sm hover:bg-fd-accent hover:text-fd-accent-foreground"
            >
              <Icon name={icon} className="size-4" />
              {text}
            </a>
          ))}
        </PopoverContent>
      </Popover>
    </div>
  );
}
