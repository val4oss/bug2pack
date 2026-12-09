#!/bin/sh

cd "$(dirname "$0")/.." || exit 1

CORE='(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)'
PRERELEASE='(-([0-9a-zA-Z-]+(\.[0-9a-zA-Z-]+)*))?'
BUILD='(\+([0-9a-zA-Z-]+(\.[0-9a-zA-Z-]+)*))?'
SEMVER_REGEX="^${CORE}${PRERELEASE}${BUILD}\$"

is_semver() {
    # Reject empty strings or strings containing newlines
    case "$1" in
        "" | *"
"*) return 1 ;;
    esac
    printf '%s\n' "$1" | grep -Eq "${SEMVER_REGEX}"
}

if [ -n "$(git status --porcelain)" ]; then
    echo "Error: working directory has uncommitted changes" >&2
    exit 1
fi

raw_version="${1#v}"
if is_semver "${raw_version}"; then
    version="${raw_version}"
else
    echo "Error: No valid semantic version provided" >&2
    exit 1
fi
current_version=$(sed -n -E 's/^version = "(.*)"/\1/p' Cargo.toml | head -n 1)
if [ "${version}" = "${current_version}" ]; then
    echo "Error: version ${version} is already the version in Cargo.toml" >&2
    exit 1
fi
echo "Versioning release ${version}..."

tag="v${version}"
if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null; then
    echo "Error: tag ${tag} already exists" >&2
    exit 1
fi

if ! just check; then
    echo "Error: checker failed"
    exit 1
fi

sed -i -E '0,/^version = ".*"/s//version = "'"${version}"'"/' Cargo.toml
cargo check --quiet || {
    echo "Error: failed to update version in Cargo.toml" >&2
    exit 1
}

INSTA_UPDATE=always cargo test --workspace >/dev/null 2>&1 || true
for f in $(find . -name "*.snap.new"); do mv "$f" "${f%.new}"; done

sed -i "s|^## \[Unreleased\]|## [Unreleased]\n\n## ${version}|" CHANGELOG.md

git add Cargo.toml Cargo.lock CHANGELOG.md

git status --porcelain | grep -E '\.snap$' | awk '{print $2}' | xargs -r git add
git commit -m "chore: release ${version}" || {
    echo "Error: failed to commit version bump" >&2
    exit 1
}

git tag -a "${tag}" -m "Release ${version}" || {
    echo "Error: failed to create tag ${tag}" >&2
    exit 1
}
echo "Release ${version} created successfully with tag ${tag}."
