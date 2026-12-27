import { useState } from "react";
import { track } from "#/lib/telemetry";

/** Something for the terminal, with a button that copies it. Long lines scroll and fade out, or wrap. */
export function Copy({ text, label, wrap = false }: { text: string; label?: string; wrap?: boolean }) {
  const [copied, setCopied] = useState(false);

  async function copy() {
    await navigator.clipboard.writeText(text);
    // Which command of this website, and nothing more.
    track("copied", { label: label ?? text });
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  }

  return (
    <div className="flex items-start rounded-2xl bg-raised">
      <code
        className={`min-w-0 flex-1 py-4 pr-4 pl-4 text-left font-mono text-[0.8125rem] ${wrap ? "wrap-anywhere whitespace-pre-wrap" : "overflow-x-auto mask-r-from-[calc(100%-1rem)] whitespace-pre [scrollbar-width:none]"}`}
      >
        <span key={text} className="swap">
          {text}
        </span>
      </code>
      <button
        type="button"
        onClick={copy}
        aria-label={label}
        className="min-h-13 min-w-16 shrink-0 cursor-pointer rounded-2xl pr-4 text-right text-sm font-semibold hover:text-accent"
      >
        <span aria-live="polite">
          <span key={String(copied)} className="swap">
            {copied ? "Copied" : "Copy"}
          </span>
        </span>
      </button>
    </div>
  );
}
