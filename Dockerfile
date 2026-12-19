# syntax=docker/dockerfile:1.27@sha256:4edf897a3ffa55b89f906fc8cc78afdb3f1834cc9c7083565e611a8a7d5fe99e
# Stages: dev is the development environment, check is the single gate, build compiles the
# release binary, and runtime is the deployable image.

ARG COMPONENT=veoveo-mcp-ontology

FROM rust:1.100.0-trixie@sha256:223cc32ddca8f3ee90c436dbc94b6b5f052ea7f9653c5201e9612f08ad7d21b8 AS dev
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates clang cmake git pkg-config tzdata \
    && rm -rf /var/lib/apt/lists/* /var/log/apt /var/log/dpkg.log \
    && rustup component add clippy rustfmt
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    cargo install --locked \
        cargo-nextest@0.9.148 \
        cargo-deny@0.20.2 \
        cargo-hack@0.6.45 \
        cargo-semver-checks@0.51.0 \
        cargo-insta@1.49.0
COPY env/profile.d/rust.sh /etc/profile.d/rust.sh
# A development environment installs toolchains, components and crates, so the sandbox user owns them.
RUN useradd --create-home --uid 1000 --shell /bin/bash sandbox \
    && chown -R sandbox:sandbox /usr/local/rustup /usr/local/cargo
USER sandbox

FROM dev AS source
WORKDIR /home/sandbox/src
COPY --chown=sandbox:sandbox . .

FROM source AS check
# The check and build steps keep Cargo's registry, its Git checkouts and the workspace
# target in BuildKit cache mounts of the build host, so consecutive checks reuse compiled
# crates. They run as the sandbox user, so these caches are its own, apart from the
# root-owned registry cache of the dev stage's cargo install. Factory builds never use them.
RUN --mount=type=cache,id=veoveo-mcp-ontology-cargo-registry,target=/usr/local/cargo/registry,uid=1000,sharing=locked \
    --mount=type=cache,id=veoveo-mcp-ontology-cargo-git,target=/usr/local/cargo/git,uid=1000,sharing=locked \
    --mount=type=cache,id=veoveo-mcp-ontology-target,target=/home/sandbox/src/target,uid=1000,sharing=locked \
    cargo fmt --check \
    && cargo clippy --locked --all-targets --all-features -- -D warnings \
    && cargo deny --locked check \
    && cargo hack check --each-feature --no-dev-deps \
    && cargo nextest run --locked --profile ci

FROM source AS build
ARG COMPONENT
# target/ is a cache mount, so the binary leaves it in the same step.
RUN --mount=type=cache,id=veoveo-mcp-ontology-cargo-registry,target=/usr/local/cargo/registry,uid=1000,sharing=locked \
    --mount=type=cache,id=veoveo-mcp-ontology-cargo-git,target=/usr/local/cargo/git,uid=1000,sharing=locked \
    --mount=type=cache,id=veoveo-mcp-ontology-target,target=/home/sandbox/src/target,uid=1000,sharing=locked \
    cargo build --locked --release --bin "${COMPONENT}" \
    && cp "target/release/${COMPONENT}" "/home/sandbox/${COMPONENT}"

FROM debian:trixie-slim@sha256:a29215f6a35e51e22adffa17f89e9d2ef06214e64a2bad10d765c46aea49f11f AS runtime
ARG COMPONENT
ARG VERSION
ARG REVISION
# The registration key persists under the key directory; mount a volume there to keep the
# server's namespace across container restarts.
RUN useradd --system --uid 10001 --no-create-home "${COMPONENT}" \
    && mkdir -p /var/lib/veoveo/ontology/keys \
    && chown -R "${COMPONENT}:${COMPONENT}" /var/lib/veoveo/ontology
COPY --from=build "/home/sandbox/${COMPONENT}" "/usr/local/bin/${COMPONENT}"
USER ${COMPONENT}
EXPOSE 8812
# The exec form cannot expand build arguments, so the binary path is fixed here.
ENTRYPOINT ["/usr/local/bin/veoveo-mcp-ontology"]
LABEL org.opencontainers.image.title="${COMPONENT}" \
      org.opencontainers.image.source="https://github.com/VeoveoAI/${COMPONENT}" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${REVISION}" \
      org.opencontainers.image.licenses="Apache-2.0"
