FROM ubuntu:20.04

ARG BINARY_DIR=binaries-linux-x86_64

RUN apt-get update && apt-get install ca-certificates -y && update-ca-certificates

# for the unix socket
VOLUME /var/run/llm4free-sockets
VOLUME /assets

WORKDIR /root

COPY ${BINARY_DIR}/static-web-server /bin/
RUN chmod +x /bin/static-web-server

ENV RUST_LOG=info

ENTRYPOINT [ "/bin/static-web-server", "-c", "/static-web-server.conf" ]
