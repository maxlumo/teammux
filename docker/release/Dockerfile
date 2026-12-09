# The Linux release builder (board #232, scripts/release.mjs): rustc 1.99.1 on Debian bookworm, pinned by digest,
# with zig and cargo-zigbuild pinned by version as the C compiler and linker for the two MUSL STATIC targets
# (aws-lc-rs and the bundled SQLite are C). The script runs it as the host's own user, the checkout read-only.
FROM rust@sha256:e6f2cff35d0f309acf8433b4f05878ed77092602c5065cc81801177da0bb3a9c
RUN apt-get update && apt-get install -y --no-install-recommends python3-pip && rm -rf /var/lib/apt/lists/* \
 && pip3 install --no-cache-dir --break-system-packages ziglang==0.17.1 cargo-zigbuild==0.24.1 \
 && rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl \
 && chmod -R a+rX /usr/local/rustup /usr/local/cargo
