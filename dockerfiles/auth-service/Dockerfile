FROM ubuntu:20.04

ARG BINARY_DIR=target/release

RUN apt-get update && apt-get install ca-certificates -y && update-ca-certificates

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY dockerfiles/auth-service/auth-service.conf .

COPY ${BINARY_DIR}/auth-service /bin/
RUN chmod +x /bin/auth-service

ENV RUST_LOG=info

ENTRYPOINT [ "/bin/auth-service", "-c", "/root/auth-service.conf" ]
