FROM ubuntu:20.04

ARG BINARY_DIR=target/release

CMD [ "bash" ]

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY ${BINARY_DIR}/openai-proxy /bin/

ENV RUST_LOG=info

ENTRYPOINT [ "openai-proxy", "-c", "/run/secrets/openai-proxy.conf" ]
