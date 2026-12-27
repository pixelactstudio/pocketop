import collected from "@pocketop/telemetry/collected.json";
import { Link } from "@tanstack/react-router";
import { useEffect } from "react";
import { EVERYTHING, NOTHING } from "#/lib/consent";
import { choose, seen, start, useTelemetry } from "#/lib/telemetry";

/**
 * The question about usage data and crash reports, or where they are on by default, the notice. It comes
 * first for the keyboard and sticks to the bottom of the window, without covering the end of the page.
 */
export function Consent() {
  const { prompt } = useTelemetry();
  useEffect(() => void start(), []);
  if (!prompt) return null;
  const asks = prompt === "question";
  const answer = (choice: () => void) => () => {
    // The buttons go away, and the keyboard goes on with the page.
    const page = document.querySelector("main");
    page?.setAttribute("tabindex", "-1");
    page?.focus({ preventScroll: true });
    choice();
  };
  return (
    <section
      aria-label="Usage data and crash reports"
      // Not itself recorded: the click that turns it off stays here.
      className="consent ph-no-capture swap sticky bottom-0 z-30 order-last max-h-[80dvh] overflow-y-auto border-t border-line bg-sheet text-text"
    >
      <div className="wrap flex flex-wrap items-center justify-between gap-x-10 gap-y-3 py-4">
        <div className="max-w-[75ch] text-sm text-pretty">
          <p className="text-base font-semibold">{asks ? collected.question : collected.notice}</p>
          <p className="mt-1 text-quiet">
            {collected.why} {collected.safe}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <button type="button" onClick={answer(asks ? () => choose(EVERYTHING) : seen)} className="button min-w-32">
            {asks ? "Allow" : "OK"}
          </button>
          <button type="button" onClick={answer(() => choose(NOTHING))} className="button min-w-32">
            {asks ? "No thanks" : "Turn off"}
          </button>
          <Link to="/privacy" className="link py-3 text-sm">
            What is collected
          </Link>
        </div>
      </div>
    </section>
  );
}
