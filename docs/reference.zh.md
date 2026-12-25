# FNine 参考文档

[首页](../README_zh.md) · [English](reference.en.md)

本文描述当前实现。私有内容加密仍属于[未来设计](identity.zh.md)。

## 网页书库

`GET /` 支持 `q`、`sort`、`status`、`page`、`lang` 和 `theme`。搜索会匹配书名或作者中包含的关键词，忽略英文大小写。状态栏的数字统计符合关键词的书。每页显示 30 本，页码从 1 开始，切换搜索、状态或排序后回到第一页。REST 和 MCP 列表仍为每页 10 条。

未搜索时，在“全部”和“在读”的第一页可继续阅读最近手动保存且尚未读完的书。百分比表示章内位置。书封和书名进入详情页。“更多”菜单提供下载和删除操作。阅读器的“更多”菜单可跳转回保存位置、全屏或进入设置。

## 阅读与存储边界

0.8.0 保留已有阅读位置，移除自动保存和最远进度跳转；旧版推断的“已读完”需重新手动确认。书签和标注操作不会覆盖阅读进度。书签、标注每页各 10 条，分别翻页。无标题首章有可阅读文字时显示为“封面”，无可阅读文字时跳过，原始章节索引不变。笔记 Markdown 导出已移除。

这是**文字优先**的阅读器：保留段落、实体、Unicode、目录标题及注释正文；不复现原书 CSS、插图、公式或复杂注释排版。失效注释会明确提示不可用，不会联网读取注释或直接渲染上传的 HTML。

每个数据目录仅允许**一个进程**使用。请求协调 TOML 修改与缓存访问，使用独立临时文件、同步和原子替换保存。导入/删除日志会在启动时恢复，但这不等同于分布式数据库或跨文件事务快照。

Unix 平台在替换文件后还会同步父目录；Windows 保留文件同步和原子替换，跳过这项 Unix 目录操作，避免保存时返回“拒绝访问”和 HTTP 500。

旧书首次阅读时升级文本坐标；原始元数据、进度和笔记备份到 `data/backups/`。仅重新定位唯一匹配的标注，模糊记录保留并提示复核。无法安全映射的进度从该章开头恢复。旧字体文件迁移到使用生成 ID 的字体清单。

限制：EPUB 请求 50 MiB、字体文件 10 MiB（另有受限表单开销）、JSON/表单 256 KiB、单条选文/笔记 16 KiB、解压后单资源 16 MiB、合计 256 MiB、最多 10,000 个归档项。章节缓存 64 MiB、目录缓存 4 MiB，解析最多两个阻塞任务。单条注释正文最多 64 KiB，每章合计最多 4 MiB。

## 私有部署与备份

请先在本机完成管理员 PIN 设置。请保留回环地址发布，或使用可信私网/带认证的反向代理。源码局域网访问需要显式设置 `FNINE_HOST=0.0.0.0`；Docker 需要有意调整主机端口绑定。

容器**默认以 root 运行**，兼容已有数据挂载；升级无需将所有权改为 UID `10001`。如需选择非 root 模式，在 `docker run` 的镜像名称之前添加 `--user fnine:fnine`。该账户的 UID/GID 为 `10001`；切换前请停止 FNine，并确保整个挂载数据目录允许该用户写入。非 root 模式可降低容器进程权限，但不是默认模式。

浏览器修改请求的 Origin 必须匹配主机和协议；跨站 Fetch Metadata 请求被拒绝。无 Origin 的命令行客户端仍可使用。可信 HTTPS 代理应保留 Host，并设置 `X-Forwarded-Proto: https`。这些检查不能代替认证。

备份步骤：停止服务，复制**整个**数据目录（EPUB、字体、TOML、日志及升级备份），再启动。恢复步骤：停止服务，恢复完整副本，校正权限，仅启动一个实例。不要在运行中手改 TOML，也不要把在线复制当作一致快照。数据目录必须是可信本地存储，不得允许不可信用户写入。

