#!/bin/bash

# Check if a name parameter is provided
if [ "$#" -ne 1 ]; then
    echo "Usage: $0 <name>"
    exit 1
fi

NAME=$1
PRIVATE_KEY_FILE="keys/eddsa_${NAME}_private.pem"
PUBLIC_KEY_FILE="keys/eddsa_${NAME}_public.pem"

# Generate the EDDSA private key
openssl genpkey -algorithm ED25519 -out "$PRIVATE_KEY_FILE"

# Extract the EDDSA public key from the private key
openssl pkey -in "$PRIVATE_KEY_FILE" -pubout -out "$PUBLIC_KEY_FILE"

# Optional: Verify the keys
echo "Private key saved to: $PRIVATE_KEY_FILE"
echo "Public key saved to: $PUBLIC_KEY_FILE"
echo "Private key details:"
openssl pkey -in "$PRIVATE_KEY_FILE" -text -noout
echo "Public key details:"
openssl pkey -in "$PUBLIC_KEY_FILE" -pubin -text -noout
