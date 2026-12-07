# Multi-stage Dockerfile for Synology / fnOS NAS & Linux Cloud Servers
FROM rust:1.85-slim AS builder
WORKDIR /build
COPY Cargo.toml ./
COPY crates ./crates
COPY server ./server
RUN cargo build --release --bin tetherd --bin tether-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /build/target/release/tetherd /usr/local/bin/tetherd
COPY --from=builder /build/target/release/tether-server /usr/local/bin/tether-server
VOLUME ["/var/lib/tether"]
ENTRYPOINT ["/usr/local/bin/tetherd"]
CMD ["--data-dir", "/var/lib/tether", "--p2p-bind", "0.0.0.0:51820"]
