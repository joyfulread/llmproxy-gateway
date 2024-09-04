FROM ubuntu:20.04

ARG BINARY_DIR=binaries-linux-x86_64

RUN apt-get update && apt-get install ca-certificates -y && update-ca-certificates

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY ${BINARY_DIR}/openai-proxy /bin/
RUN chmod +x /bin/openai-proxy

ENV RUST_LOG=debug

ENTRYPOINT [ "/bin/openai-proxy", "-c", "/openai-proxy.conf" ]