## 验证

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
npm ci
npm run icons
npx playwright install chromium
npm run test:browser
```

浏览器测试优先使用已安装的 `/usr/bin/chromium`，可通过 `FNINE_BROWSER` 指定其他路径。字体加载测试使用系统中的 DejaVu、Liberation 或 iA Writer TTF；也可通过 `FNINE_TEST_FONT` 指定有效 TTF 路径。Node/Playwright 仅用于开发测试，不是服务运行依赖。EPUB 2/3 合成样例覆盖数字双向链接、CSS 上标、局部重复的圆圈数字，以及通过列表显式编号纠正印错的注释标记。无法可靠匹配或缺失的正文会显示不可用，不会猜测内容。

可对含注释的本地 EPUB 执行只读检查，并在隔离的 Chromium 测试书库中验证弹窗：

```bash
FNINE_TEST_BOOKS=data/books cargo test --locked --offline local_epub_endnote_regression -- --ignored --nocapture
FNINE_TEST_BOOKS=data/books npm run test:browser
```

检查会遍历每本书的全部 spine 章节，验证引用均有正文且章节文本与坐标不变；目录中的每本 EPUB 都应含有至少一条可识别注释。浏览器测试会打开每本书中的一个真实注释弹窗，不改动原始文件或书库记录。

## 版本化 REST 与 OpenAPI

新增 JSON 接口位于 `/api/v1`，机器可读规范为 `/openapi.json`，交互文档为 `/docs/`。Swagger UI 资源随程序打包，不依赖外网 CDN。原有网页和下表中的旧接口保持兼容。

| 方法 | `/api/v1` 下的路径 | 功能 |
| --- | --- | --- |
| GET | `/books` | 书库列表，支持 `page`、`sort`、`status` |
| GET | `/recent` | 最近阅读，没有进度时返回最近上传 |
| GET | `/books/{id}` | 书籍元数据及相对封面/阅读链接 |
| GET | `/books/{id}/toc` | 目录，可用 `lang=zh` 或 `en` |
| GET | `/books/{id}/chapters/{chapter}` | 规范化纯文本及 EPUB 注释，可用 `lang` |
| GET / PUT | `/books/{id}/progress` | 读取/保存进度，没有保存记录时 GET 返回 `null` |
| PATCH | `/books/{id}/status` | 设置已读完状态，不修改阅读位置 |
| GET / POST | `/books/{id}/bookmarks` | 分页查询/创建书签 |
| PATCH / DELETE | `/books/{id}/bookmarks/{bid}` | 重命名/删除书签 |
| GET / POST | `/books/{id}/annotations` | 分页查询/创建批注，可用 `chapter` 筛选 |
| PATCH / DELETE | `/books/{id}/annotations/{aid}` | 编辑/删除批注 |

列表每页 10 条，返回 `{items, page, page_size, total, pages}`；页码从 1 开始，超出末页回退到最后一页。书库排序 `sort` 支持 `uploaded`（默认）、`last_read`、`title`、`author`；`status` 支持 `all`（默认）、`unread`、`reading`、`finished`。接口语言默认 `zh`，不依赖网页设置。章节使用目录返回的原始、从 0 开始的 EPUB spine 索引；位置使用规范化正文中的 UTF-16 偏移比例（0–1），不是字节偏移。章节注释独立返回，不计入正文位置。

登录后，请将含有效 `fnine_session` 的 Cookie 文件保存在仅当前用户可读的位置。以下示例使用 `cookies.txt`。会话失效时 API 返回 401。

```sh
curl -b cookies.txt https://YOUR-HOST.ts.net/api/v1/books
curl -b cookies.txt -X PUT https://YOUR-HOST.ts.net/api/v1/books/BOOK-ID/progress \
  -H 'Content-Type: application/json' -d '{"chapter":0,"position":0.5}'
curl -b cookies.txt -X PATCH https://YOUR-HOST.ts.net/api/v1/books/BOOK-ID/status \
  -H 'Content-Type: application/json' -d '{"finished":true}'
```

创建成功返回 201，删除成功返回无正文的 204；错误统一返回 `{"error":"..."}`。参数错误为 400，无效 JSON/字段为 400/422，不支持的媒体类型为 415，跨域写入为 403，不存在的对象为 404，不支持的方法为 405，超出请求限制（256 KiB）为 413，内部错误为 500。接口不开放上传或删除书籍、字体和全局设置管理；删除书签/批注直接执行，确认交互由调用方负责。

### MCP

MCP 地址为 `https://YOUR-HOST.ts.net/mcp`，传输方式选择 **Streamable HTTP**。在客户端添加远程 MCP 服务时填写该地址，并携带初始管理员（`owner`）的 `fnine_session` Cookie。客户端需要能够访问对应的 Tailscale 主机。此版本不提供 stdio、Prompts 或 Resources。

