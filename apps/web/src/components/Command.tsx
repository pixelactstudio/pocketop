import { Chips } from "#/components/Chips";
import { Copy } from "#/components/Copy";
import { useShell } from "#/lib/platform";
import { type Channel, installCommand, type Shell } from "#/lib/site";

const SHELLS: [Shell, string][] = [
  ["sh", "Linux and macOS"],
  ["powershell", "Windows"],
];

/** The install command, with a choice of the system and a button that copies it. */
export function Command({ channel = "stable", center = false }: { channel?: Channel; center?: boolean }) {
  const [shell, setShell] = useShell();
  return (
    <div>
      <Chips
        label="System"
        options={SHELLS}
        value={shell}
        onChange={setShell}
        className={center ? "justify-center" : "-ml-1"}
      />
      <div className="mt-3">
        <Copy text={installCommand(shell, channel)} />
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
