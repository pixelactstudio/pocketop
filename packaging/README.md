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

[nightly.yml](../.github/workflows/nightly.yml) builds `main` every night, if anything changed, and
replaces the release `nightly`. The names of the files never contain a version, so links stay the
same:

- `https://github.com/pixelactstudio/pocketop/releases/latest/download/<file>`
- `https://github.com/pixelactstudio/pocketop/releases/download/nightly/<file>`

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

Each run that builds has an artifact `manifests` with the files below, with version and checksums
filled in. Their downloads only work once the release is published and the repository is public.
Nothing is sent to a package manager until you set it up:

**Homebrew**

1. Create a public repository `homebrew-tap`.
2. Make a key: `ssh-keygen -t ed25519 -N '' -f tap-key`. Add `tap-key.pub` to that repository as
   a deploy key with write access.
3. In this repository, add the content of `tap-key` as the secret `HOMEBREW_TAP_KEY`, and the
   variable `HOMEBREW_TAP` with `<owner>/homebrew-tap`.

From then on, each published release updates the tap. People install it with
`brew install <owner>/tap/pocketop`. By hand:
`packaging/update-tap.sh 0.2.0 git@github.com:<owner>/homebrew-tap.git`

**AUR**

Needs an account on aur.archlinux.org with your SSH key. Clone
`ssh://aur@aur.archlinux.org/pocketop-bin.git`, put `PKGBUILD` and `pocketop.install` in it, run
`makepkg --printsrcinfo > .SRCINFO`, commit and push.

**Scoop**

Create a public repository `scoop-bucket` and put `pocketop.json` into its directory `bucket`.
People install it with `scoop bucket add pocketop https://github.com/<owner>/scoop-bucket`, then
`scoop install pocketop`.

**winget**

Run `wingetcreate new <address of the published .zip>` on Windows. It asks a few questions and
opens a pull request at microsoft/winget-pkgs with your GitHub account. The program inside is
`pocketop.exe`, of the type `portable`.

## Signing

The Windows and macOS programs are not signed, so the systems warn about a program from an
unknown publisher. Signing takes a certificate, or Azure Trusted Signing, for Windows, and an
Apple Developer account for macOS.
