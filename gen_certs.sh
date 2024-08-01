#!/bin/bash

# Check if the required domain and output path is provided
if [ "$#" -ne 2 ]; then
    echo "Usage: $0 <domain> <output_path>"
    echo "Example: $0 example.com ./certs"
    exit 1
fi

DOMAIN=$1
OUTPUT_PATH=$2

# Create the output directory if it doesn't exist
mkdir -p "$OUTPUT_PATH"

# Generate CA private key
CA_KEY="${OUTPUT_PATH}/ca.key"
openssl genrsa -out "$CA_KEY" 2048

# Generate CA certificate
CA_CERT="${OUTPUT_PATH}/ca.crt"
openssl req -x509 -new -nodes -key "$CA_KEY" -sha256 -days 365 -out "$CA_CERT" -subj "/C=US/ST=State/L=City/O=My Certificate Authority/CN=My CA"

# Generate server private key
SERVER_KEY="${OUTPUT_PATH}/$DOMAIN.key"
openssl genrsa -out "$SERVER_KEY" 2048

# Generate a certificate signing request (CSR) for the server
SERVER_CSR="${OUTPUT_PATH}/$DOMAIN.csr"
openssl req -new -key "$SERVER_KEY" -out "$SERVER_CSR" -subj "/C=US/ST=State/L=City/O=Organization/CN=$DOMAIN"

# Generate a self-signed certificate using CA to sign the server certificate
SERVER_CERT="${OUTPUT_PATH}/$DOMAIN.crt"
openssl x509 -req -in "$SERVER_CSR" -CA "$CA_CERT" -CAkey "$CA_KEY" -CAcreateserial -out "$SERVER_CERT" -days 365 -sha256

# Clean up the CSR if desired
rm -f "$SERVER_CSR"

echo "Generated TLS certificate for $DOMAIN:"
echo "  CA Key: $CA_KEY"
echo "  CA Certificate: $CA_CERT"
echo "  Server Key: $SERVER_KEY"
echo "  Server Certificate: $SERVER_CERT"
