FROM ubuntu:20.04

ARG BINARY_DIR=target/release

CMD [ "bash" ]

# for the unix socket
VOLUME /var/run/llm4free-sockets

WORKDIR /root

COPY dockerfiles/email-service/email-service.conf .

COPY ${BINARY_DIR}/email-service /bin/

ENV RUST_LOG=info

ENTRYPOINT [ "email-service", "-c", "email-service.conf" ]
