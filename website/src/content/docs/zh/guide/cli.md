---
title: 两个命令
description: lingxia 和 lxdev 各做什么，以及每天会用到的几个命令。
---

LingXia 会安装两个命令。**`lingxia`** 管你的项目，**`lxdev`** 和运行中的应用打交道。

## 每天都用

| 要做的事 | 运行 |
|---|---|
| 启动应用 | `lingxia dev` |
| 找出错误 | `lingxia check` |
| 看日志 | `lxdev logs -f` |
| 跑测试 | `lxdev test` |

## 偶尔会用

| 要做的事 | 运行 |
|---|---|
| 创建项目 | `lingxia new` |
| 看看电脑上缺什么 | `lingxia doctor` |
| 做安装包 | `lingxia package -p ios` |
| 发布更新 | `lingxia publish` |
| 把项目升到新版本 | `lingxia upgrade` |
| 把构建好的应用装到手机上 | `lingxia device install` |

`lingxia new` 不加 `-y` 时会逐项问你，想知道有哪些选择，这样最方便。

## 查资料

不用离开终端：

```bash
lingxia api lx.nav.go             # 一个调用、一个类型，或几个英文词
lingxia ui search "date picker"   # 按样子找组件
lingxia ui info DateInput         # 怎么引入，有哪些属性
```

## 查看运行中的应用

| 命令 | 查看或改变 |
|---|---|
| `lxdev status` | 哪些应用在运行 |
| `lxdev page` | 页面：上面有什么，点击、输入、截图 |
| `lxdev app` | 跳转、重启、Logic |
| `lxdev network`、`lxdev mock` | 请求，以及由谁应答 |
| `lxdev simulate` | 设备、语言、深色模式、字号 |
| `lxdev sensors` | 倾斜、转动和摇晃手机 |
| `lxdev host` | 窗口、轻提示和对话框 |
| `lxdev browser` | 应用内浏览器 |
| `lxdev desktop` | 应用之外的整台电脑 |

## 全部选项

在任何命令后面加 `--help`，就能看到它的全部选项，内容和你安装的版本一致：

```bash
lingxia dev --help
lxdev page screenshot --help
```
