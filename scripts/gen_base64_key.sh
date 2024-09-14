#!/bin/bash

# Check if the name and output directory parameters are provided
if [ "$#" -ne 2 ]; then
    echo "Usage: $0 <name> <output_directory>"
    exit 1
fi

NAME=$1
OUTPUT_DIRECTORY=$2

# Create the output directory if it doesn't exist
mkdir -p "$OUTPUT_DIRECTORY"

KEY_FILE="${OUTPUT_DIRECTORY}/${NAME}_base64key.txt"

# Generate a 64-byte random key and encode it in Base64
RANDOM_KEY=$(openssl rand -base64 64)

# Write the Base64 encoded key to a file
echo "$RANDOM_KEY" > "$KEY_FILE"

# Output key details
echo "Base64 encoded key saved to: $KEY_FILE"
echo "Key details:"
cat "$KEY_FILE"
