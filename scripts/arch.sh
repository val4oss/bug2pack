#!/usr/bin/env bash
# Check the crate dependency rules of ADR 0002 and AGENTS.md.
# Reads `cargo metadata`; fails on any forbidden b2p-* dependency.
set -euo pipefail

# Allowed normal dependencies among workspace crates, per crate.
allowed_normal() {
    case "$1" in
        b2p-domain) echo "" ;;
        b2p-app) echo "b2p-domain" ;;
        b2p-bugzilla | b2p-obs | b2p-store | b2p-fake)
            echo "b2p-domain b2p-app" ;;
        b2p-tui) echo "b2p-app" ;;
        bug2pack) echo "b2p-domain b2p-app b2p-bugzilla b2p-obs" \
            "b2p-store b2p-fake b2p-tui" ;;
        *) echo "unknown workspace crate: $1" >&2; exit 2 ;;
    esac
}

# Allowed extra dev-dependencies (on top of the normal ones).
allowed_dev() {
    case "$1" in
        b2p-tui) echo "b2p-fake" ;;
        *) echo "" ;;
    esac
}

status=0
# One "crate dep kind" line per b2p-* dependency; kind is "normal",
# "build" or "dev" (null in cargo metadata means normal).
edges=$(cargo metadata --format-version 1 --no-deps | jq -r '
    .packages[] | .name as $n
    | .dependencies[] | select(.name | startswith("b2p-"))
    | "\($n) \(.name) \(.kind // "normal")"')

while read -r crate dep kind; do
    [ -z "${crate:-}" ] && continue
    ok="$(allowed_normal "$crate")"
    [ "$kind" = dev ] && ok="$ok $(allowed_dev "$crate")"
    if [[ " $ok " != *" $dep "* ]]; then
        echo "arch violation: $crate -> $dep ($kind dependency)" >&2
        status=1
    fi
done <<< "$edges"

[ "$status" -eq 0 ] && echo "arch: dependency rules respected"
exit "$status"
