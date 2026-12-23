import { useState } from "react";
import { type Channel, installCommand, type Shell } from "#/lib/site";

const SHELLS: [Shell, string][] = [
  ["sh", "Linux and macOS"],
  ["powershell", "Windows"],
];

/** The install command, with a choice of the system and a button that copies it. */
export function Command({ channel = "stable" }: { channel?: Channel }) {
  const [shell, setShell] = useState<Shell>("sh");
  const [copied, setCopied] = useState(false);
  const command = installCommand(shell, channel);

  async function copy() {
    await navigator.clipboard.writeText(command);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  }

  return (
    <div>
      <div className="flex gap-5 text-sm" role="group" aria-label="System">
        {SHELLS.map(([name, label]) => (
          <button
            key={name}
            type="button"
            aria-pressed={shell === name}
            onClick={() => setShell(name)}
            className="min-h-11 cursor-pointer border-b-2 border-transparent text-fd-muted-foreground hover:text-fd-foreground aria-pressed:border-fd-primary aria-pressed:text-fd-foreground"
          >
            {label}
          </button>
        ))}
      </div>
      <div className="mt-3 flex items-stretch rounded-lg border bg-fd-card">
        <code className="min-w-0 flex-1 overflow-x-auto px-4 py-3.5 font-mono text-sm whitespace-pre">
          {command}
        </code>
        <button
          type="button"
          onClick={copy}
          className="min-w-20 shrink-0 cursor-pointer rounded-r-lg border-l px-4 text-sm font-medium hover:bg-fd-accent"
        >
          <span aria-live="polite">{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
      <p className="mt-3 text-sm text-fd-muted-foreground">
        {shell === "sh"
          ? "Installs the program and the agent, and asks for your password with sudo."
          : "Installs the program and the agent. Run it in PowerShell as administrator."}
      </p>
    </div>
  );
}
