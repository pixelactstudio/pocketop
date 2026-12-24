import { useState } from "react";
import { Chips } from "#/components/Chips";
import { useShell } from "#/lib/platform";
import { type Channel, installCommand, type Shell } from "#/lib/site";

const SHELLS: [Shell, string][] = [
  ["sh", "Linux and macOS"],
  ["powershell", "Windows"],
];

/** The install command, with a choice of the system and a button that copies it. */
export function Command({ channel = "stable", center = false }: { channel?: Channel; center?: boolean }) {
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
      <Chips
        label="System"
        options={SHELLS}
        value={shell}
        onChange={setShell}
        className={center ? "justify-center" : "-ml-1"}
      />
      <div className="mt-3 flex items-center rounded-2xl bg-raised">
        {/* Always one line. Where it does not fit, it scrolls and fades out. */}
        <code className="min-w-0 flex-1 overflow-x-auto mask-r-from-[calc(100%-1rem)] py-4 pr-4 pl-4 text-left font-mono text-[0.8125rem] whitespace-nowrap [scrollbar-width:none]">
          <span key={command} className="swap">
            {command}
          </span>
        </code>
        <button
          type="button"
          onClick={copy}
          className="min-h-12 min-w-16 shrink-0 cursor-pointer rounded-2xl pr-4 text-right text-sm font-semibold hover:text-accent"
        >
          <span aria-live="polite">
            <span key={String(copied)} className="swap">
              {copied ? "Copied" : "Copy"}
            </span>
          </span>
        </button>
      </div>
      <p className="mt-3 text-sm text-quiet">
        <span key={shell} className="swap">
          {shell === "sh"
            ? "Installs the program and the agent, and asks for your password with sudo."
            : "Installs the program and the agent. Run it in PowerShell as administrator."}
        </span>
      </p>
    </div>
  );
}
