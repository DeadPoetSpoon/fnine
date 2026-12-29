<p align="center"><img src="static/icons/fnine.svg" width="112" height="112" alt="FNine 四九图标"></p>

# FNine

**一个简单直接、可自行部署的电子家庭书架。**

[English](README.md) · [简体中文](README_zh.md)

当前版本：**0.14.0**。

把 EPUB 放上书架，打开阅读，在想回来的地方留一枚书签。FNine 可在浏览器中使用，也可安装为 Edge 应用；记录以本地 TOML 文件保存，无需数据库服务。

## 名称由来

FNine 来自 **four nine——四九**，即《梁山伯与祝英台》中的书童四九，取其忠厚、憨直之意。我们希望它成为一个可靠的家庭藏书之所，操作简单直接。墨绿与暖白的图标以四道书脊，以及暗示数字 9 的留白环和回转尾线，含蓄呼应“四九”。

## 产品理念

电子书架应遵循现实书架中熟悉的逻辑：放书、找书、读书、留下书签。FNine 倾向明确的操作与少量实用功能，阅读进度由你主动保存。

**首次使用时，请先在本机设置管理员名称和 4–32 位数字 PIN。** 如果从旧版升级且管理员还没有 PIN，也会进入设置页面。登录后可在设置中添加成人和儿童账户。每个用户都有独立的阅读进度和偏好。

## 核心功能

- 拖放或选择 EPUB 2/3，自动提取书名、作者和封面。未提供封面时，按书名和作者生成书封。
- 按书名或作者搜索整个书库，按阅读状态筛选和排序，每页显示 30 本书。
- 文字优先的逐章阅读器，提供目录及脚注、尾注弹窗。
- 手动保存进度、命名书签、编辑高亮与笔记，独立标记已读完。
- 中英文界面、明亮／深色／纸张主题、自定义 TTF/WOFF2 字体。保存前可预览主题、字体和字号。
- 删除书籍、书签、批注和字体前进行确认。
- Edge PWA 安装、版本化 REST/OpenAPI、远程 MCP 工具。
- 本地文件存储，提供 Linux amd64、arm64 Docker 镜像。

阅读需要网络连接；不复现原书 CSS、插图、公式或复杂排版。滚动、切章、离开阅读页均不自动保存进度。

## 快速开始

### Docker

```sh
docker run -d \
  --name fnine \
  -p 127.0.0.1:3000:3000 \
  -v fnine-data:/app/data \
  ghcr.io/deadpoetspoon/fnine:latest
```

打开 <http://127.0.0.1:3000>。此示例仅将主机端口绑定到回环地址。如需使用当前源码构建的镜像，先执行 `docker build -t fnine .`，再将上方镜像名替换为 `fnine`。

容器启动完成后，Docker 每 30 秒通过容器内的 `FNINE_PORT` 请求一次 `GET /health`。HTTP 服务正常响应时返回 `200 OK` 和纯文本 `ok`。此检查不访问书库或存储。运行 `docker inspect --format '{{.State.Health.Status}}' fnine` 查看健康状态。

### 源码运行

需要 Rust **1.96+**，edition 2024。

```sh
git clone https://github.com/DeadPoetSpoon/fnine.git
cd fnine
cargo run --locked --release
```

请在仓库根目录运行，以便提供 `static/` 资源。Node.js 仅用于开发工具和浏览器测试。

## 配置

| 变量 | 默认值 | 用途 |
| --- | --- | --- |
| `FNINE_HOST` | `127.0.0.1` | 绑定 IP；容器内部使用 `0.0.0.0` |
| `FNINE_PORT` | `3000` | HTTP 端口 |
| `FNINE_DATA_DIR` | `./data` | 持久化目录；Docker 中为 `/app/data` |

一个数据目录只允许一个进程使用。源码局域网访问需要显式修改绑定地址；Docker 还需要主动调整主机端口绑定。非 root 运行、资源限制和迁移细节见[参考文档](docs/reference.zh.md)。

## 忘记 PIN

普通用户请联系书架管理员。管理员可在「设置 → 用户管理 → 编辑」中填写「重置 PIN」并保存。

