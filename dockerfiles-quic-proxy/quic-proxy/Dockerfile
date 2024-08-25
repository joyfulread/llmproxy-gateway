FROM ubuntu:20.04

RUN apt-get update && apt-get install ca-certificates -y && update-ca-certificates

ARG CONFIG_FILE
ENV CONFIG_FILE=${CONFIG_FILE}

WORKDIR /root

COPY quic-proxy-server /bin/
RUN chmod +x /bin/quic-proxy-server

ENV RUST_LOG=info

ENTRYPOINT /bin/quic-proxy-server -c $CONFIG_FILE
