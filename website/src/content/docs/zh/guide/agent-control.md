---
title: 让 AI 助手使用你的应用
description: 给你发布的应用配一个命令行，由用户决定要不要对自己的助手开放。
---

越来越多的人会让 AI 助手替自己做事。你的桌面应用（macOS 和 Windows）也可以开放给助手用：助手通过应用自己的命令行来操作，前提是用户同意。

这里说的是你**发布出去**的应用。开发时，同样的事由 `lxdev` 来做。

## 1. 决定助手能控制什么

```yaml
# lingxia.yaml
capabilities:
  appUse: true        # 这个应用自己的窗口
  browserUse: true    # 它的应用内浏览器
  computerUse: true   # 整台电脑
```

够用就好，选范围最小的。没有列出来的，助手一概碰不到。`computerUse` 包含 `appUse`；`browserUse` 需要先有 `browser` 能力。

## 2. 给用户一个开关

声明了能力，默认仍是关闭的。只有用户开启之后，应用才会接受连接，所以你需要做一个设置项。在宿主的 Rust 代码里用两个调用接上它：

- `HostAddon::local_control_at_launch` 返回你保存的选择。不写的话，就是不开放。
- `local_control::set_enabled` 让改动立刻生效。

只有登录这台电脑的用户本人能用，而且只在应用运行时有效。助手没有办法给自己授权。

## 3. 助手调用你的应用

应用程序本身就是命令行：

```bash
MyApp --cli --help
```

你可以在 `HostAddon::install_product_cli` 里加入适合自己产品的命令，比如 `MyApp --cli export-report`。对助手来说，调用一个命令比在界面上点二十下省事得多。

## 用户看到什么

助手工作时，应用会显示一个提示，上面有**停止**按钮。它由 LingXia 绘制，助手不得隐藏。如果想留下记录，`local_control::subscribe` 会告诉你助手何时开始、做了什么、何时结束。

在 macOS 上，`computerUse` 还需要系统的“辅助功能”和“录屏”权限，只有用户本人能给。

## 还有几点

- 用你自己的 skill 或帮助页告诉助手有哪些命令，LingXia 不会替你的产品写。
- LingXia 自带的命令中，会造成破坏的那些，不加 `--allow-destructive` 就不执行。你自己的命令也应该这样。
