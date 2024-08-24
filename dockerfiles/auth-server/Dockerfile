FROM ubuntu:20.04

ARG BINARY_DIR=target/release

RUN apt-get update && apt-get install ca-certificates -y && update-ca-certificates

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY dockerfiles/auth-server/auth-server.conf .

COPY ${BINARY_DIR}/auth-server /bin/
RUN chmod +x /bin/auth-server

ENV RUST_LOG=info

ENTRYPOINT [ "/bin/auth-server", "-c", "/root/auth-server.conf" ]
