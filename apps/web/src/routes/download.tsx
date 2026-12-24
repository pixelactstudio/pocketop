import { createFileRoute, Link } from "@tanstack/react-router";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import { useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { Command } from "#/components/Command";
import { Footer } from "#/components/Footer";
import { Icon } from "#/components/Icon";
import { Moon, Night } from "#/components/Night";
import { QrCode } from "#/components/QrCode";
import { baseOptions } from "#/lib/layout";
import { APK, type Channel, downloads, FILES, GITHUB, releaseNotes, REPOSITORY } from "#/lib/site";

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

const CHANNELS: Record<Channel, { label: string; text: string }> = {
  stable: {
    label: "Stable",
    text: "The latest release. The right one for most people.",
  },
  nightly: {
    label: "Nightly",
    text: "Built from the main branch every night that something changed. Newer, and with bugs that no release has.",
  },
};

const STEPS = [
  "Open the file on the phone. Android asks once whether your browser may install apps.",
  "Turn on access from other devices in the config of the machine.",
  "Run pocketop pair on it, and scan the code with the app.",
];

interface Release {
  name: string;
  published_at: string;
  assets: { name: string; size: number }[];
}

/** What GitHub says about the release: nothing while it is not known, and null when there is none. */
function useRelease(channel: Channel) {
  const [releases, setReleases] = useState<Partial<Record<Channel, Release | null>>>({});
  useEffect(() => {
    const which = channel === "stable" ? "latest" : "tags/nightly";
    fetch(`https://api.github.com/repos/${REPOSITORY}/releases/${which}`)
      .then(async (response) => {
        // Such as too many requests. The links work anyway.
        if (!response.ok && response.status !== 404) return;
        const release: Release | null = response.ok ? await response.json() : null;
        setReleases((before) => ({ ...before, [channel]: release }));
      })
      .catch(() => {});
  }, [channel]);
  return releases[channel];
}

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
    history.replaceState(history.state, "", channel === "nightly" ? "#nightly" : "#stable");
    // Day turns into night slowly, in browsers that can do that.
    if (document.startViewTransition) document.startViewTransition(() => flushSync(() => setChannel(channel)));
    else setChannel(channel);
  }

  return (
    <HomeLayout {...baseOptions()} data-night={channel === "nightly" || undefined}>
      {channel === "nightly" && <Night />}
      <div className="wrap pt-12 pb-24 md:pt-20">
        <div className="flex flex-wrap items-end justify-between gap-x-12 gap-y-6">
          <h1 className="text-5xl leading-none font-semibold tracking-[-0.045em] md:text-7xl">Download</h1>
          <fieldset className="flex rounded-full bg-raised p-1">
            <legend className="sr-only">Which build</legend>
            {(Object.keys(CHANNELS) as Channel[]).map((id) => (
              <label
                key={id}
                className="chip flex items-center gap-2 px-6 has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-accent"
              >
                <input
                  type="radio"
                  name="channel"
                  value={id}
                  checked={channel === id}
                  onChange={() => choose(id)}
                  className="sr-only"
                />
                {id === "nightly" && <Moon className="size-4" />}
                {CHANNELS[id].label}
              </label>
            ))}
          </fieldset>
        </div>
        <p className="mt-6 min-h-12 max-w-[70ch] text-quiet" aria-live="polite">
          {CHANNELS[channel].text} <Status channel={channel} release={release} />
        </p>

        <div className="mt-8 grid gap-4 lg:grid-cols-2">
          <section className="min-w-0 rounded-[1.75rem] bg-sheet p-6 md:p-10">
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
            <p className="mt-6">
              <Link to="/docs/$" params={{ _splat: "install" }} hash="with-one-command" className="link">
                What it does, and how to get only the program
              </Link>
            </p>
          </section>
          <Phone channel={channel} release={release} onNightly={() => choose("nightly")} />
        </div>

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
            </div>
            <ul className="mt-4 divide-y divide-line md:mt-0">
              {files.map(({ name, icons, label, chip }) => {
                const { asset, missing } = find(release, name);
                return (
                  <li key={name} className="flex min-h-18 items-center gap-4 py-2 md:gap-6">
                    <span className="flex w-14 shrink-0 gap-2.5">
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

        <h2 className="mt-20 text-3xl font-semibold tracking-tight">Check a file</h2>
        <p className="mt-4 max-w-[65ch] text-quiet">
          The checksums of all files are in{" "}
          <a href={`${downloads(channel)}/SHA256SUMS`} className="link font-mono text-sm">
            SHA256SUMS
          </a>
          . The command above compares them by itself. This shows that a file was built on GitHub from the
          public source:
        </p>
        <pre className="mt-5 overflow-x-auto rounded-2xl bg-raised px-5 py-4 font-mono text-sm">
          gh attestation verify &lt;file&gt; --repo {REPOSITORY}
        </pre>
      </div>
      <Footer />
    </HomeLayout>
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
        <div className="mt-3 flex items-start justify-between gap-8">
          <div>
            <p className="max-w-[34ch] text-quiet max-sm:hidden">
              Point the camera of the phone at the code. The download starts there.
            </p>
            <a href={link} className="button mt-8 max-sm:mt-4">
              Download the app
            </a>
            <p className="mt-3 text-sm text-quiet">
              Android 7 or newer, ARM64{asset && <span className="tabular-nums">, {size(asset)}</span>}
            </p>
          </div>
          <QrCode
            text={link}
            label="QR code with the link to the Android app"
            className="w-44 shrink-0 max-sm:hidden md:w-52"
          />
        </div>
      )}
      <ol className="mt-8 space-y-3 border-t border-line pt-6 text-sm">
        {STEPS.map((step, index) => (
          <li key={step} className="flex gap-3">
            <span className="font-semibold tabular-nums">{index + 1}</span>
            <span className="text-quiet">{step}</span>
          </li>
        ))}
      </ol>
      <p className="mt-6">
        <Link to="/docs/$" params={{ _splat: "android" }} className="link">
          The app, step by step
        </Link>
      </p>
    </section>
  );
}

/** The file in the release. While GitHub has not answered, it counts as there, because it usually is. */
function find(release: Release | null | undefined, name: string) {
  const asset = release?.assets.find((asset) => asset.name === name);
  return { asset, missing: release !== undefined && !asset };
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
      {release.name}, {date}.{" "}
      <a href={releaseNotes(channel)} className="link">
        What is new
      </a>
    </>
  );
}
