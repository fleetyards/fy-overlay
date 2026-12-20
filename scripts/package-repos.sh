#!/usr/bin/env bash
# Adds a release's .deb and .rpm to the apt and dnf repositories in <site> and signs them.
# scripts/package-repos.sh <version> <deb> <rpm> <site>
# The signing key must already be in gpg's keyring; REPO_GPG_KEY_ID names it.
set -euo pipefail

version=$1 deb=$2 rpm=$3 site=$4
key=${REPO_GPG_KEY_ID:?}
keep=3

mkdir -p "$site/deb" "$site/rpm"
cp "$deb" "$site/deb/fleetyards-overlay_${version}_amd64.deb"
cp "$rpm" "$site/rpm/fleetyards-overlay-${version}-1.x86_64.rpm"

# Older versions are only kept so a mirror that is behind can still resolve them.
prune() { find "$1" -maxdepth 1 -name "*.$2" | sort -V | head -n -"$keep" | xargs -r rm --; }
prune "$site/deb" deb
prune "$site/rpm" rpm

printf "%%_gpg_name %s\n%%__gpg %s\n" "$key" "$(command -v gpg)" > ~/.rpmmacros
rpmsign --addsign "$site/rpm/fleetyards-overlay-${version}-1.x86_64.rpm"

(
  cd "$site/deb"
  apt-ftparchive packages . > Packages
  gzip -9kf Packages
  apt-ftparchive -o APT::FTPArchive::Release::Origin="Fleetyards" -o APT::FTPArchive::Release::Label="Fleetyards Overlay" release . > Release
  gpg --batch --yes --local-user "$key" --clearsign -o InRelease Release
  gpg --batch --yes --local-user "$key" --armor --detach-sign -o Release.gpg Release
)

createrepo_c --update "$site/rpm"
gpg --batch --yes --local-user "$key" --armor --detach-sign -o "$site/rpm/repodata/repomd.xml.asc" "$site/rpm/repodata/repomd.xml"

base=https://fleetyards.github.io/fy-overlay
cat > "$site/rpm/fleetyards-overlay.repo" <<EOF
[fleetyards-overlay]
name=Fleetyards Overlay
baseurl=$base/rpm
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=$base/fleetyards-overlay.asc
EOF

gpg --armor --export "$key" > "$site/fleetyards-overlay.asc"
touch "$site/.nojekyll"
