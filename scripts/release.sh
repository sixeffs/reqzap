#!/usr/bin/env bash
# Used by the build.
#   release.sh draft     makes a draft release from the installers and modules this run built
#   release.sh publish   publishes that draft, if master has exactly the code it was built from
set -euo pipefail

version="$(node -p 'require("./package.json").version')"
# Prints "id is-a-draft commit" for this version's releases.
releases() {
  gh api --paginate "repos/$GH_REPO/releases" \
    --jq ".[] | select(.tag_name == \"v$version\") | \"\(.id) \(.draft) \(.target_commitish)\""
}
found="$(releases)"

if grep -q " false " <<< "$found"; then
  echo "Version $version is already released."
  [ "$1" = publish ] && exit 0
  echo "Give the new code a new version number."
  exit 1
fi

case "$1" in
  draft)
    # A newer build replaces the draft of an older one.
    while read -r id _; do
      if [ -n "$id" ]; then gh api -X DELETE "repos/$GH_REPO/releases/$id"; fi
    done <<< "$found"
    files="$RUNNER_TEMP/files"
    gh run download "$GITHUB_RUN_ID" --dir "$files"
    node scripts/changelog.mjs notes > "$RUNNER_TEMP/notes.md"
    shopt -s nullglob
    installers=("$files"/build-*/target/release/bundle/*/*.{exe,dmg,deb,rpm,tar.gz})
    # Modules run on every system, so the copy built on Linux is enough.
    modules=("$files"/build-Linux/registry/*.reqzap "$files"/build-Linux/registry/index.json)
    if [ "${#installers[@]}" -ne 5 ]; then
      echo "Expected one installer each for Windows and macOS and three for Linux, but found ${#installers[@]}."
      exit 1
    fi
    gh release create "v$version" --draft --target "$GITHUB_SHA" --title "Reqzap $version" \
      --notes-file "$RUNNER_TEMP/notes.md" "${installers[@]}" "${modules[@]}"
    ;;
  publish)
    if [ -z "$found" ]; then
      echo "Version $version has no draft release, so there is nothing to publish."
      exit 0
    fi
    read -r id _ built <<< "$found"
    git fetch --quiet --depth 1 origin "$built"
    if [ "$(git rev-parse "$built^{tree}")" != "$(git rev-parse "HEAD^{tree}")" ]; then
      echo "master differs from the code the draft was built from. Push it to release/$version to build it again."
      exit 1
    fi
    gh api -X PATCH "repos/$GH_REPO/releases/$id" -F draft=false -f target_commitish="$GITHUB_SHA" \
      -f make_latest=true --jq .html_url
    ;;
esac
