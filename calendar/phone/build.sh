#!/bin/sh
# Builds the calendar for the phone in a container on another machine and
# brings the program back: phone/build.sh [ssh host]
set -e
host=${1:-naboo}
cd "$(dirname "$0")/.."
ssh "$host" 'rm -rf notboring-build/src && mkdir -p notboring-build/src notboring-build/cache'
# `m` gives the files the time of now: cargo passes over a change that is older
# than its last build.
COPYFILE_DISABLE=1 tar --no-xattrs --exclude ./target --exclude ./phone/out -cf - . |
    ssh "$host" 'tar xmf - -C notboring-build/src'
ssh "$host" 'cd notboring-build && docker build -q -t notboring-build:trixie - < src/phone/Dockerfile &&
    docker run --rm --user "$(id -u):$(id -g)" -e CARGO_HOME=/cache/cargo -e CARGO_TARGET_DIR=/cache/target \
        -v "$PWD/src:/src" -v "$PWD/cache:/cache" notboring-build:trixie cargo build --release --locked'
mkdir -p phone/out
scp -q "$host:notboring-build/cache/target/release/notboring-calendar" phone/out/
ls -l phone/out/notboring-calendar
