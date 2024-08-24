FROM ubuntu:20.04

ARG BINARY_DIR=target/release

CMD [ "bash" ]

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root


COPY dockerfiles/auth-server/auth-server.conf .

COPY ${BINARY_DIR}/auth-server /bin/

ENV RUST_LOG=info

ENTRYPOINT [ "auth-server", "-c", "auth-server.conf" ]