提供 16 个工具：`list_books`、`get_book`、`get_recent`、`get_toc`、`get_chapter`、`get_progress`、`save_progress`、`set_status`、`list_bookmarks`、`create_bookmark`、`rename_bookmark`、`delete_bookmark`、`list_annotations`、`create_annotation`、`edit_annotation`、`delete_annotation`。工具通过协议发现参数 Schema；能力与版本化 REST 相同。

调用示例：`get_chapter` 参数为 `{"book_id":"BOOK-ID","chapter":0,"lang":"zh"}`；`save_progress` 为 `{"book_id":"BOOK-ID","input":{"chapter":0,"position":0.5}}`；创建书签为 `{"book_id":"BOOK-ID","input":{"chapter":0,"position":0.5,"name":"我的书签"}}`。书签/批注工具使用 `bookmark_id` / `annotation_id` 指定对象；列表分页与语言参数位于顶层，写入内容放在 `input` 中。

读取工具带只读标记，删除工具带破坏性操作标记并提示客户端先向用户确认。业务失败通过 MCP 工具错误结果返回。工具和网页共享校验、持久化、迁移与缓存逻辑；MCP 只在单次业务操作期间获取数据锁，握手、工具发现和持续连接不占用锁。

网页、REST 和 MCP 均使用登录会话。浏览器写入必须同源。没有 `Origin` 的程序客户端也需要携带有效会话。

### 现有接口

| 方法   | 路径                                  | 说明                 |
| ------ | ------------------------------------- | -------------------- |
| `GET`  | `/`                                   | 书库首页             |
| `GET`  | `/upload`                             | 上传表单             |
| `POST` | `/upload`                             | 上传 EPUB 文件        |
| `GET`  | `/book/{id}`                          | 书籍详情页           |
| `GET`  | `/book/{id}/download`                 | 下载原始 EPUB 文件    |
| `POST` | `/book/{id}/delete`                   | 删除书籍             |
| `GET`  | `/book/{id}/read`                     | 跳转到上次阅读章节    |
| `GET`  | `/book/{id}/read/{chapter}`           | 阅读指定章节         |
| `GET`  | `/covers/{id}`                        | 提供封面图片         |
| `GET`  | `/settings`                           | 设置页面             |
| `POST` | `/settings`                           | 保存设置             |
| `POST` | `/settings/fonts`                     | 上传字体文件         |
| `POST` | `/settings/fonts/delete`              | 删除字体文件         |
| `POST` | `/api/progress`                       | 手动保存阅读进度     |
| `POST` | `/api/book/{id}/status`               | 设置手动读完状态     |
| `GET`  | `/api/book/{id}/bookmarks?page=1`      | 书签列表，每页 10 条 |
| `POST` | `/api/book/{id}/bookmarks`             | 添加书签             |
| `PATCH` | `/api/book/{id}/bookmarks/{bid}`      | 重命名书签           |
| `DELETE` | `/api/book/{id}/bookmarks/{bid}`     | 删除书签             |
| `GET`  | `/api/recent`                          | 最近阅读的书籍 (JSON) |
| `GET`  | `/api/book/{id}/annotations`          | 列出标注，可用 `chapter` 筛选 |
| `POST` | `/api/book/{id}/annotations`          | 创建标注             |
| `POST` | `/api/book/{id}/annotations/{aid}`    | 删除标注             |
| `PATCH` | `/api/book/{id}/annotations/{aid}`   | 编辑笔记和颜色        |

`POST /api/progress` 接收 `{ "book_id": "UUID", "chapter": 0, "position": 0.5 }`；章节使用 EPUB 原始、从 0 开始的 spine 索引，位置为 UTF-16 文字偏移的归一化比例。`POST /api/book/{id}/status` 接收 `{ "finished": true }` 或 `false`，不修改阅读位置。

添加书签接收 `{ "chapter": 0, "position": 0.5, "name": "可选名称" }`，重命名接收 `{ "name": "新名称" }`。空名称默认使用本地化章节名称和章内百分比，名称最多 200 字符。查询返回 `{ "items": [], "page": 1, "page_size": 10, "total": 0, "pages": 1 }`。详情页使用 `annotation_page` 和 `bookmark_page` 独立分页；页码从 1 开始，超出末页时回退到最后有效页。

## Windows Edge

Windows Edge 回归可执行：

```powershell
$env:FNINE_BROWSER = 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'
npm run test:browser
```

浏览器回归使用临时书库，覆盖四类删除的确认/取消、中英文提示、PWA Manifest/图标/安装事件、静态缓存、离线提示与本地交互文档。原生 Edge 安装窗口和实际 Tailscale 地址按上述步骤验收。
