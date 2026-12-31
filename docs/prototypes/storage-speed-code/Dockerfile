FROM rust:1-slim-bookworm
WORKDIR /b
COPY Cargo.toml Cargo.lock count.c ./
COPY src src
RUN cargo build --release && cp target/release/speed /usr/local/bin/speed && apt-get update -qq && apt-get install -y -qq gcc procps >/dev/null && gcc -shared -fPIC -o /count.so count.c -ldl
