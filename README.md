# WinC

<img src="assets/winc-icon.png" width="128" alt="WinC 图标">

WinC 是一款为 Windows 设计的轻量级压缩与解压工具。

创建这个项目的原因很简单：Windows 自带的压缩功能支持格式有限，而部分第三方压缩软件又可能包含广告、推广弹窗或不必要的附加功能。因此，我希望开发一个简单、快速、干净的 Windows 解压缩软件——只专注于压缩文件处理，不包含广告，也不进行捆绑安装。

当前版本既可以解压常见压缩格式，也可以通过右键菜单快速创建 `7z` 或 `zip` 压缩包。

## 项目特点

- 使用 Rust 编写，启动快、资源占用低
- 原生 Windows 界面，无需额外运行时
- 安装包内置 7-Zip 压缩与解压引擎
- 支持 Windows 资源管理器文件和文件夹右键菜单
- 支持创建 `7z` 和 `zip` 压缩包
- 支持解压密码和创建加密压缩包
- 显示任务进度、完成百分比和预计剩余时间
- 支持取消正在进行的压缩或解压任务
- 不包含广告、推广弹窗和捆绑软件
- 支持高 DPI 显示

## 支持格式

WinC 通过内置的 7-Zip 引擎处理压缩文件，目前可解压包括但不限于以下格式：

`7z`、`zip`、`rar`、`tar`、`gz`、`bz2`、`xz`、`iso`、`cab`、`arj`、`z`

同时支持 RAR5、部分多卷压缩包以及加密压缩文件。具体格式能力取决于内置 7-Zip 引擎。

创建压缩包时支持：

- `7z`：压缩率较高，密码加密时同时隐藏文件名
- `zip`：兼容性较好，密码加密使用 AES-256
- 快速、标准和最高三级压缩

## 安装

下载并双击：

```text
WinC-Setup.exe
```

安装过程不需要管理员权限。程序默认安装到：

```text
%LOCALAPPDATA%\WinC
```

安装程序会自动：

- 安装 WinC 主程序
- 安装 `7z.exe` 和 `7z.dll`
- 注册 Windows 资源管理器右键菜单
- 在 Windows“应用和功能”中注册卸载入口

## 使用方法

在压缩文件上单击鼠标右键，然后选择：

- `WinC：解压到此处`
- `WinC：解压到文件夹`

如果压缩文件需要密码，WinC 会弹出密码输入窗口。密码仅用于当前解压任务，不会保存到本地。

在任意文件或文件夹上单击鼠标右键，然后选择：

- `WinC：添加到压缩包…`

随后可以选择 `7Z` 或 `ZIP` 格式、压缩级别和可选密码。压缩包会创建在原文件或文件夹旁边；如果目标名称已经存在，WinC 会自动在文件名后添加序号，避免覆盖已有压缩包。

Windows 11 可能会把传统右键菜单放在“显示更多选项”中。如果第一层菜单没有出现 WinC，请选择“显示更多选项”。

## 任务界面

压缩或解压过程中会显示：

- 当前任务状态
- 完成百分比
- 预计剩余时间
- 当前文件名
- 取消任务按钮

任务完成后，WinC 会显示输出位置。

## 从源码构建

构建环境：

- Windows x64
- Rust stable
- PowerShell

生成主程序：

```powershell
cargo build --release --bin winc
```

生成单文件安装程序：

```powershell
powershell -ExecutionPolicy Bypass -File .\build-installer.ps1
```

构建完成后，安装程序位于项目根目录：

```text
WinC-Setup.exe
```

运行测试：

```powershell
cargo test
```

## 项目结构

```text
winc/
├─ assets/                 图标等资源
├─ src/main.rs             WinC 主程序
├─ src/bin/winc-setup.rs   单文件安装程序
├─ vendor/                 内置 7-Zip 引擎
├─ build.rs                Windows 图标和清单资源
├─ app.manifest            Windows 高 DPI 与控件配置
└─ build-installer.ps1     安装包构建脚本
```

## 当前限制

- 当前安装包内置的是 Windows x64 版本的 7-Zip 引擎
- Windows 11 的新版右键菜单可能需要进入“显示更多选项”
- 解压到已有目录时，同名文件可能被覆盖
- 当前创建压缩包支持 `7z` 和 `zip`，尚未提供分卷压缩

## 后续计划

- 增加分卷大小设置
- 增加压缩包内容预览
- 优化 Windows 11 右键菜单集成
- 增加覆盖策略和文件冲突提示
- 支持更多 Windows 架构

## 安全与隐私

- 密码只在内存中短暂使用
- 不上传压缩文件或解压内容
- 不收集用户数据
- 不包含广告和推广模块
- 调用 7-Zip 时不经过命令行 Shell

## 第三方组件

WinC 安装包包含 7-Zip 26.02 x64 的 `7z.exe` 和 `7z.dll`。

7-Zip 的大部分代码使用 GNU LGPL，部分代码使用 BSD 3-clause 许可证。相关源代码和完整许可说明请参阅：

- [7-Zip 官方网站](https://www.7-zip.org/)
- [7-Zip 下载页面](https://www.7-zip.org/download.html)
- [第三方组件声明](THIRD-PARTY-NOTICES.txt)

## 项目愿景

WinC 希望成为一个简单、可靠、无广告的 Windows 解压缩工具：安装后即可使用，需要时安静工作，不需要时不打扰用户。
