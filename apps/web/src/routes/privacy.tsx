import collected from "@pocketop/telemetry/collected.json";
import { createFileRoute } from "@tanstack/react-router";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import type { ReactNode } from "react";
import { Footer } from "#/components/Footer";
import type { Consent } from "#/lib/consent";
import { headOf } from "#/lib/head";
import { baseOptions } from "#/lib/layout";
import { SITE } from "#/lib/site";
import { choose, useTelemetry } from "#/lib/telemetry";

export const Route = createFileRoute("/privacy")({
  component: Privacy,
  head: () =>
    headOf(
      "/privacy",
      "Privacy · Pocketop",
      "What Pocketop sends to its makers, why, and how to turn it off.",
    ),
});

const SWITCHES: [keyof Consent, string][] = [
  ["usage", "Usage data"],
  ["crashes", "Crash reports"],
];

const SOURCES: Record<string, string> = { service: "the program", app: "the Android app", website: "this website" };

const MAIL = "hello@pixelactstudio.com";

function Privacy() {
  const { number } = useTelemetry();
  return (
    <HomeLayout {...baseOptions()}>
      <div className="wrap max-w-4xl pt-12 pb-24 md:pt-20">
        <h1 className="text-5xl leading-none font-semibold tracking-[-0.045em] md:text-7xl">Privacy</h1>
        <p className="lead mt-6">
          Pocketop sends usage data and crash reports to its makers. Here is what, why, and how to turn it off.
        </p>
        <p className="mt-4 text-quiet">
          For the program and the app, this is about version 0.2.0 and later. Earlier versions send nothing.
        </p>

        <Switches />

        <Part title="Why">
          <p>
            {collected.why} For example, which systems to test first, which pages nobody finds, and which crash
            hits many machines.
          </p>
          <p>{collected.safe}</p>
        </Part>

        <Part title="What is collected">
          <dl className="divide-y divide-line">
            {collected.collected.map((entry) => (
              <div key={entry.id} className="py-4 first:pt-0">
                <dt className="text-lg font-semibold text-text">{entry.label}</dt>
                <dd>
                  <p className="mt-1">{entry.text}</p>
                  <p className="mt-1 text-sm">
                    {entry.switch === "both"
                      ? "With either switch"
                      : SWITCHES.find(([name]) => name === entry.switch)![1]}
                    , from {entry.from.map((source) => SOURCES[source]).join(", ")}
                  </p>
                </dd>
              </div>
            ))}
          </dl>
        </Part>

        <Part title="What is never collected">
          <ul className="list-disc space-y-1 pl-5">
            {collected.never.map((each) => (
              <li key={each}>{each}</li>
            ))}
          </ul>
        </Part>

        <Part title="When it is on">
          <p>
            It is on by default, except in the European Union, the European Economic Area, the United Kingdom,
            Switzerland and India, and when the country is unknown. There, nothing is sent until you allow it.
          </p>
          <p>A browser that sends Do Not Track or Global Privacy Control counts as a no.</p>
          <p>
            To know whether they have to ask, the program, the app and this website ask our server in which
            country the connection is. The program does that until somebody has decided, the app once a day and
            the website once per visit. The request says nothing else. With both switches off, the program and
            the app do not ask.
          </p>
        </Part>

        <Part title="How to turn it off">
          <p>On this website, use the switches above.</p>
          <p>
            In the program, run <Code>pocketop telemetry off</Code>, or turn it off in the interface.
          </p>
          <p>
            In the app, open Settings, then “Usage data”. A paired phone can also turn it off for one machine or
            for all of them.
          </p>
          <p>
            <Code>pocketop telemetry show</Code> prints exactly what gets sent. When it is off, nothing is sent.
          </p>
        </Part>

        <Part title="Where it goes">
          <p>
            To our own address, <Code>{`${new URL(SITE).host}/ingest`}</Code>, and from there to PostHog in the
            United States, which processes it for us.
          </p>
          <p>
            Cloudflare, which serves this website, sees your IP address, as with any website. We do not pass it on,
            and we do not store it.
          </p>
          <p>
            PostHog relies on the Standard Contractual Clauses of the European Union for data that leaves it. It
            deletes recordings of the website after 30 days, and everything else after about two years at the
            latest.
          </p>
          <p>
            The pages for downloads and faces ask GitHub for the newest release, so GitHub sees your IP address
            there.
          </p>
        </Part>

        <Part title="Looking for new versions">
          <p>
            Pocketop asks GitHub for the newest version once a day, and its Android app each time you open it. That request
            says nothing about you or your machine, but GitHub sees your IP address, as with any website. To turn it off, set{" "}
            <Code>check = false</Code> under <Code>[updates]</Code> in the config file, and in the app open Settings,
            then Updates.
          </p>
        </Part>

        <Part title="Your rights">
          <p>
            Pixelact Studio is responsible for this data. Where we ask first, we use it because you agreed, and
            you can take that back at any time with the switches. Elsewhere we have a legitimate interest: to find
            out what to fix and improve.
          </p>
          <p>
            You can ask to see your data, to have it corrected, deleted, restricted or handed over, and you can
            object. For this, for complaints and for everything else, write to{" "}
            <a href={`mailto:${MAIL}`} className="link">
              {MAIL}
            </a>
            . You can also complain to the data protection authority of your country.
          </p>
          <p>
            It is not linked to your name or account. So send us the random number, and copy it before you turn
            everything off, because that throws it away. <Code>pocketop telemetry show</Code> prints it as{" "}
            <Code>distinct_id</Code>, and the app shows it under “Usage data”.
            {number && (
              <>
                {" "}
                That of this browser is <Code>{number}</Code>.
              </>
            )}
          </p>
        </Part>
      </div>
      <Footer />
    </HomeLayout>
  );
}

