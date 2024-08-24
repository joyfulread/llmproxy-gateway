FROM ubuntu:20.04

ARG BINARY_DIR=target/release

RUN apt-get update && apt-get install ca-certificates -y && update-ca-certificates

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY dockerfiles/openai-proxy/openai-proxy.conf .

COPY ${BINARY_DIR}/openai-proxy /bin/
RUN chmod +x /bin/openai-proxy

ENV RUST_LOG=info

ENTRYPOINT [ "/bin/openai-proxy", "-c", "/root/openai-proxy.conf" ]
