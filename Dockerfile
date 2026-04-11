# Stage 1: Builder
FROM rust:1.85-bookworm AS builder

WORKDIR /build

RUN apt-get update && apt-get install -y \
    libssl-dev \
    pkg-config \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
COPY packages/ ./packages/
COPY apps/guild/ ./apps/guild/
COPY prisma/ ./prisma/

RUN cargo build --release -p gam-guild

# Stage 2: Runtime
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y \
    libssl3 \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /build/target/release/gam-guild /app/

ENV DATABASE_URL=postgresql://postgres:postgres@localhost:5432/gam_db
ENV JWT_SECRET=dev-secret-key
ENV JWT_EXPIRES_HOURS=24

EXPOSE 8834

CMD ["/app/gam-guild"]