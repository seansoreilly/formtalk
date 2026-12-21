FROM node:26-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web .
RUN npm run build

FROM rust:1.100-slim AS server
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends cmake g++ make && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY samples samples
RUN cargo build --release --locked --bin formtalk

FROM gcr.io/distroless/cc-debian13:nonroot
WORKDIR /app
COPY --from=server /src/target/release/formtalk .
COPY --from=web /web/dist web/dist
COPY samples samples
ENV LISTEN=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["/app/formtalk"]
