import defaultComponents from "fumadocs-ui/mdx";
import type { ComponentProps } from "react";
import { Mermaid } from "#/components/Mermaid";

const { a: Link, ...others } = defaultComponents;

export const components = {
  ...others,
  /** The docs link to each other as files, so that the links also work on GitHub. */
  a: ({ href, ...props }: ComponentProps<"a">) => (
    <Link href={href?.replace(/^([\w-]+)\.md(?=#|$)/, "/docs/$1")} {...props} />
  ),
  Mermaid,
};
