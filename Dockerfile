# syntax=docker/dockerfile:1

FROM rust:1-slim AS builder
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config \
    && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml ./
COPY src ./src
COPY static ./static
RUN cargo build --release && strip target/release/proxydash

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /src/target/release/proxydash /usr/local/bin/proxydash
VOLUME ["/etc/proxydash"]
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/proxydash"]
CMD ["--config", "/etc/proxydash/proxydash.toml"]
