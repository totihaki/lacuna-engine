# syntax=docker/dockerfile:1

FROM rust:1-slim-bookworm AS builder
WORKDIR /build

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY tests ./tests
COPY schema ./schema

RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    python3 \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /build/target/release/lacuna-engine /usr/local/bin/lacuna-engine
COPY viewer ./viewer
COPY showcases ./showcases
COPY data ./data
COPY scripts ./scripts
COPY schema ./schema

EXPOSE 8099

ENTRYPOINT ["lacuna-engine"]
CMD ["--help"]
