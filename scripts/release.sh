#!/usr/bin/env bash
# Used by the build.
#   release.sh draft     makes a draft release from what this run built: a version of the app, or
#                        on a branch called release/modules-VERSION, of the modules alone
#   release.sh publish   publishes a draft, if master has exactly the code it was built from
set -euo pipefail

app="$(node -p 'require("./package.json").version')"
modules="$(node scripts/changelog.mjs modules)"
# Prints "id is-a-draft commit" for the releases with this tag.
releases() {
  gh api --paginate "repos/$GH_REPO/releases" \
    --jq ".[] | select(.tag_name == \"$1\") | \"\(.id) \(.draft) \(.target_commitish)\""
}
five() {
  if [ "$#" -ne 5 ]; then
    echo "Expected one installer each for Windows and macOS and three for Linux, but found $#."
    exit 1
  fi
}

draft() {
  local tag="v$app" title="Reqzap $app" files="$RUNNER_TEMP/files" found installers packed
  case "$GITHUB_REF_NAME" in release/modules-*) tag="modules-$modules" title="Modules $modules" ;; esac
  found="$(releases "$tag")"
  if grep -q " false " <<< "$found"; then
    echo "$title is already released. Give the new code a new version number."
    exit 1
  fi
  shopt -s nullglob
  gh run download "$GITHUB_RUN_ID" --dir "$files"
  if [ "$tag" = "v$app" ]; then
    installers=("$files"/build-*/target/release/bundle/*/*.{exe,dmg,deb,rpm,tar.gz})
  else
    # The app finds modules only in the newest release, and so do people who look for an installer.
    # So this release offers the same installers again, and the app's own code can't have changed.
    git fetch --quiet --depth 1 origin "refs/tags/v$app:refs/tags/v$app"
    if ! git diff --exit-code --stat "v$app" HEAD -- ui src-tauri wit crates/core/src crates/core/Cargo.toml Cargo.toml Cargo.lock package.json package-lock.json; then
      echo "The app itself has changed since $app, so this needs a new version of the app."
      exit 1
    fi
    gh release download "v$app" --dir "$files/app" --pattern '*.exe' --pattern '*.dmg' --pattern '*.deb' --pattern '*.rpm' --pattern '*.tar.gz'
    installers=("$files"/app/*)
  fi
  five "${installers[@]}"
  # Modules run on every system, so the copy built on Linux is enough.
  packed=("$files"/build-Linux/registry/*.reqzap "$files"/build-Linux/registry/index.json)
  if [ "${#packed[@]}" -ne "$(($(ls modules/*/module.json | wc -l) + 1))" ]; then
    echo "Expected every module and index.json, but found ${#packed[@]} files."
    exit 1
  fi
  # A newer build replaces the draft of an older one.
  while read -r id _; do
    if [ -n "$id" ]; then gh api -X DELETE "repos/$GH_REPO/releases/$id"; fi
  done <<< "$found"
  node scripts/changelog.mjs notes "${tag#v}" > "$RUNNER_TEMP/notes.md"
  gh release create "$tag" --draft --target "$GITHUB_SHA" --title "$title" \
    --notes-file "$RUNNER_TEMP/notes.md" "${installers[@]}" "${packed[@]}"
}

publish() {
  local found id built
  found="$(releases "$1")"
  if grep -q " false " <<< "$found"; then
    echo "$1 is already released."
    return
  fi
  if [ -z "$found" ]; then
    echo "$1 has no draft release, so there is nothing to publish."
    return
  fi
  read -r id _ built <<< "$found"
  git fetch --quiet --depth 1 origin "$built"
  if [ "$(git rev-parse "$built^{tree}")" != "$(git rev-parse "HEAD^{tree}")" ]; then
    echo "master differs from the code the draft of $1 was built from. Push it to its release branch to build it again."
    exit 1
  fi
  gh api -X PATCH "repos/$GH_REPO/releases/$id" -F draft=false -f target_commitish="$GITHUB_SHA" \
    -f make_latest=true --jq .html_url
}

case "$1" in
  draft) draft ;;
  publish)
    publish "v$app"
    publish "modules-$modules"
    ;;
esac
