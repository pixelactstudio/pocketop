# Releases

[release.yml](../.github/workflows/release.yml) keeps a pull request open with the next version and
its changelog. Merge it, and the release is built and published. Until all files are there, it is a
draft that nobody else sees.

The version follows from the titles of the pull requests since the last release:

| Title | 0.1.0 becomes |
|---|---|
| `fix: ...`, `perf: ...` | 0.1.1 |
| `feat: ...`, or `!` as in `feat!: ...` | 0.2.0 |
| `docs: ...`, `ci: ...`, `chore: ...`, `test: ...` | no release on their own |

If a build fails, use "Re-run failed jobs" on that run.

The builds for macOS and Windows on ARM, the faces and the Android app are best effort: a release comes
out without them. When GitHub has no free machine for macOS, it cancels these jobs after about half an
hour. "Re-run failed jobs" also works after the release is out, and adds what was missing. Until then,
Homebrew stays at the last version, also on Linux. On macOS, `pocketop update` and the install script
say that the file is missing and change nothing. A nightly build without macOS gets it with the next
push to `main`, or start one by hand.

## Set up once

1. In Settings, Actions, General, turn on "Allow GitHub Actions to create and approve pull
   requests".
2. In Settings, General, allow only squash merging, with the title of the pull request as the
   message. Otherwise the changelog lists commits instead of pull requests.
3. Under Rules, protect `main`: only pull requests, squash merging, and the check `CI passed`.
   On the release pull request, the checks only start after "Approve workflows to run", because it is
   made with GitHub's own token. To do without that, add the secret `RELEASE_TOKEN`: a fine-grained
   token for this repository that may write contents, pull requests and issues.

## Nightly builds

[nightly.yml](../.github/workflows/nightly.yml) builds `main` after each push and replaces the release
`nightly`. One build runs at a time, and only the newest push waits for it. The names of the files never
contain a version, so links stay the same:

- `https://github.com/pixelactstudio/pocketop/releases/latest/download/<file>`
- `https://github.com/pixelactstudio/pocketop/releases/download/nightly/<file>`

The version is such as `0.1.1-nightly.20261228.11`, with the number of the run at the end. The file
`VERSION` in the release says it, and installed nightly builds ask for that file.

Each build also gets a release of its own, such as `v0.1.1-nightly.20261228.11`, with the changes since
the build before it. These stay, so that an older build can be downloaded again. Nothing asks them for
updates. The tag rules of the repository do not allow deleting their tags.

`gh workflow run nightly.yml` starts one by hand. While the repository is private, that is the only
way: nobody else could download the result, and the macOS builds use up the free minutes.

GitHub makes the proof of origin (attestation) for public repositories only. While this one is
private, that step is left out.

## Android

The app is left out until it has a key of its own:

```sh
keytool -genkeypair -keystore pocketop.keystore -alias pocketop -keyalg RSA -keysize 4096 \
  -validity 10000 -dname CN=Pocketop
base64 -w 0 pocketop.keystore | gh secret set ANDROID_KEYSTORE
gh secret set ANDROID_KEYSTORE_PASSWORD
gh variable set ANDROID_KEY_ALIAS --body pocketop
```

Keep a copy of the file and the password. Without them, people have to remove the app to get a newer
one.

## Package managers

[packages.yml](../.github/workflows/packages.yml) runs after each published release. It writes to three
public repositories of `pixelactstudio`, each with a deploy key of its own:

| For | Repository | Written by | Variable | Secret |
|---|---|---|---|---|
| apt, dnf, zypper, pacman | `pocketop-packages` | `repositories.sh` | `PACKAGES_REPOSITORY` | `PACKAGES_KEY` |
| Homebrew | `homebrew-tap` | `update-manifest.sh` | `HOMEBREW_TAP` | `HOMEBREW_TAP_KEY` |
| Scoop | `scoop-bucket` | `update-manifest.sh` | `SCOOP_BUCKET` | `SCOOP_BUCKET_KEY` |

Without the variable, that job is off. If one fails, the release stays as it is. Try it again
with `gh workflow run packages.yml -f version=0.2.0`. An older version only goes to the Linux repositories.

**The Linux repositories** are plain files that GitHub Pages serves. The website sends
`pocketop.damnlabs.com/packages/` there (`apps/web/public/_redirects`), and people have only that address
in their settings. So the files can move without anybody noticing, but this address has to stay. They hold
the newest three versions, and each release replaces the only commit.

They are signed with the secret `PACKAGES_SIGNING_KEY`, a GPG key that is used for nothing else:

```
19A1 7594 B321 5551 B4B4  9741 67BE 5A53 A38C DA42
```

Keep a copy of it. GitHub does not show secrets again, and with a new key, everyone has to add that one
by hand. A new deploy key is easy, though: `ssh-keygen -t ed25519 -N '' -f key`, add `key.pub` to the
repository with write access, and `key` as the secret here.

Each run that builds also has an artifact `manifests` with the files for Homebrew, Scoop and the AUR,
with version and checksums filled in.

**AUR**

Needs an account on aur.archlinux.org with your SSH key. Clone
`ssh://aur@aur.archlinux.org/pocketop-bin.git`, put `PKGBUILD` and `pocketop.install` in it, run
`makepkg --printsrcinfo > .SRCINFO`, commit and push.

**winget**

Run `wingetcreate new <address of the published .zip>` on Windows. It asks a few questions and
opens a pull request at microsoft/winget-pkgs with your GitHub account. The program inside is
`pocketop.exe`, of the type `portable`.

## Signing

The Windows and macOS programs are not signed, so the systems warn about a program from an
unknown publisher. Signing takes a certificate, or Azure Trusted Signing, for Windows, and an
Apple Developer account for macOS.
