import { useState } from "react";
import { useShell } from "#/lib/platform";
import { type Channel, installCommand, type Shell } from "#/lib/site";

const SHELLS: [Shell, string][] = [
  ["sh", "Linux and macOS"],
  ["powershell", "Windows"],
];

/** The install command, with a choice of the system and a button that copies it. */
export function Command({ channel = "stable" }: { channel?: Channel }) {
  const [shell, setShell] = useShell();
  const [copied, setCopied] = useState(false);
  const command = installCommand(shell, channel);

  async function copy() {
    await navigator.clipboard.writeText(command);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  }

  return (
    <div>
      <div className="-ml-1 flex" role="group" aria-label="System">
        {SHELLS.map(([name, label]) => (
          <button
            key={name}
            type="button"
            aria-pressed={shell === name}
            onClick={() => setShell(name)}
            className="chip"
          >
            {label}
          </button>
        ))}
      </div>
      <div className="mt-3 flex items-stretch rounded-2xl bg-raised">
        <code className="min-w-0 flex-1 self-center py-4 pl-4 font-mono text-[0.8125rem] wrap-anywhere">{command}</code>
        <button
          type="button"
          onClick={copy}
          className="min-w-18 shrink-0 cursor-pointer rounded-2xl px-4 text-sm font-semibold hover:text-accent"
        >
          <span aria-live="polite">{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
      <p className="mt-3 text-sm text-quiet">
        {shell === "sh"
          ? "Installs the program and the agent, and asks for your password with sudo."
          : "Installs the program and the agent. Run it in PowerShell as administrator."}
      </p>
    </div>
  );
}
