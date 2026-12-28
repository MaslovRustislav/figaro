FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
RUN cargo build --release --locked || cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 gateway && mkdir /data && chown gateway /data
COPY --from=build /src/target/release/figaro-gateway /usr/local/bin/gateway
USER gateway
ENV GATEWAY_TOKENS=/data/tokens
EXPOSE 8080
ENTRYPOINT ["gateway"]
CMD ["serve"]
