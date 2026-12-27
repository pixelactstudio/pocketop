import { useEffect, useState } from "react";
import type { Shell } from "#/lib/site";

/** The shell of this computer, once the page runs in a browser. */
export function useShell() {
  const state = useState<Shell>("sh");
  const [, setShell] = state;
  useEffect(() => {
    if (navigator.userAgent.includes("Windows")) setShell("powershell");
  }, [setShell]);
  return state;
}