**忘记管理员 PIN 时**，请在服务器终端停止 FNine，使用与服务相同的系统用户和 `FNINE_DATA_DIR` 运行 `fnine reset-pin`。按提示输入两次新的 4–32 位数字 PIN，输入时屏幕不会显示数字。请勿把 PIN 写进命令行。

从源码运行时，在仓库根目录执行以下命令，成功后按原方式启动服务。

```sh
cargo run --locked --release -- reset-pin
```

使用上面的 Docker 部署方式时，确认原容器镜像已包含该命令。以下临时容器复用原镜像和数据卷。

```sh
docker stop fnine
docker run --rm -it --network none --volumes-from fnine $(docker inspect --format '{{.Image}}' fnine) fnine reset-pin
docker start fnine
```

命令只更新管理员的 PIN，保留书籍、账户、阅读记录和偏好。服务重启后，所有用户都需要重新登录。若提示数据目录已锁定，请先停止占用它的实例。

## Edge PWA 与 HTTPS

通过受信任的 HTTPS 地址在 Edge 中打开 FNine，点击可用时出现的“安装应用”（窄屏下位于设置页），或从 Edge 的“应用”菜单安装。安装后以独立窗口启动。localhost／回环 HTTP 可用于本机开发，普通局域网 HTTP 不具备完整 PWA 能力。

PWA 只缓存静态资源和离线提示页，不缓存书籍或接口数据、不排队保存请求，也不提供离线阅读。

已有正常运行的 Tailscale 证书和代理无需修改。新建 Tailscale Serve 配置时，在运行 FNine 的主机执行：

```sh
tailscale serve --bg http://127.0.0.1:3000
tailscale serve status
```

使用输出中的 HTTPS 地址访问。FNine 本身继续提供 HTTP；其他 HTTPS 代理应保留 `Host` 并设置 `X-Forwarded-Proto: https`。部署后通过 HTTPS 保存进度、创建／编辑／删除测试书签，刷新确认记录持久化。

## OpenAPI 与 MCP

| 入口 | 用途 |
| --- | --- |
| `/api/v1` | 查询书库及读写阅读记录的 JSON API |
| `/openapi.json` | 自动生成的 OpenAPI 规范 |
| `/docs/` | 随程序打包资源的 Swagger UI 交互文档 |
| `/mcp` | Streamable HTTP 远程 MCP，共 16 个工具 |

REST 请求需要有效的 `fnine_session` 会话。以下示例使用登录后保存的 Cookie 文件。

```sh
curl -b cookies.txt http://127.0.0.1:3000/api/v1/books
```

MCP 客户端需连接 `https://YOUR-HOST.ts.net/mcp` 并携带初始管理员（`owner`）的会话 Cookie。路径、参数、工具名称和调用示例见[API 与 MCP 参考](docs/reference.zh.md#版本化-rest-与-openapi)。

## 访问与备份

**请部署在可信网络或带认证的代理之后。** 儿童账户可免 PIN 登录。HTTPS 可保护传输中的数据，存储的 EPUB、记录和备份仍需单独保护。

备份时停止 FNine，复制**整个**数据目录，再启动。恢复时先停止服务，恢复完整副本并校正文件权限，然后只启动一个实例。不要在运行时手改 TOML，也不要将在线目录复制当作一致快照。

## 开发与验证

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
npm ci
npm run icons
npx playwright install chromium
npm run test:browser
```

浏览器回归使用临时书库。可用 `FNINE_BROWSER` 指定已安装的浏览器；缺少测试字体时设置 `FNINE_TEST_FONT`。Windows Edge 与本地 EPUB 验证见[验证说明](docs/reference.zh.md#验证)。

矢量路径源文件位于 `static/icons/`；`npm run icons` 通过 `@resvg/resvg-js` 确定性生成普通与 maskable PNG，不依赖本机字体。见[品牌规范](docs/brand.md)。

## 参与贡献

通过 [GitHub Issues](https://github.com/DeadPoetSpoon/fnine/issues)反馈问题或提出聚焦的建议，请附复现步骤、浏览器／服务版本及相关日志，移除私人书籍内容和凭据。代码变更请说明用户可见行为，并运行上方相应检查。

## 许可证

[MIT](LICENSE.txt)。
