#!/usr/bin/env bash
# Which apps a release has to build. An app whose files didn't change since its
# last build isn't built again: the release gets that build, under its old name
# (the apps read their version from it, so nobody is offered an update for it).
#
#   release-plan.sh ASSETS    (run on the commit to release, with all tags)
#
# ASSETS lists the previous release's files, one per line. Prints, for
# $GITHUB_OUTPUT: desktop, androidtv and phone ("build", or empty to keep), and
# keep (the files to take from the previous release). The Samsung TV app isn't
# here: it takes seconds, and TVs run it from the tag, not from the release.
set -euo pipefail

ASSETS=$1
KEEP=()

# app ASSET-SUFFIX: the version of its build in the previous release
built() { sed -nE "s/^valo-v([0-9]+\.[0-9]+\.[0-9]+)$1\$/\1/p" "$ASSETS" | head -n1; }

# Cargo.toml or Cargo.lock without Valo's own version, which every release changes
unversioned() {
  git show "$1:$2" | sed -E '/^(\[workspace\.package\]|name = "(valo|xtask)")$/{n;s/^version = .*//}'
}
same() { # TAG FILE
  local a b
  a=$(unversioned "$1" "$2") && b=$(unversioned HEAD "$2") && [ "$a" = "$b" ]
}
unchanged() { # TAG PATH...
  local tag=$1
  shift
  # an unknown tag fails here too, and the app is built
  git diff --quiet "$tag" HEAD -- .github/workflows/release.yml "$@" 2> /dev/null
}

plan() { # APP KEEPABLE FILE...
  local app=$1 ok=$2 f
  shift 2
  for f in "$@"; do
    grep -qxF -- "$f" "$ASSETS" || ok= # incomplete: a failed Mac build, say
  done
  if [ "$ok" ]; then
    KEEP+=("$@")
    echo "$app="
  else
    echo "$app=build"
  fi
}

V=$(built -x86_64.AppImage)
OK=
if [ "$V" ] && same "v$V" Cargo.toml && same "v$V" Cargo.lock \
  && unchanged "v$V" .cargo apps/valo xtask packaging \
    ':!packaging/site' ':!packaging/tizen' ':(exclude,glob)packaging/**/README.md' \
    ':!packaging/flatpak/publish-repo.sh' ':!packaging/flatpak/io.github.okaza03.Valo.metainfo.xml'; then
  OK=1
fi
plan desktop "$OK" \
  "valo-$V-linux-x86_64.tar.gz" "valo_$V-1_amd64.deb" \
  "valo-v$V-x86_64.AppImage" "valo-v$V-x86_64.flatpak" SHA256SUMS-flatpak.txt \
  "valo-$V-windows-x86_64.zip" "valo-$V-windows-aarch64.zip" \
  "valo-v$V-x86_64-setup.exe" "valo-v$V-aarch64-setup.exe" \
  "valo-v$V-macos-x86_64-experimental.dmg" "valo-v$V-macos-aarch64-experimental.dmg"

# the two Android apps share everything but their own folder
SRC=apps/androidtv/app/src
V=$(built -androidtv.apk)
OK=
[ -z "$V" ] || ! unchanged "v$V" apps/androidtv ":!$SRC/phone" ":(exclude,glob)$SRC/test*/**" || OK=1
plan androidtv "$OK" "valo-v$V-androidtv.apk"

V=$(built -android.apk)
OK=
[ -z "$V" ] || ! unchanged "v$V" apps/androidtv ":!$SRC/tv" ":(exclude,glob)$SRC/test*/**" || OK=1
plan phone "$OK" "valo-v$V-android.apk"

echo "keep=${KEEP[*]}"
