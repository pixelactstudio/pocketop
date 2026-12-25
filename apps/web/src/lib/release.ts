import { useEffect, useState } from "react";
import { type Channel, REPOSITORY } from "#/lib/site";

export interface Release {
  name: string;
  published_at: string;
  assets: { name: string; size: number }[];
}

/** What GitHub says about the release: nothing while it is not known, and null when there is none. */
export function useRelease(channel: Channel) {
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

/** The file in the release. While GitHub has not answered, it counts as there, because it usually is. */
export function find(release: Release | null | undefined, name: string) {
  const asset = release?.assets.find((asset) => asset.name === name);
  return { asset, missing: release !== undefined && !asset };
}
