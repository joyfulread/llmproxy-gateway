# 运维指南

## 空机部署

### 0. 时区
```sh
timedatectl set-timezone Asia/Shanghai
```

### 1. 安装docker
```sh
apt update

apt-get install docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
service docker start

docker pull ubuntu:22.04
```

### 2. host机创建socket文件夹

```sh
mkdir /var/run/llm4free-sockets
chmod 777 /var/run/llm4free-sockets
```

### 3. host机安装mariadb并使用systemctl管理

```sh
apt install mariadb-server
systemctl start mariadb.service
mysql_secure_installation #(只有password: N)
```

### 4. let’s encrypt TLS (DIGITALOCEAN DNS)

```sh
# install python
apt update
apt install python3 python3-venv libaugeas0
apt-get remove certbot

# install certbot
python3 -m venv /opt/certbot/
/opt/certbot/bin/pip install --upgrade pip
/opt/certbot/bin/pip install certbot certbot
ln -s /opt/certbot/bin/certbot /usr/bin/certbot

# install DNS plugin (DIGITAL OCEAN)
/opt/certbot/bin/pip install certbot-dns-digitalocean

# digital ocean secrets
mkdir -p .secrets/certbot
vim .secrets/certbot/digitalocean.ini
# dnsdigitaloceantoken = xxxx
chmod 600 .secrets/certbot/digitalocean.ini

# get cert
certbot certonly \
  --dns-digitalocean \
  --dns-digitalocean-credentials ~/.secrets/certbot/digitalocean.ini \
  -d llm4free.com \
  -d '*.llm4free.com'

# upgrade occasionally
/opt/certbot/bin/pip install --upgrade certbot certbot-dns-digitalocean
```

### 5. 配置DNS A记录 指向服务器

- `llm4free.com`
- `www.llm4free.com`
- `api.llm4free.com`

### 6. 部署kvrocks

配置文件：`/var/lib/kvrocks/kvrocks.conf`

### 7. QUIC代理

- 配置DNS A记录 指向`openai-node-0.llmproxy.co`
- TLS证书，参考certbot

详见`../dockerfiles-quic-proxy/README.md`

### 8. Generate keys

```sh
./gen_key.sh refresh .secrets
./gen_key.sh auth .secrets
./gen_key.sh access .secrets
```

### 9. 部署服务

sftp:
```sh
put -r binaries-linux-x86_64/ /root/
put -r dockerfiles/ /root/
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

### 10. host运行网关

二进制：
```sh
cp binaries-linux-x86_64/llmproxy-gateway /bin/
```

systemctl
```sh
cp dockerfiles/gateway/llmproxy-gateway.service /etc/systemd/system/
```

- 配置文件：
```sh
cp dockerfiles/gateway/llmproxy-gateway.conf /etc/
cp dockerfiles/gateway/llmproxy-gateway-proxy.conf /etc/
```

#### 运维指令

- 启动：`systemctl start llmproxy-gateway.service`
- 测试配置文件（重启前永远先跑这个！）：`llmproxy-gateway -t -c /etc/llmproxy-gateway.conf -p /etc/llmproxy-gateway-proxy.conf`
- 重启服务（更新配置或二进制）：`systemctl reload llmproxy-gateway.service`
- 查看日志：`journalctl -u llmproxy-gateway.service`
- 查看错误日志：`tail -f /var/log/gateway_error.log`
- 停止服务：`systemctl stop llmproxy-gateway.service`

### 11. 证书更新重启脚本

/etc/letsencrypt/renewal-hooks/post/00_reload_gateway.sh
```sh
#!/bin/bash
set -e

if systemctl reload llmproxy-gateway.service; then
  echo "Successfully reloaded llmproxy-gateway.service."
else
  echo "Failed to reload llmproxy-gateway.service." >&2
  exit 1
fi
```

/etc/letsencrypt/renewal-hooks/post/01_reload_openai_proxy.sh
```sh
#!/bin/bash
set -e

cd /root/dockerfiles

if docker compose restart openai-proxy > /dev/null 2>&1; then
  echo "Successfully restarted openai-proxy."
else
  echo "Failed to restart openai-proxy." >&2
  exit 1
fi
```

chmod +x /etc/letsencrypt/renewal-hooks/post/00_reload_gateway.sh
chmod +x /etc/letsencrypt/renewal-hooks/post/01_reload_openai_proxy.sh

### 微软SMTP AUTH邮箱配置

主要参考
1. [SMTP AUTH](https://learn.microsoft.com/en-us/exchange/mail-flow-best-practices/how-to-set-up-a-multifunction-device-or-application-to-send-email-using-microsoft-365-or-office-365)/
2. [SMTP OAUTH](https://learn.microsoft.com/en-us/exchange/client-developer/legacy-protocols/how-to-authenticate-an-imap-pop-smtp-application-by-using-oauth)

- `https://admin.exchange.microsoft.com` Settings -> Mail Flow -> uncheck TURN OFF SMTP AUTH
- `https://entra.microsoft.com` Identity -> Overview -> Properties -> Manage security defaults -> Disabled
- `https://entra.microsoft.com` Applications -> App registrations -> Certificates & secrets -> New client secret
- `https://admin.exchange.microsoft.com` Powershell -> `New-ServicePrincipal` -> `Add-MailboxPermission`

## Database配置

配置文件
```sh
cp dockerfiles/mariadb/my.cnf /etc/
systemctl restart mariadb.service
```

```sh
./binaries-linux-x86_64/migration up -u mysql://root:password@127.0.0.1:3306/llm4free
```
