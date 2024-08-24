# Instructions

cd to the root of the project and run the following command to build the docker image

```bash
docker compose -f ./dockerfiles/compose.yaml build --build-arg BINARY_DIR=target/release
```
