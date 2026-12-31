---
title: 搭建宿主
description: 给 lxapp 套上原生应用，决定它能用什么，安排窗口，加入原生代码。
---

宿主就是用户安装的那个原生应用。Xcode、Gradle 等工程都由 LingXia 生成，你只需要管一个文件：`lingxia.yaml`。

## 创建

```bash
lingxia new my-app -t native-app -p ios,macos --package-id com.example.myapp -y
cd my-app
lingxia dev -p macos
```

`-p` 后面可以写 `android`、`ios`、`macos`、`harmony`、`windows` 中的任意几个，或者直接写 `-p all`。`lingxia doctor -p ios` 会告诉你电脑上还缺什么。

```text
my-app/
├── lingxia.yaml    名称、标识、能力、窗口
├── lxapp/          你的 lxapp，和之前的项目一样
├── native/         宿主的 Rust 代码，你自己的也写在这里
└── ios/ macos/     每个平台一个目录
```

已经有 lxapp 了？复制到 `lxapp/` 里，并确认它的 `appId` 和 `lingxia.yaml` 里写的一致。

## 声明要用的能力

有些功能要先打开，构建时才会带上：

```yaml
capabilities:
  notifications: true   # 本地通知和推送
  webview: true         # 在页面里嵌入网页
  browser: true         # 应用内浏览器，需要 webview
  terminal: true        # 终端，限 macOS 和 Windows
  autostart: true       # “登录时打开”的设置
```

相机、麦克风和定位不在这里：第一次使用时，系统会询问用户。编辑器会为 `lingxia.yaml` 补全并标出拼写错误，构建时也会拒绝不认识的字段。

## 安排窗口

在手机上，lxapp 占满整个屏幕。桌面上地方更大，可以在旁边放一个助手，或在下方放一个终端。在 `surfaces:` 里写明哪些内容要一起显示，LingXia 会给它们找到位置。这里提到的每个 lxapp，也要写进 [`resources.bundles`](../what-you-build/#一个能打开其他应用的应用)。

```yaml
surfaces:
  - lxapp: my-home
    role: main          # 主要内容
    launch: true

  - lxapp: assistant
    role: aside         # 有地方时放在旁边
    edge: end
    size: { width: 320 }

  - native: terminal
    role: aside
    edge: bottom
    platforms: [macos, windows]
```

| 屏幕 | 用户看到的 |
|---|---|
| 宽窗口 | 完整的侧边栏，侧面板在主要内容旁边 |
| 中等窗口 | 侧边栏缩成图标，保留一个侧面板 |
| 窄窗口 | 侧面板盖在主要内容上打开 |
| 平板、展开的折叠屏 | 标签在浮动栏里或屏幕边上，侧面板占一半 |
| 手机 | 主要内容占满屏幕，标签在底部，侧面板盖在上面打开 |

还有第三种 `float`，是从菜单栏或托盘打开的小窗口。

## 加入原生代码

`lx` 里没有你要的功能时，用 Rust 写在 `native/` 里：

```rust
#[derive(serde::Deserialize)]
struct ExportInput {
    title: String,
}

#[lingxia::native("notes.export")]
async fn export(
    app: std::sync::Arc<lingxia::LxApp>,
    input: ExportInput,
) -> lingxia::Result<String> {
    let path = lingxia::app::state_file_for(&app, &format!("{}.md", input.title))?;
    // … 写入文件 …
    Ok(path.to_string_lossy().into_owned())
}
```

构建时会生成带类型的客户端，Logic 像调用普通函数一样使用：

```ts
import { native } from '@lingxia/native';

const path = await native.notes.export({ title: 'Packing list' });
```

由 Logic 来调用，再把页面需要的内容放进 `data`。几个宿主要共用同一段代码时，把它放进单独的 crate（Rust 包），让每个宿主依赖它。

## 特殊的宿主

- **以终端或浏览器为主界面**，限 macOS 和 Windows：`lingxia new my-terminal -t native-app --main terminal -y`。
- **不用 JavaScript Logic**，逻辑全部用 Rust 写：加上 `--no-app-service`。
- **浏览器自己的页面**（起始页、历史、下载）：浏览器由 LingXia 提供，这些页面由你做成一个 lxapp，写在 `browser.webui` 里。

## 还有几点

- 要改就改 `lingxia.yaml`，不要改由它生成的 `app.json` 和 `ui.json`。
- 保存 lxapp 的文件，运行中的应用会随之更新。改了 `lingxia.yaml` 或 Rust，要重新运行 `lingxia dev`。
- 开发之外，只能访问 `https` 和 `wss` 地址。

## 接下来

[发布](../ship/)：把项目变成别人能安装的东西。
