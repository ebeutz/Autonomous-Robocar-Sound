FROM docker.io/library/rust:1-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends libasound2-dev pkg-config && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM docker.io/library/debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends libasound2 espeak-ng alsa-utils tini && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /src/target/release/robocar-sound /usr/local/bin/robocar-sound
RUN mkdir music
ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["robocar-sound"]
