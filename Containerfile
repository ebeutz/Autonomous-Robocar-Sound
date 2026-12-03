FROM quay.io/rockylinux/rockylinux:10 AS build
RUN dnf install -y cargo rust gcc pkgconf-pkg-config alsa-lib-devel && dnf clean all
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM quay.io/rockylinux/rockylinux:10-minimal
RUN microdnf install -y alsa-lib alsa-utils espeak-ng catatonit && microdnf clean all
WORKDIR /app
COPY --from=build /src/target/release/robocar-sound /usr/local/bin/robocar-sound
RUN mkdir music
ENTRYPOINT ["/usr/libexec/catatonit/catatonit", "--"]
CMD ["robocar-sound"]
