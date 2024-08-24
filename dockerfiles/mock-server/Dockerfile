FROM ubuntu:20.04

ARG BINARY_DIR=target/release

CMD [ "bash" ]

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY ${BINARY_DIR}/mock-server-deploy /bin/mock-server

ENV RUST_LOG=info

ENTRYPOINT [ "mock-server", "/var/run/llm4free-sockets/mock-server.sock" ]
