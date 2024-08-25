FROM ubuntu:20.04

ARG BINARY_DIR=binaries-linux-x86_64

RUN apt-get update && apt-get install ca-certificates -y && update-ca-certificates

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY ${BINARY_DIR}/email-service /bin/
RUN chmod +x /bin/email-service

ENV RUST_LOG=info

ENTRYPOINT [ "/bin/email-service", "-c", "/email-service.conf" ]
