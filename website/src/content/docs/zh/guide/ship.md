---
title: 发布
description: 把项目做成安装包和商店包，签名，并推送更新。
---

这一页带你把写好的项目变成别人能安装的应用，并说明之后怎样更新。

## 做出能安装的文件

```bash
lingxia package -p macos
```

它会做一次正式构建，成品放在 `dist/macos/`。

| 平台 | 得到 |
|---|---|
| Android | APK；加 `--dist play` 得到 Google Play 用的 AAB |
| iOS | IPA |
| macOS | 已签名、已公证的应用（先配置好凭据） |
| Windows | 安装程序（NSIS）或 MSIX，`--format nsis,msix` 两种都做 |
| HarmonyOS | 上架 AppGallery 用的包 |

iOS 和 macOS 应用要在 Mac 上构建，Windows 应用要在 Windows 上构建。

## 签名

每个系统都要知道应用是谁做的。开发时的签名只能用来测试，正式发布需要：

| 平台 | 要准备的 |
|---|---|
| Android | 一个密钥库，用 `keytool` 生成一次，应用存在多久就用多久 |
| iOS | Apple 开发者账号 |
| macOS | Developer ID 证书，以及公证用的 App Store Connect 密钥 |
| Windows | 代码签名证书，自行分发时需要；上架 Microsoft Store 时由商店签名 |
| HarmonyOS | AppGallery Connect 的 Connect API 客户端。用 `lingxia account login harmony` 登录后，证书和配置文件由命令行工具生成 |

`lingxia account login apple` 会把 Apple 凭据存在你的电脑上，不进项目。Android 的密钥库路径和密码写在 `android/keystore.properties` 里，git 会忽略它。

:::caution
请备份 Android 密钥库。丢了它，就无法更新用户已经安装的应用。
:::

## 开发版与正式版

`--env` 决定用哪套服务器和哪个应用标识，`--release` 决定怎样编译。

```bash
lingxia build --env dev               # 自己用
lingxia build --env prod --release    # 和用户拿到的一样
```

开发版有自己的应用标识，所以两个版本能装在同一部手机上。`lingxia package` 默认使用 `prod`。

## 推送更新

首次安装之后，有两种方式更新：

- **通过应用商店**，和其他应用一样。`lingxia store --help` 列出了能在终端里提交的内容。
- **通过你自己的更新服务器**：适用于单个 lxapp，也适用于你自行分发的 Android、macOS 和 Windows 宿主，用 `lingxia publish`。LingXia 不提供现成的服务器，协议目前也还没有文档，所以还没有服务器的话，先走应用商店。

从服务器下发的更新要签名。你[生成一对密钥](https://github.com/LingXia-Dev/LingXia/blob/main/docs/skill/cli/distribution.md#update-signing-keys)，私钥自己保管好，公钥写进 `lingxia.yaml` 的 `update.trustedPublicKeys`。之后宿主只安装由你的密钥签过名的内容。lxapp 的更新在下次启动时生效。

## 发布之前

1. 在真实手机上跑一遍测试：先运行 `lingxia dev -p ios`（或 `android`），再在另一个终端运行 `lxdev test`。
2. 每个页面都看一遍深色模式、大字号，以及你支持的每种语言。
3. 把打包好的文件装到一台干净的设备上，打开看看。
