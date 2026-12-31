---
title: Control app
description: 哪个 lxapp 能改变整个产品，其他 lxapp 又怎样被限制在自己的范围内。
---

一个宿主可以运行很多 lxapp，有些是你写的，有些可能来自合作方。如果谁都能退出应用、修改主题，你就管不住自己的产品了。

所以 LingXia 只把这个权力交给其中一个：**Control app**（主控应用）。它通常就是你的首页。

## 指定它

`lingxia new` 已经设置好了。在 `lingxia.yaml` 里是这样：

```yaml
app:
  controlAppId: my-home
```

同一个标识也写在这个 lxapp 的 `lxapp.json` 和 `resources.bundles` 里。

## 它能做什么

`lx.control` 下的一切都作用于整个产品：

| 要做的事 | 用 |
|---|---|
| 修改语言、外观或主题 | `lx.control.preferences` |
| 退出、切到前台、截图 | `lx.control.exit()`、`activate()`、`screenshot()` |
| 显示角标或托盘图标 | `lx.control.badge`、`lx.control.tray` |
| 把几个 lxapp 并排打开 | `lx.control.workspace` |
| 设置桌面侧边栏 | `lx.control.sidebarActions` |
| 更新应用、清理缓存、登录时打开 | `lx.control.update`、`cache`、`autostart` |

```ts
if (lx.app.info.role === 'control') {
  await lx.control.preferences.appearance.set('dark');
}
```

其他 lxapp 照样能读取语言和外观、打开自己的页面、使用设备能力，只是不能替整个产品做决定。

## 调用被拒绝时

其他 lxapp 调用 `lx.control` 会得到 `E_PERMISSION_DENIED`：

```text
lx.control.exit is only available in the Control app
```

这不是故障，重试也没有用。先检查 `lx.app.info.role`，不能用的按钮就不要显示。

## 还有几点

- **身份取决于 lxapp 是怎样打开的，不取决于标识。** 你自己的首页如果像普通 lxapp 那样再打开一次，那一个就是*访客*（guest），没有这些权力。
- **设置页可以有其中一部分权力。** 随宿主自带的设置 lxapp，比如终端设置，属于 *control surface*（控制界面）：能修改偏好，但不能退出应用。
- **桌面宿主可以没有 Control app**，比如以终端为主界面的应用。
- **默认情况下，每个 lxapp 都能访问任何公网服务器。** 引入别人的 lxapp 之前，先在 `resources.bundles` 里它那一项下列出允许访问的服务器，或在宿主代码里决定。自动化和保存到系统下载文件夹则相反：宿主代码授权之前，任何 lxapp 都用不了。
