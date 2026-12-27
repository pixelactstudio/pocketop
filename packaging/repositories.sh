#!/bin/bash
# Adds a published release to the package repositories for apt, dnf, zypper and pacman, which are
# files in a Git repository that GitHub Pages serves.
#
#   packaging/repositories.sh <version> <Git repository> <fingerprint of the signing key>
#
# Needs gh, git, gpg with the secret key, rpm, createrepo_c, apt-ftparchive and repo-add.
set -euo pipefail

version=${1:?version}
remote=${2:?address of the Git repository}
key=${3:?fingerprint of the signing key}
address=https://pocketop.damnlabs.com/packages
keep=3
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir "$work/release"
cd "$work/release"
gh release download "v$version" --repo pixelactstudio/pocketop --pattern SHA256SUMS \
	--pattern 'pocketop-*64.deb' --pattern 'pocketop-*64.rpm' \
	--pattern 'pocketop-x86_64-unknown-linux-gnu.tar.gz' --pattern 'pocketop-aarch64-unknown-linux-gnu.tar.gz'
sha256sum --check --ignore-missing --strict SHA256SUMS

git clone --quiet --depth 1 "$remote" "$work/repositories"
cd "$work/repositories"
mkdir -p apt/pool rpm/{x86_64,aarch64} arch/{x86_64,aarch64}
"$root/packaging/get-nfpm.sh" "$work"
gpg --armor --export "$key" >pocketop.asc
rpm --define "_dbpath $work/rpmdb" --import pocketop.asc

sign() {
	gpg --batch --yes --local-user "$key" "$@"
}

# All but the newest versions, so that this never grows too large for GitHub.
drop_old() {
	printf '%s\n' "$@" | sort -V | head -n "-$keep" | while read -r old; do rm -f "$old" "$old.sig"; done
}

for pair in amd64:x86_64 arm64:aarch64; do
	debian=${pair%:*}
	other=${pair#*:}
	cp "$work/release/pocketop-$debian.deb" "apt/pool/pocketop_${version}_$debian.deb"
	drop_old "apt/pool/"*"_$debian.deb"

	package=rpm/$other/pocketop-$version-1.$other.rpm
	# Signed again, or built again below, it would be another file with the name of one that people have.
	if [ ! -e "$package" ]; then
		cp "$work/release/pocketop-$debian.rpm" "$package"
		# Ubuntu builds rpm with another name for this program.
		rpmsign --define "__gpg $(command -v gpg)" --define "_gpg_name $key" --addsign "$package"
	fi
	rpm --define "_dbpath $work/rpmdb" --checksig "$package"
	drop_old "rpm/$other/"*.rpm
	# The metadata before this one stays, for who has read the old list a moment ago.
	createrepo_c --quiet --no-database --retain-old-md 1 "rpm/$other"
	sign --armor --detach-sign "rpm/$other/repodata/repomd.xml"

	package=arch/$other/pocketop-$version-1-$other.pkg.tar.zst
	if [ ! -e "$package" ]; then
		mkdir "$work/$other"
		tar -xzf "$work/release/pocketop-$other-unknown-linux-gnu.tar.gz" -C "$work/$other" --strip-components 1
		ln -sfn "$work/$other" "$root/package"
		(cd "$root" && VERSION=$version ARCH=$debian "$work/nfpm" package --config packaging/linux/nfpm.yaml \
			--packager archlinux --target "$work/repositories/$package")
		rm "$root/package"
		sign --no-armor --detach-sign "$package"
	fi
	drop_old "arch/$other/"*.pkg.tar.zst
	rm -f "arch/$other/pocketop."{db,files}*
	mapfile -t packages < <(printf '%s\n' "arch/$other/"*.pkg.tar.zst | sort -V)
	repo-add --quiet "arch/$other/pocketop.db.tar.gz" "${packages[@]}"
	# GitHub Pages serves no links.
	for list in db files; do
		mv "arch/$other/pocketop.$list.tar.gz" "$work/list"
		rm "arch/$other/pocketop.$list"
		mv "$work/list" "arch/$other/pocketop.$list"
	done
done

cd apt
for debian in amd64 arm64; do
	directory=dists/stable/main/binary-$debian
	mkdir -p "$directory/by-hash/SHA512"
	apt-ftparchive --arch "$debian" packages pool >"$directory/Packages"
	gzip --no-name --keep --force "$directory/Packages"
	# Under its hash, a list stays the right one while caches still have the old `Release`. apt only
	# asks for the strongest hash that `Release` has.
	for list in Packages Packages.gz; do
		cp "$directory/$list" "$directory/by-hash/SHA512/$(sha512sum "$directory/$list" | cut -d ' ' -f 1)"
	done
done
rm -f dists/stable/{Release,InRelease,Release.gpg}
apt-ftparchive -o APT::FTPArchive::Release::Origin=Pocketop -o APT::FTPArchive::Release::Label=Pocketop \
	-o APT::FTPArchive::Release::Suite=stable -o APT::FTPArchive::Release::Codename=stable \
	-o 'APT::FTPArchive::Release::Architectures=amd64 arm64' -o APT::FTPArchive::Release::Components=main \
	release dists/stable >"$work/Release"
sed -i '/^Date:/i Acquire-By-Hash: yes' "$work/Release"
mv "$work/Release" dists/stable/Release
sign --clearsign --output dists/stable/InRelease dists/stable/Release
sign --armor --detach-sign --output dists/stable/Release.gpg dists/stable/Release
cd ..

cat >rpm/pocketop.repo <<EOF
[pocketop]
name=Pocketop
baseurl=$address/rpm/\$basearch
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=$address/pocketop.asc
EOF
touch .nojekyll
cat >README.md <<EOF
# Package repositories of Pocketop

For apt, dnf, zypper and pacman. How to use them: https://pocketop.damnlabs.com/docs/install

The release workflow of [Pocketop](https://github.com/pixelactstudio/pocketop) writes everything here.
Fingerprint of the signing key: \`$key\`
EOF

# One commit without a past. Otherwise every old package would stay in the history.
git checkout --quiet --orphan next
git add --all
git commit --quiet --message "Pocketop $version"
git push --force origin next:main
