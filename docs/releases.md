# Releasing Toolsite

A manual run of [Release](../.github/workflows/release.yml) builds and tests the packages. Only pushing a stable version tag such as `v0.1.0` runs the signing and publishing job. This workflow never deploys a site.

## Rehearse

1. Set the same stable version in [the server](../Cargo.toml) and [the CLI](../cli/Cargo.toml). Match the Helm chart version and app version in [Chart.yaml](../deploy/helm/toolsite/Chart.yaml). Commit the changes and both lockfiles if they changed.
2. On GitHub, run **Actions → Release → Run workflow** from the intended branch. The repository needs Linux x64 and ARM64, macOS Intel and Apple Silicon, and Windows x64 runners. Check runner availability and billing before starting.
3. Download the `downloads` artifact. It contains four server archives, five CLI archives, five npm packages, a Homebrew formula, a Helm package, a pinned Compose file, two SPDX dependency inventories and `SHA256SUMS`. The inventories describe the Cargo lockfiles, including development and platform-specific packages.
4. Exercise a fresh installation and an upgrade from a backup using a disposable test site. The manual run checks native binaries and Linux container persistence. It leaves the registry, release page and public signatures untouched.

## Publish

After the rehearsal passes, push the matching tag from the tested commit. For example, for version 0.1.0 run `git tag -a v0.1.0 -m "Toolsite 0.1.0"` and `git push origin v0.1.0`. Limit who can create release tags using repository rulesets.

The publish job uses GitHub's short-lived token and OIDC identity. It signs the checksum file with Cosign, publishes a Linux amd64/arm64 image to GHCR, signs the image by digest and creates the GitHub release. It moves `latest` when GitHub reports the new tag as the latest release. No permanent signing key is needed.

For the first release, check the GHCR package visibility before announcing. A newly created package can be private even for a public repository. Verify a pull without registry credentials and check both platforms with `docker buildx imagetools inspect ghcr.io/bherbruck/toolsite:v0.1.0`. A failed publish can leave an image on GHCR. Check the job log and registry before retrying. Never reuse a published tag for different source.

## Verify a download

Download the desired file, `SHA256SUMS` and `SHA256SUMS.bundle` from the same release. With [Cosign](https://docs.sigstore.dev/cosign/system_config/installation/) installed, select the actual version and file. This example uses a Linux x64 CLI.

```sh
set -eu
tag=v0.1.0
file="toolsite-cli-$tag-linux-amd64.tar.gz"
identity="https://github.com/bherbruck/toolsite/.github/workflows/release.yml@refs/tags/$tag"
issuer=https://token.actions.githubusercontent.com
cosign verify-blob --bundle SHA256SUMS.bundle \
  --certificate-identity "$identity" --certificate-oidc-issuer "$issuer" SHA256SUMS
awk -v file="$file" '$2 == file {print}' SHA256SUMS | shasum -a 256 -c -
```

For a container, use the immutable digest printed in the release notes. Use the same identity and issuer as above.

```sh
cosign verify --certificate-identity "$identity" --certificate-oidc-issuer "$issuer" \
  "ghcr.io/bherbruck/toolsite@${DIGEST:?Set DIGEST to the sha256 digest from the release}"
```

## Local checks

From the repository root, use Python 3.11+, stable Rust and Docker Compose v2. The example targets a Linux x64 machine. Choose your native target in [the release matrix](../.github/workflows/release.yml).

```sh
python3 -B scripts/test-release.py
cargo test --release --locked --manifest-path cli/Cargo.toml
cargo build --release --locked --manifest-path cli/Cargo.toml
python3 scripts/release.py package cli linux-amd64
cargo build --release --locked --bin toolsite
python3 scripts/release.py package server linux-amd64
mkdir -p dist/image/amd64
tar -xzf "dist/toolsite-server-$(python3 scripts/release.py version)-linux-amd64.tar.gz" -C dist/image/amd64
docker build -f deploy/docker/Dockerfile -t toolsite:smoke dist/image
scripts/smoke-container.sh toolsite:smoke
```

The smoke test creates a temporary Compose project and volume. It checks health, creates a synthetic account, replaces the container and verifies the account survives. It removes its own test volume afterward.
