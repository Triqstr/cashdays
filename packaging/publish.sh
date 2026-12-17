#!/bin/sh
# Builds the Cashdays Flatpak, signs it and adds it to the web folder that "Check for updates"
# reads. GitHub runs this (.github/workflows/flatpak.yml); you don't need to.
#
# Usage: packaging/publish.sh <branch: next or stable> <web folder> <web address> <key id>
# BUILDER_ARGS can hold extra flatpak-builder options.
set -eu
branch=$1 site=$2 url=$3 key=$4
app=io.github.Triqstr.Cashdays
repo=$site/repo

# git doesn't keep empty folders, so put back the ones an existing repo needs.
mkdir -p "$site"
[ -f "$repo/config" ] || ostree init --repo="$repo" --mode=archive-z2
mkdir -p "$repo/tmp" "$repo/extensions" "$repo/state" "$repo/refs/heads" "$repo/refs/remotes" "$repo/refs/mirrors"

date +%s > packaging/build-time.txt
# shellcheck disable=SC2086
flatpak-builder --user --force-clean --disable-rofiles-fuse ${BUILDER_ARGS:-} \
  --default-branch="$branch" --repo="$repo" --gpg-sign="$key" \
  build-dir "packaging/$app.yml"
rm -f packaging/build-time.txt
# Keeps the newest 3 builds of each branch.
flatpak build-update-repo --gpg-sign="$key" --title="Cashdays" \
  --generate-static-deltas --prune --prune-depth=2 "$repo"

public=$(gpg --export "$key" | base64 --wrap=0)
for b in stable next; do
  [ -e "$repo/refs/heads/app/$app/x86_64/$b" ] || continue
  if [ "$b" = stable ]; then file=cashdays.flatpakref; else file=cashdays-next.flatpakref; fi
  cat > "$site/$file" <<REF
[Flatpak Ref]
Title=Cashdays
Name=$app
Branch=$b
Url=$url/repo/
SuggestRemoteName=cashdays
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
IsRuntime=false
GPGKey=$public
REF
done
# GitHub Pages must serve every file as it is.
touch "$site/.nojekyll"
cat > "$site/index.html" <<'HTML'
<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Cashdays updates</title><body style="font-family:sans-serif;max-width:40em;margin:2em auto;padding:0 1em">
<h1>Cashdays updates</h1>
<p>Cashdays gets its updates from this page. To install it, see the
<a href="https://github.com/Triqstr/cashdays#install">README</a>.</p></body></html>
HTML
