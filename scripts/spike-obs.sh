#!/usr/bin/env bash
# Slice 7 spike: record what `osc api` answers for one Package in one
# Codestream, so that b2p-obs can be written against real XML.
#
# Read-only: every call is a plain `osc api <path>` (HTTP GET). Nothing is
# ever written to the Build Service.
#
# The raw answers may hold real names, emails and private data: they go to
# a directory OUTSIDE the repository. Anonymise them (docs/TESTING.md)
# before anything is copied into crates/b2p-obs/tests/fixtures/.
#
# Usage:
#   scripts/spike-obs.sh <api-url> <project> <package> [out-dir]
# Examples:
#   scripts/spike-obs.sh https://api.opensuse.org openSUSE:Factory curl
#   scripts/spike-obs.sh https://api.suse.de SUSE:SLE-15-SP6:Update curl
set -uo pipefail

if [[ $# -lt 3 ]]; then
    sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'
    exit 2
fi

api=$1
project=$2
package=$3
out=${4:-/tmp/b2p-spike}

# The repository is the parent of this script's directory.
repo=$(realpath -m "$(dirname "$0")/..")
case "$(realpath -m "$out")/" in
    "$repo"/*)
        echo "refusing to write inside the repository: $out" >&2
        exit 2 ;;
esac

if ! command -v osc >/dev/null; then
    echo "osc is not installed: b2p shows the instance as unavailable" >&2
    exit 1
fi

host=$(sed -E 's#^[a-z]+://##; s#/.*##' <<<"$api")
dir="$out/$host/$project/$package"
mkdir -p "$dir"

# record <name> <path>: the answer, stderr and exit code of one GET.
record() {
    local name=$1 path=$2 start ms
    start=$(date +%s%N)
    osc -A "$api" api "$path" >"$dir/$name.xml" 2>"$dir/$name.stderr"
    local code=$?
    ms=$(( ($(date +%s%N) - start) / 1000000 ))
    printf '%s\t%s\texit=%s\t%sms\n' "$name" "$path" "$code" "$ms" \
        | tee -a "$dir/index.tsv"
}

: >"$dir/index.tsv"
src="/source/$project/$package"

# Version: sourceinfo, parsed spec (name, version, release).
record sourceinfo "$src?view=info&parse=1"
# Same, following links (maintenance Codestreams link to curl.NNNNN).
record sourceinfo_expanded "$src?view=info&parse=1&expand=1"
# File list and link target.
record files "$src"
record files_expanded "$src?expand=1"
# Devel project.
record meta "$src/_meta"
# Changelog (plain text, not XML).
record changes "$src/$package.changes?expand=1"
# Build status per repository and architecture, multibuild flavours too.
record build_result "/build/$project/_result?package=$package&multibuild=1&locallink=1"
# Open requests against the Package.
record requests "/request?view=collection&project=$project&package=$package&states=new,review,declined"
# Error shapes: a Package and a project that do not exist.
record missing_package "/source/$project/b2p-spike-no-such-package?view=info&parse=1"
record missing_project "/source/b2p-spike-no-such-project/$package?view=info&parse=1"

osc version >"$dir/osc-version.txt" 2>&1

echo
echo "Recorded in $dir"
echo "Anonymise before copying anything into the repository."
