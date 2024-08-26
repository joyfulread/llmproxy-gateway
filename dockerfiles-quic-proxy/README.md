### 1. 安装docker

```sh
apt update

curl -fsSL https://get.docker.com -o get-docker.sh
sudo sh get-docker.sh
service docker start

docker pull ubuntu:20.04
```

### 2. 部署服务

sftp:
```sh
put compose.yaml
put -r quic-proxy/
```

先`cd dockerfiles`

- 更新镜像：`docker compose build`
- 启动服务：`docker compose up -d`
- 重启服务：`docker compose restart`
- 重启某个服务：`docker compose restart <service>`
- 查看进程：`docker compose ps`
- 查看日志：`docker compose logs -f`
- 查看某个服务的日志：`docker compose logs -f <service>`
- 结束服务：`docker compose down`

### 3. 证书更新重启脚本

/etc/letsencrypt/renewal-hooks/post/00_reload.sh
```sh
#!/bin/bash
set -e

cd /root

if docker compose restart node > /dev/null 2>&1; then
  echo "Successfully restarted proxy node."
else
  echo "Failed to restart proxy node." >&2
  exit 1
fi
```

chmod +x /etc/letsencrypt/renewal-hooks/post/00_reload.sh
