# Where the release command starts each Linux asset (board #232, scripts/release-smoke.sh): debian 12 pinned by digest,
# with qemu-user so the aarch64 asset is started under user-mode emulation (no binfmt, no host change). Run with no
# network. The base is pinned; the qemu-user package is whatever bookworm serves when the image is built.
FROM debian@sha256:1d04200c2ece1d4d75a2a6f8e11ebce7d86a2ae28b34bb2c9cbb3ee9f4953e75
RUN apt-get update && apt-get install -y --no-install-recommends qemu-user && rm -rf /var/lib/apt/lists/*
