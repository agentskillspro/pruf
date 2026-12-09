# pruf in a container: for CI systems without Node or Rust, and air-gapped
# machines. Everything except the optional AgentSkillsPro commands runs offline.
#
#   docker build -t pruf .
#   docker run --rm -v "$PWD:/work" pruf            # check every skill in this project
#   docker run --rm -v "$PWD:/work" pruf ci . --format github

FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release --locked --bin pruf \
 && strip target/release/pruf

FROM alpine:3
RUN adduser -D -u 10001 pruf
COPY --from=build /src/target/release/pruf /usr/local/bin/pruf
USER pruf
WORKDIR /work
ENTRYPOINT ["pruf"]
