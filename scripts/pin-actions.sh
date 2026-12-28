#!/usr/bin/env bash
# Pins every GitHub Action of .github/workflows to the commit its tag points to today:
#
#   - uses: actions/checkout@v7   →   - uses: actions/checkout@<40 hex digits> # v7
#
# A tag can be moved to other code by whoever takes over the action's repository; a commit
# cannot. Dependabot keeps both the hash and the comment up to date. Needs `gh`, signed in,
# with access to public repositories. Read the diff before committing: this trusts the tags as
# they are at the moment it runs.
set -euo pipefail
cd "$(dirname "$0")/.."

grep -hoE 'uses: [A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+@v[0-9][A-Za-z0-9_.-]*' .github/workflows/*.yml |
  sort -u | while read -r _ action; do
  repository=${action%@*} tag=${action#*@}
  # `commits/<tag>` follows annotated tags to the commit.
  sha=$(gh api "repos/$repository/commits/$tag" --jq .sha)
  if ! [[ $sha =~ ^[0-9a-f]{40}$ ]]; then
    echo "no commit for $action" >&2
    exit 1
  fi
  sed -i -E "s|uses: $repository@$tag\$|uses: $repository@$sha # $tag|" .github/workflows/*.yml
  echo "$repository $tag $sha"
done
