import { createFileRoute, Link } from "@tanstack/react-router";
import { HomeLayout } from "fumadocs-ui/layouts/home";
import { useEffect, useState } from "react";
import { Command } from "#/components/Command";
import { Footer } from "#/components/Footer";
import { baseOptions } from "#/lib/layout";
import { type Channel, downloads, FILES, releaseNotes, REPOSITORY } from "#/lib/site";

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

const CHANNELS: { id: Channel; label: string; text: string }[] = [
  {
    id: "stable",
    label: "Stable",
    text: "The latest release. The right one for most people.",
  },
  {
    id: "nightly",
    label: "Nightly",
    text: "Built from the main branch every night that something changed. Newer, and with bugs that no release has.",
  },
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
    setChannel(channel);
  }

  return (
    <HomeLayout {...baseOptions()}>
      <main className="mx-auto w-full max-w-4xl px-4 pt-14 pb-24 md:pt-20">
        <h1 className="text-4xl font-semibold tracking-tight md:text-5xl">Download</h1>

        <fieldset className="mt-10 grid gap-3 sm:grid-cols-2">
          <legend className="sr-only">Which build</legend>
          {CHANNELS.map(({ id, label, text }) => (
            <label
              key={id}
              className="cursor-pointer rounded-lg border p-4 has-checked:border-fd-primary has-checked:bg-fd-primary/8 has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-fd-primary"
            >
              <input
                type="radio"
                name="channel"
                value={id}
                checked={channel === id}
                onChange={() => choose(id)}
                className="sr-only"
              />
              <span className="font-semibold">{label}</span>
              <span className="mt-1 block text-sm text-fd-muted-foreground">{text}</span>
            </label>
          ))}
        </fieldset>
        <p className="mt-4 min-h-6 text-sm text-fd-muted-foreground" aria-live="polite">
          <Status channel={channel} release={release} />
        </p>

        <h2 className="mt-12 text-2xl font-semibold tracking-tight">With one command</h2>
        <div className="mt-3">
          <Command channel={channel} />
        </div>
        <p className="mt-2 text-sm text-fd-muted-foreground">
          Run it again to upgrade.{" "}
          <Link
            to="/docs/$"
            params={{ _splat: "install" }}
            hash="with-one-command"
            className="font-medium text-fd-primary underline-offset-4 hover:underline"
          >
            What it does, and how to get only the program
          </Link>
        </p>

        <h2 className="mt-16 text-2xl font-semibold tracking-tight">All files</h2>
        {FILES.map(({ system, note, files }) => (
          <section key={system} className="mt-8 border-t pt-6 md:grid md:grid-cols-[13rem_minmax(0,1fr)] md:gap-8">
            <div>
              <h3 className="text-lg font-semibold">{system}</h3>
              <p className="mt-1 text-sm text-fd-muted-foreground">{note}</p>
            </div>
            <ul className="mt-4 md:mt-0">
              {files.map(({ name, label, chip }) => {
                const asset = release?.assets.find((asset) => asset.name === name);
                const missing = release === null || (release && !asset);
                return (
                  <li key={name} className="flex min-h-12 flex-wrap items-center gap-x-4 gap-y-0.5 border-b py-2.5 last:border-0">
                    <span className="w-60 max-sm:w-full">
                      {label} <span className="text-fd-muted-foreground">{chip}</span>
                    </span>
                    {missing ? (
                      <span className="text-sm text-fd-muted-foreground">Not available yet</span>
                    ) : (
                      <a
                        href={`${downloads(channel)}/${name}`}
                        className="min-w-0 font-mono text-sm break-all text-fd-primary underline-offset-4 hover:underline"
                      >
                        {name}
                      </a>
                    )}
                    {asset && (
                      <span className="ml-auto text-sm text-fd-muted-foreground tabular-nums max-sm:ml-0">
                        {(asset.size / 1e6).toFixed(1)} MB
                      </span>
                    )}
                  </li>
                );
              })}
            </ul>
          </section>
        ))}

        <h2 className="mt-16 text-2xl font-semibold tracking-tight">Check a file</h2>
        <p className="mt-3 max-w-[65ch] text-fd-muted-foreground">
          The checksums of all files are in{" "}
          <a
            href={`${downloads(channel)}/SHA256SUMS`}
            className="font-mono text-sm text-fd-primary underline-offset-4 hover:underline"
          >
            SHA256SUMS
          </a>
          . The command above compares them by itself. This shows that a file was built on GitHub from
          the public source:
        </p>
        <pre className="mt-4 overflow-x-auto rounded-lg border bg-fd-card px-4 py-3.5 font-mono text-sm">
          gh attestation verify &lt;file&gt; --repo {REPOSITORY}
        </pre>
      </main>
      <Footer />
    </HomeLayout>
  );
}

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
      <a href={releaseNotes(channel)} className="text-fd-primary underline-offset-4 hover:underline">
        What is new
      </a>
    </>
  );
}
