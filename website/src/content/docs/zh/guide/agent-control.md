---
title: Agent 控制
description: 让本地命令行或 agent 驱动你交付的产品，开关始终握在用户手里。
sidebar:
  order: 12
---

`lxdev` 驱动的是**开发**会话。已交付的产品可以提供自己的本地接口，让命令行或 agent 在 macOS 和 Windows 上驱动已安装的应用。产品决定开放哪些能力，用户决定是否打开这个接口。

## 声明能力

```yaml
capabilities:
  appUse: true       # 本产品自己的窗口
  computerUse: true  # 整台机器
  browserUse: true   # 本产品的应用内浏览器（需要 `browser`）
```

- `appUse`——对本产品窗口的截图、窗口列表、鼠标和键盘；可执行文件本身成为它的命令行。
- `computerUse`——任意窗口、合成输入、无障碍树。它包含 `appUse`。
- `browserUse`——只限本产品的应用内浏览器。外部浏览器是普通的系统窗口，需要 `computerUse`。

这些由运行中的产品强制执行。被拒绝的命名空间就是最终结果。

## 开关在用户手里

声明只是让产品具备这项能力；在用户打开之前，接口保持关闭。它只对启动应用的那个用户开放，只在应用运行时响应，也只暴露声明过的能力。LingXia 不提供任何可由 agent 调用的授权方式——这个决定以及对应的设置界面都归产品所有。

在 `HostAddon::start_services` 中（放在 `#[cfg(feature = "control")]` 下），用产品保存的偏好调用 `lingxia_control_runtime::local_control::install(enabled)`。`local_control::set_enabled` 立即生效，`local_control::is_enabled` 返回当前状态。

`local_control::subscribe` 以 `ControlEvent` 报告每个 agent 会话：开始、每个请求一条活动记录（读取、修改或未分类），以及结束（空闲 20 秒、`stop_current_session()`，或访问被关闭）。agent 控制期间，外壳会显示自己的指示器和“停止”按钮；agent 绝不能隐藏或关闭它。

## 产品就是它自己的命令

agent 工具以 `<可执行文件> --cli …` 的方式调用产品；没有框架提供的启动器。产品自己负责它的 agent skill，以及 skill 如何找到可执行文件——例如，正式版构建可以把 `current_exe()` 的路径写到产品自有的定位文件中，开发版构建不去覆盖它。

在 `HostAddon::install_product_cli` 中用 `cli.command(name, about, handler)` 添加产品命令；它在解析参数之前、在界面、服务和数据库启动之前执行。对应的应用内请求命名空间在 `install_host_apis` 中注册。两者都只在宿主 crate 的 `control` feature 下存在，声明了上述任一能力时构建会自动开启它；放到 `start_services` 里注册就太晚了。

## 驱动已交付的产品

agent 使用产品命令行时的规则：

- 阅读 `<产品> --help` 和各子命令的 `--help`；优先使用 `--json`。
- 退出码：2 用法错误，3 未找到，4 有歧义，5 超时，6 权限不足或被拒绝，7 不支持，8 不可用，9 句柄过期，10 目标已解析但执行失败。
- 在 macOS 上，`computerUse` 需要“辅助功能”和“屏幕录制”权限，授予对象是产品本身。做整机操作前先运行 `<产品> computer permissions --json`；缺少权限时询问用户，不要反复重试。
- 只有在用户明确要求破坏性操作时才传 `--allow-destructive`。
