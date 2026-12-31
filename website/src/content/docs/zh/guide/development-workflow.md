---
title: 日常开发
description: 保存时会发生什么，怎样试其他设备，出了问题怎么查。
---

每天用到的就是两个命令：

- **`lingxia dev`** 启动应用，并让它跟上你的文件。
- **`lxdev`** 查看运行中的应用：日志、页面、测试。

## 保存的时候

在一个终端里开着 `lingxia dev`，在编辑器里写代码。

| 你改了 | 会发生什么 |
|---|---|
| 页面的样子（`index.tsx`、`components/`） | 页面原地更新，输入的文字和数据都在 |
| `theme.json` | 颜色马上变 |
| Logic、`lxapp.json` | lxapp 重新启动 |
| `lingxia.yaml`、Rust | 重新运行 `lingxia dev` |

保存了有错的代码，上一个正常的页面会继续运行，错误和所在的文件、行号会显示出来。`lingxia check` 不用启动应用就能列出全部错误。

## 试试其他设备

Runner 可以扮演手机、折叠屏、平板和桌面窗口。在标题栏上可以换设备、旋转或折叠，也可以切换浅色和深色。语言和字号在终端里改：

```bash
lxdev simulate --help
```

要用真机，接上手机：

```bash
lingxia dev -p android     # 或 ios、harmony
```

在宿主项目里，它会构建并安装你的应用。在 lxapp 项目里，它使用开发应用，[装一次](../getting-started/#放到手机上)就行。用数据线会自动连上；用 Wi-Fi 时，第一次要在应用里点 `PAIR` 并输入配对码。

:::tip
布局和逻辑用 Runner 看就好。相机、键盘、通知和速度，要在真机上确认。
:::

## 出了问题

先看日志。Logic、View 和原生的消息都在一起：

```bash
lxdev logs -f              # 持续显示
lxdev logs --level error   # 只看错误
```

再看页面和 Logic 手里有什么：

```bash
lxdev page snapshot        # 用文字列出页面上的一切
lxdev network status       # 最近的请求，以及由谁应答
lxdev app eval --help      # 在 Logic 里运行一行代码
```

`lxdev page` 还能点击、输入和截图，适合重复同样的十个步骤。更好的办法是把它们写成[测试](../testing/)。

## 没有服务器也能做

在 `mocks/` 里写好应答，由它们代替网络。想看空列表、慢响应或出错的样子，这是最简单的办法。

```bash
lingxia dev --mock all     # 所有请求都由 mock 应答
lxdev mock none            # 换回真实服务器，不用重启
```

## 同时用两台设备

每个平台有自己的会话，手机和 Runner 可以同时运行。`lxdev status` 列出它们，用 `--session` 选一个：

```bash
lxdev --session ios logs -f
```

## 还有几点

- `lingxia dev --background` 不占用终端，`lingxia dev stop` 结束会话。
- 记不清命令时，运行 `lxdev --help`，或在任何命令后面加 `--help`。
