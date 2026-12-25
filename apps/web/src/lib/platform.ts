import { useEffect, useState } from "react";
import type { Shell, System } from "#/lib/site";

/** The shell of this computer, once the page runs in a browser. */
export function useShell() {
  const state = useState<Shell>("sh");
  const [, setShell] = state;
  useEffect(() => {
    if (navigator.userAgent.includes("Windows")) setShell("powershell");
  }, [setShell]);
  return state;
}

/** The system of this computer, once the page runs in a browser. */
export function useSystem() {
  const state = useState<System>("linux");
  const [, setSystem] = state;
  useEffect(() => {
    if (navigator.userAgent.includes("Windows")) setSystem("windows");
    else if (navigator.userAgent.includes("Mac")) setSystem("macos");
  }, [setSystem]);
  return state;
}