/** What this browser sends, changeable at any time. */
function Switches() {
  const { consent, ready } = useTelemetry();
  return (
    <section aria-labelledby="switches" className="ph-no-capture mt-10 mb-12 rounded-[1.75rem] bg-sheet p-6 md:p-10">
      <h2 id="switches" className="text-3xl font-semibold tracking-tight">
        This browser
      </h2>
      <div className="mt-4 divide-y divide-line">
        {SWITCHES.map(([name, label]) => (
          <label key={name} className="flex cursor-pointer items-center justify-between gap-6 py-4">
            <span>
              <span className="block text-lg font-semibold">{label}</span>
              <span id={`${name}-about`} className="block text-sm text-quiet">
                {collected.collected
                  .filter((entry) => entry.switch === name && entry.from.includes("website"))
                  .map((entry) => entry.label)
                  .join(", ")}
              </span>
            </span>
            <input
              type="checkbox"
              role="switch"
              aria-label={label}
              aria-describedby={`${name}-about`}
              checked={consent[name]}
              disabled={!ready}
              onChange={(event) => choose({ ...consent, [name]: event.target.checked })}
              className="relative h-8 w-14 shrink-0 cursor-pointer appearance-none rounded-full bg-quiet transition-colors before:absolute before:top-1 before:left-1 before:size-6 before:rounded-full before:bg-sheet before:transition-transform checked:bg-accent checked:before:translate-x-6 disabled:cursor-default disabled:opacity-50 motion-reduce:transition-none motion-reduce:before:transition-none forced-colors:appearance-auto forced-colors:before:hidden"
            />
          </label>
        ))}
      </div>
    </section>
  );
}

function Part({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="border-t border-line py-10">
      <h2 className="text-3xl font-semibold tracking-tight">{title}</h2>
      <div className="mt-5 max-w-[68ch] space-y-3 text-pretty text-quiet">{children}</div>
    </section>
  );
}

function Code({ children }: { children: string }) {
  return <code className="font-mono text-[0.875em] break-words text-text">{children}</code>;
}
