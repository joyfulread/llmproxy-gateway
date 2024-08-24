FROM ubuntu:20.04

ARG BINARY_DIR=target/release

RUN apt-get update && apt-get install ca-certificates -y && update-ca-certificates

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY dockerfiles/email-service/email-service.conf .

COPY ${BINARY_DIR}/email-service /bin/
RUN chmod +x /bin/email-service

ENV RUST_LOG=info

ENTRYPOINT [ "/bin/email-service", "-c", "/root/email-service.conf" ]
