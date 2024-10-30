FROM ubuntu:22.04

ARG BINARY_DIR=binaries-linux-x86_64

RUN apt-get update && apt-get install ca-certificates -y && update-ca-certificates

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY ${BINARY_DIR}/openai-apikey-manager /bin/
RUN chmod +x /bin/openai-apikey-manager

ENV RUST_LOG=info

ENTRYPOINT [ "/bin/openai-apikey-manager", "-c", "/openai-apikey-manager.conf" ]
