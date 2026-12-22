# Releases

1. Set the version in `apps/agent/Cargo.toml`, run `cargo check` there so that `Cargo.lock`
   follows, and commit.
2. `git tag v0.2.0 && git push origin v0.2.0`
3. The workflow [release.yml](../.github/workflows/release.yml) builds everything and prepares a
   draft. Look at it on GitHub, then publish it.

`gh workflow run release.yml` builds the same files without a release.

GitHub makes the proof of origin (attestation) for public repositories only. While this one is
private, that step is left out.

## Package managers

Each release run has an artifact `manifests` with the files below, with version and checksums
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
