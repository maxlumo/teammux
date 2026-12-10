# Board #236 (ruling 236-1): the ONE image that builds the clients' Noise module
# (src/lib/core/noise/). rust pinned by digest; the wasm32 target and
# wasm-bindgen-cli at the version the wrapper crate pins, installed --locked.
# `pnpm run noise:wasm` builds this image (its tag is the hash of this file)
# and runs the build in it; nothing here runs on the host.
FROM rust@sha256:e6f2cff35d0f309acf8433b4f05878ed77092602c5065cc81801177da0bb3a9c
RUN rustup target add wasm32-unknown-unknown \
 && cargo install wasm-bindgen-cli --version 0.2.130 --locked \
 && rm -rf /usr/local/cargo/registry
