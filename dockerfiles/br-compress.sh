#!/bin/bash

# Check if a path is provided
if [ $# -ne 1 ]; then
    echo "Usage: $0 <directory_path>"
    exit 1
fi

# Assign input argument to a variable
DIRECTORY=$1

# Check if the provided path is a directory
if [ ! -d "$DIRECTORY" ]; then
    echo "Error: $DIRECTORY is not a directory."
    exit 1
fi

# Compress files in the directory and its subdirectories, skipping hidden files
find "$DIRECTORY" -type f ! -name '*.br' ! -name '.*' -print0 | while IFS= read -r -d '' FILE; do
    # Compress the file using brotli
    brotli "$FILE" -f -q 11 -o "$FILE.br"
done

echo "Compression completed."
