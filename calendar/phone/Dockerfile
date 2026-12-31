# Builds the calendar for an aarch64 phone, on an aarch64 machine.
FROM debian:trixie-slim
RUN apt-get update -q && apt-get install -yq --no-install-recommends \
    build-essential ca-certificates clang cmake curl git mold pkg-config xz-utils \
    libfontconfig-dev libfreetype-dev libssl-dev libwayland-dev libxkbcommon-dev \
    python3-fonttools && rm -rf /var/lib/apt/lists/*
RUN set -e; cd /tmp; name=rust-1.101.0-aarch64-unknown-linux-gnu; \
    for part in "" .sha256; do curl -fsSLO https://static.rust-lang.org/dist/$name.tar.xz$part; done; \
    sha256sum -c $name.tar.xz.sha256; tar xf $name.tar.xz; \
    $name/install.sh --components=rustc,cargo,rust-std-aarch64-unknown-linux-gnu; rm -rf /tmp/rust-*
WORKDIR /src
