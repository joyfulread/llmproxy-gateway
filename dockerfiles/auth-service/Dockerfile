FROM ubuntu:20.04

ARG BINARY_DIR=target/release

CMD [ "bash" ]

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY dockerfiles/auth-service/auth-service.conf .

COPY ${BINARY_DIR}/auth-service /bin/

ENV RUST_LOG=info

ENTRYPOINT [ "auth-service", "-c", "auth-service.conf" ]
