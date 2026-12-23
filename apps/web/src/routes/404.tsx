import { createFileRoute } from "@tanstack/react-router";
import { NotFound } from "#/components/NotFound";

/** Hosts of static files show this page for every address that does not exist. */
export const Route = createFileRoute("/404")({ component: NotFound });
