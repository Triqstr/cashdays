#!/bin/sh
# Puts the finished page in the project that shows it on the web. GitHub runs this
# (.github/workflows/phone-page.yml); you don't need to.
#
# Usage: web/publish.sh <address of the web project> <what this page was made from>
# It only adds to that project: its other files and its history stay as they are.
set -eu
site=$1 from=$2
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
git clone -q --depth=1 "$site" "$tmp/site"
# On the web the page is called balances.html.
cp index.html "$tmp/site/balances.html"
cp sw.js manifest.webmanifest icon-192.png icon-512.png "$tmp/site/"
cd "$tmp/site"
git add -A
if git diff --cached --quiet; then echo "Nothing new to put online."; exit 0; fi
git -c user.name="github-actions" -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
  commit -q -m "Phone page from $from"
git push -q origin HEAD
echo "Uploaded:"; git show --stat --format=%s HEAD
