#!/usr/bin/env bash
# Create GitHub issues from docs/wave-issues.md.
#
# Usage: scripts/create-issues.sh [--repo owner/name] [--dry-run]
#
# Safe to run again: labels are updated in place and an issue whose title already
# exists (open or closed) is skipped. --dry-run prints what would be created and
# does not call gh.
set -euo pipefail

repo="portage667/portage-contracts"
dry_run=0
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source_file="$root/docs/wave-issues.md"

while [ $# -gt 0 ]; do
  case "$1" in
    --repo)
      [ $# -ge 2 ] || { echo "--repo needs owner/name" >&2; exit 2; }
      repo="$2"
      shift 2
      ;;
    --repo=*) repo="${1#--repo=}"; shift ;;
    --dry-run) dry_run=1; shift ;;
    -h | --help) sed -n '2,8p' "${BASH_SOURCE[0]}"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

[[ "$repo" == */* ]] || { echo "--repo must be owner/name" >&2; exit 2; }
[ -f "$source_file" ] || { echo "missing $source_file" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# One set of files per "## " section: NNN.title, NNN.complexity, NNN.type and
# NNN.body. "## " lines inside code fences are ignored.
awk -v dir="$work" '
  { sub(/\r$/, "") }
  /^```/ { fence = !fence }
  !fence && /^## / {
    n++; base = sprintf("%s/%03d", dir, n)
    print substr($0, 4) > (base ".title")
    printf "" > (base ".body")
    next
  }
  !n { next }
  !fence && /^- Complexity: / { print tolower($3) > (base ".complexity"); next }
  !fence && /^- Type: / { print tolower($3) > (base ".type"); next }
  { print > (base ".body") }
' "$source_file"

shopt -s nullglob
titles=("$work"/*.title)
[ ${#titles[@]} -gt 0 ] || { echo "no issues found in $source_file" >&2; exit 1; }

# Check every section before creating anything.
for title_file in "${titles[@]}"; do
  base="${title_file%.title}"
  title="$(cat "$title_file")"
  case "$(cat "$base.complexity" 2>/dev/null)" in
    trivial | medium | high) ;;
    *) echo "bad or missing Complexity: $title" >&2; exit 1 ;;
  esac
  [ -s "$base.type" ] || { echo "missing Type: $title" >&2; exit 1; }
  for heading in "### Summary" "### Acceptance Criteria" "### Tech Stack"; do
    grep -qx "$heading" "$base.body" || { echo "missing '$heading': $title" >&2; exit 1; }
  done
done

label() { # name color description
  if [ "$dry_run" -eq 1 ]; then
    echo "label: $1"
  else
    gh label create "$1" --repo "$repo" --color "$2" --description "$3" --force >/dev/null
  fi
}

label "complexity:trivial" "c2e0c6" "Wave complexity: 100 points"
label "complexity:medium" "fbca04" "Wave complexity: 150 points"
label "complexity:high" "d93f0b" "Wave complexity: 200 points"
for type in $(cat "$work"/*.type | sort -u); do
  label "type:$type" "1d76db" "Kind of change: $type"
done

existing="$work/existing"
: >"$existing"
if [ "$dry_run" -eq 0 ]; then
  gh issue list --repo "$repo" --state all --limit 1000 --json title --jq '.[].title' |
    tr -d '\r' >"$existing"
fi

created=0
skipped=0
for title_file in "${titles[@]}"; do
  base="${title_file%.title}"
  title="$(cat "$title_file")"
  complexity="$(cat "$base.complexity")"
  type="$(cat "$base.type")"
  if grep -qxF -- "$title" "$existing"; then
    echo "skip (exists): $title"
    skipped=$((skipped + 1))
    continue
  fi
  if [ "$dry_run" -eq 1 ]; then
    echo "would create: $title [complexity:$complexity, type:$type]"
  else
    gh issue create --repo "$repo" --title "$title" --body-file "$base.body" \
      --label "complexity:$complexity" --label "type:$type"
  fi
  created=$((created + 1))
done

if [ "$dry_run" -eq 1 ]; then
  echo "dry run for $repo: $created issues"
else
  echo "$repo: $created created, $skipped skipped"
fi
