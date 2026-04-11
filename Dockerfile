# Runtime stage only - use prebuilt binary
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y \
    libssl3 \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY target/release/gam-guild /app/

ENV DATABASE_URL=postgresql://postgres:postgres@localhost:5432/gam_db
ENV JWT_SECRET=dev-secret-key
ENV JWT_EXPIRES_HOURS=24

EXPOSE 8834

CMD ["/app/gam-guild"]