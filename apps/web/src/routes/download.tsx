import { createFileRoute, Link } from "@tanstack/react-router";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import { MotionConfig } from "motion/react";
import { useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { Chips } from "#/components/Chips";
import { Command } from "#/components/Command";
import { Copy } from "#/components/Copy";
import { Footer } from "#/components/Footer";
import { Icon } from "#/components/Icon";
import { Night } from "#/components/Night";
import { QrCode } from "#/components/QrCode";
import { baseOptions } from "#/lib/layout";
import { useShell } from "#/lib/platform";
import { find, type Release, useRelease } from "#/lib/release";
import { AGENTS, APK, type Channel, downloads, FILES, GITHUB, releaseNotes, tellCommand, WAYS } from "#/lib/site";

export const Route = createFileRoute("/download")({
  component: Download,
  head: () => ({
    meta: [
      { title: "Download · Pocketop" },
      {
        name: "description",
        content: "Pocketop for Linux, Windows, macOS and Android: the latest release and nightly builds.",
      },
    ],
  }),
});

const CHANNELS: Record<Channel, string> = {
  stable: "The latest release. The right one for most people.",
  nightly:
    "Built from the main branch after each change. Newer, and with bugs that no release has.",
};

const FIRST_STEPS = [
  "Run the command. The agent starts to record right away.",
  "Open the interface with pocketop. The question mark lists the keys.",
  "Ask pocketop status what the agent does, and what it costs.",
];

const PHONE_STEPS = [
  "Open the file on the phone. Android asks once whether your browser may install apps.",
  "Run pocketop pair on the machine. It asks how the phone connects and what it may do.",
  "Scan the code that it shows with the app.",
];

function Download() {
  const [channel, setChannel] = useState<Channel>("stable");
  const release = useRelease(channel);

  // So that a link can lead to the nightly builds.
  useEffect(() => {
    const read = () => setChannel(location.hash === "#nightly" ? "nightly" : "stable");
    read();
    addEventListener("hashchange", read);
    return () => removeEventListener("hashchange", read);
  }, []);

  function choose(channel: Channel) {
    // Not through the router, which would start a second transition that ends this one.
    History.prototype.replaceState.call(history, history.state, "", `#${channel}`);
    // Day turns into night slowly, in browsers that can do that.
    if (document.startViewTransition) document.startViewTransition(() => flushSync(() => setChannel(channel)));
    else setChannel(channel);
  }

  return (
    <HomeLayout {...baseOptions()} data-night={channel === "nightly" || undefined}>
      <MotionConfig reducedMotion="user">
        {channel === "nightly" && <Night />}
        <div className="wrap pt-12 pb-24 md:pt-20">
          <div className="enter flex flex-wrap items-end justify-between gap-x-12 gap-y-6">
            <h1 className="text-5xl leading-none font-semibold tracking-[-0.045em] md:text-7xl">Download</h1>
            <Chips
              label="Which build"
              options={[
                ["stable", "Stable"],
                ["nightly", "Nightly"],
              ]}
              value={channel}
              onChange={choose}
              className="channel rounded-full bg-raised p-1 [&>button]:w-28 [&>button]:justify-center"
            />
          </div>
          <p className="mt-6 min-h-12 max-w-[70ch] text-quiet" aria-live="polite">
            {CHANNELS[channel]} <Status channel={channel} release={release} />
          </p>

          {/* The first is wide enough for the longest command. */}
          <div className="enter mt-8 grid gap-4 [animation-delay:100ms] xl:grid-cols-[minmax(0,5fr)_minmax(0,3fr)]">
            <section className="flex min-w-0 flex-col rounded-[1.75rem] bg-sheet p-6 md:p-10">
              <h2 className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 text-3xl font-semibold tracking-tight">
                On your computer
                <span className="flex gap-4 text-quiet">
                  {["linux", "windows", "apple"].map((icon) => (
                    <Icon key={icon} name={icon} className="size-6" />
                  ))}
                </span>
              </h2>
              <p className="mt-3 mb-8 max-w-[46ch] text-quiet">
                One command for Linux, macOS and Windows. Run it again to upgrade.
              </p>
              <Command channel={channel} />
              <Steps steps={FIRST_STEPS} />
              <p className="mt-auto pt-6">
                <Link to="/docs/$" params={{ _splat: "install" }} hash="with-one-command" className="link">
                  What it does, and how to get only the program
                </Link>
              </p>
            </section>
            <Phone channel={channel} release={release} onNightly={() => choose("nightly")} />
          </div>

          {channel === "stable" && <Ways />}
          <Tell />

          <h2 className="mt-20 text-3xl font-semibold tracking-tight">All files</h2>
          {FILES.map(({ system, icon, note, files }) => (
            <section
              key={system}
              className="mt-6 gap-10 rounded-[1.75rem] bg-sheet px-6 py-6 md:grid md:grid-cols-[14rem_minmax(0,1fr)] md:px-10 md:py-8"
            >
              <div>
                <h3 className="flex items-center gap-3 text-2xl font-semibold tracking-tight">
                  <Icon name={icon} className="size-7" />
                  {system}
                </h3>
                <p className="mt-3 text-sm text-pretty text-quiet">{note}</p>
                {system === "Faces" && (
                  <Link to="/faces" className="link mt-2 inline-block py-1 text-sm">
                    See them, and how to use one
                  </Link>
                )}
              </div>
              <ul className="mt-4 divide-y divide-line md:mt-0">
                {files.map(({ name, icons, label, chip }) => {
                  const { asset, missing } = find(release, name);
                  return (
                    <li key={name} className="flex min-h-18 items-center gap-4 py-2">
                      <span className="flex shrink-0 gap-2.5">
                        {icons.map((icon) => (
                          <Icon key={icon} name={icon} className="size-6" />
                        ))}
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="block font-medium">
                          {label} <span className="font-normal text-quiet">{chip}</span>
                        </span>
                        <span className="block font-mono text-xs break-all text-quiet">{name}</span>
                      </span>
                      {asset && <span className="text-sm text-quiet tabular-nums max-sm:hidden">{size(asset)}</span>}
                      {missing ? (
                        <span className="text-sm text-quiet">Not available yet</span>
                      ) : (
                        <a href={`${downloads(channel)}/${name}`} aria-label={`Download ${name}`} className="link py-3">
                          Download
                        </a>
                      )}
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
        </div>
      </MotionConfig>
      <Footer />
    </HomeLayout>
  );
}

/** The commands of each package manager, next to those of the script. */
function Ways() {
  const [shell] = useShell();
  const [chosen, setId] = useState<(typeof WAYS)[number]["id"] | null>(null);
  const id = chosen ?? shell;
  const way = WAYS.find((way) => way.id === id)!;
  return (
    <section>
      <h2 className="mt-20 text-3xl font-semibold tracking-tight">Install, update, remove</h2>
      <p className="mt-3 max-w-[60ch] text-quiet">
        With a package manager, new versions come together with those of your other programs.
      </p>
      <div className="mt-6 rounded-[1.75rem] bg-sheet p-6 md:p-10">
        <Chips
          label="How to install it"
          options={WAYS.map(
            ({ id, icon, label }) =>
              [
                id,
                <>
                  <Icon name={icon} className="size-4" />
                  {label}
                </>,
              ] as const,
          )}
          value={id}
          onChange={setId}
          className="-ml-1 flex-wrap"
        />
        <dl className="mt-6 space-y-5">
          {(["install", "update", "remove"] as const).map((step) => (
            <div key={step} className="grid grid-cols-1 gap-x-10 gap-y-2 md:grid-cols-[6rem_minmax(0,1fr)]">
              <dt className="font-medium capitalize md:pt-4">{step}</dt>
              <dd>
                <Copy wrap text={way[step]} label={`Copy the commands to ${step} it (${way.label})`} />
              </dd>
            </div>
          ))}
        </dl>
        <p className="mt-6 text-sm text-quiet md:pl-34">{way.note}</p>
      </div>
    </section>
  );
}

/** One line that tells an AI agent of the terminal about Pocketop. */
function Tell() {
  const [shell] = useShell();
  const [id, setId] = useState<(typeof AGENTS)[number]["id"]>("claude");
  const agent = AGENTS.find((agent) => agent.id === id)!;
  return (
    <section>
      <h2 className="mt-20 text-3xl font-semibold tracking-tight">Tell your AI agent</h2>
      <p className="mt-3 max-w-[60ch] text-quiet">
        Why was the build slow at three? Your AI agent can look it up instead of guessing. This adds a short text to
        its memory, once.
      </p>
      <div className="mt-6 rounded-[1.75rem] bg-sheet p-6 md:p-10">
        <Chips
          label="Which AI agent"
          options={AGENTS.map(
            ({ id, icon, label }) =>
              [
                id,
                <>
                  <Icon name={icon} className="size-4" />
                  {label}
                </>,
              ] as const,
          )}
          value={id}
          onChange={setId}
          className="-ml-1 flex-wrap"
        />
        <div className="mt-6">
          <Copy wrap text={tellCommand(agent, shell)} label={`Copy the command that tells ${agent.label}`} />
        </div>
        <p className="mt-6 text-sm text-quiet">
          <Link to="/docs/$" params={{ _splat: "ai-agents" }} className="link">
            Read the text first, or use another agent
          </Link>
        </p>
      </div>
    </section>
  );
}

/** The app, as a code to scan on a computer and as a button on the phone itself. */
function Phone({
  channel,
  release,
  onNightly,
}: {
  channel: Channel;
  release?: Release | null;
  onNightly: () => void;
}) {
  const { asset, missing } = find(release, APK);
  const link = `${downloads(channel)}/${APK}`;
  return (
    <section id="phone" className="min-w-0 scroll-mt-20 rounded-[1.75rem] bg-sheet p-6 md:p-10">
      <h2 className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 text-3xl font-semibold tracking-tight">
        On your Android phone
        <Icon name="android" className="size-7 text-quiet" />
      </h2>
      {missing ? (
        <>
          <p className="mt-3 max-w-[46ch] text-quiet">
            The app is not part of {channel === "stable" ? "this release" : "the nightly builds"} yet. The code to
            scan appears here with the first build that has it.
          </p>
          <p className="mt-8">
            {channel === "stable" ? (
              <button type="button" onClick={onNightly} className="button">
                Look in the nightly builds
              </button>
            ) : (
              <a href={`${GITHUB}/tree/main/apps/mobile#readme`} className="button">
                Build it yourself
              </a>
            )}
          </p>
        </>
      ) : (
        <div className="mt-3 flex items-start justify-between gap-6">
          <div>
            <p className="max-w-[34ch] text-quiet max-sm:hidden">
              Point the camera of the phone at the code. The download starts there.
            </p>
            <a href={link} className="button mt-8 max-sm:mt-4">
              Download the app
            </a>
            <p className="mt-3 text-sm text-quiet">
              Android 7 or newer
              <br />
              ARM64{asset && <span className="tabular-nums">, {size(asset)}</span>}
            </p>
          </div>
          <QrCode
            text={link}
            label="QR code with the link to the Android app"
            className="w-44 shrink-0 max-sm:hidden md:w-52 xl:w-44"
          />
        </div>
      )}
      <Steps steps={PHONE_STEPS} />
      <p className="mt-6">
        <Link to="/docs/$" params={{ _splat: "android" }} className="link">
          The app, step by step
        </Link>
      </p>
    </section>
  );
}

function Steps({ steps }: { steps: string[] }) {
  return (
    <ol className="mt-8 space-y-3 border-t border-line pt-6 text-sm">
      {steps.map((step, index) => (
        <li key={step} className="flex gap-3">
          <span className="font-semibold tabular-nums">{index + 1}</span>
          <span className="text-quiet">{step}</span>
        </li>
      ))}
    </ol>
  );
}

const size = ({ size }: { size: number }) => `${(size / 1e6).toFixed(1)} MB`;

function Status({ channel, release }: { channel: Channel; release?: Release | null }) {
  if (release === undefined) return null;
  if (release === null) {
    return channel === "stable"
      ? "There is no release yet. Until then, try a nightly build."
      : "There is no nightly build yet.";
  }
  const date = new Date(release.published_at).toLocaleDateString("en", { dateStyle: "long" });
  return (
    <>
      <span className="whitespace-nowrap">{release.name}</span>, {date}.{" "}
      <a href={releaseNotes(channel)} className="link">
        What is new
      </a>
    </>
  );
}
