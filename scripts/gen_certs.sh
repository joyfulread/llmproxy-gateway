#!/bin/bash

# Verify input arguments
if [ "$#" -ne 2 ]; then
    echo "Usage: $0 <domain> <output_path>"
    echo "Example: $0 example.com ./certs"
    exit 1
fi

# Assign input arguments to variables
DOMAIN=$1
OUTPUT_PATH=$2

# Create the output directory if it doesn't exist
mkdir -p "$OUTPUT_PATH"

# Define file paths for CA certs and domain certs
CA_KEY="$OUTPUT_PATH/ca.key"
CA_CERT="$OUTPUT_PATH/ca.crt"
DOMAIN_KEY="$OUTPUT_PATH/$DOMAIN.key"
DOMAIN_CSR="$OUTPUT_PATH/$DOMAIN.csr"
DOMAIN_CERT="$OUTPUT_PATH/$DOMAIN.crt"
DOMAIN_CONFIG="$OUTPUT_PATH/$DOMAIN.cnf"

# Check if CA certs already exist, and generate them if they don't
if [ ! -f "$CA_KEY" ] || [ ! -f "$CA_CERT" ]; then
    echo "Generating CA certs..."
    openssl genpkey -algorithm RSA -out "$CA_KEY" -pkeyopt rsa_keygen_bits:2048
    openssl req -x509 -new -nodes -key "$CA_KEY" -sha256 -days 1024 -out "$CA_CERT" -subj "/C=US/ST=State/L=City/O=Organization/OU=OrgUnit/CN=certificate.com"
else
    echo "Reusing existing CA certs..."
fi

# Create a configuration file for the domain
echo "Creating configuration file for the domain..."
cat > "$DOMAIN_CONFIG" <<EOL
[ req ]
default_md = sha256
prompt = no
req_extensions = req_ext
distinguished_name = req_distinguished_name
[ req_distinguished_name ]
commonName = $DOMAIN
countryName = US
[ req_ext ]
keyUsage=critical,digitalSignature
extendedKeyUsage=serverAuth
basicConstraints=critical,CA:false
subjectAltName = @alt_names

[ alt_names ]
DNS.1 = $DOMAIN
DNS.2 = *.$DOMAIN
EOL

# Generate domain key and CSR using the config
echo "Generating domain key and CSR..."
openssl genpkey -algorithm RSA -out "$DOMAIN_KEY" -pkeyopt rsa_keygen_bits:2048
openssl req -new -key "$DOMAIN_KEY" -out "$DOMAIN_CSR" -config "$DOMAIN_CONFIG"

# Generate domain cert signed by CA
echo "Generating domain cert signed by CA..."
openssl x509 -req -in "$DOMAIN_CSR" -CA "$CA_CERT" -CAkey "$CA_KEY" -CAcreateserial -out "$DOMAIN_CERT" -days 365 -sha256 -extfile "$DOMAIN_CONFIG" -extensions req_ext

echo "Certificates generated successfully at $OUTPUT_PATH"
