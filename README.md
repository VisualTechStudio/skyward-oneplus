<div align="center">

# Skyward Recovery · OnePlus

**专为 OnePlus（一加）设备适配与优化的 Skyward Recovery 非官方分支**

[![Release](https://img.shields.io/github/v/release/VisualTechStudio/skyward-oneplus?style=for-the-badge&logo=github&color=0969da)](https://github.com/VisualTechStudio/skyward-oneplus/releases/latest)
[![Stars](https://img.shields.io/github/stars/VisualTechStudio/skyward-oneplus?style=for-the-badge&logo=github&color=f59e0b)](https://github.com/VisualTechStudio/skyward-oneplus/stargazers)
[![Language](https://img.shields.io/github/languages/top/VisualTechStudio/skyward-oneplus?style=for-the-badge&logo=rust&color=dea584)](https://github.com/VisualTechStudio/skyward-oneplus)
[![License](https://img.shields.io/github/license/VisualTechStudio/skyward-oneplus?style=for-the-badge&color=22c55e)](LICENSE)
[![Upstream](https://img.shields.io/badge/Upstream-kirklin%2Fskyward-6366f1?style=for-the-badge&logo=git)](https://github.com/kirklin/skyward)

</div>

> [!IMPORTANT]
> **非官方版本声明**：本项目并非 Skyward 官方版本，而是基于上游 [kirklin/skyward](https://github.com/kirklin/skyward)（`v0.6.1+`）创建的第三方分支，在官方源码基础上针对 **OnePlus（一加）设备** 进行适配与体验优化，遵循上游 **AGPL-3.0-or-later** 开源协议。

---

## 📱 已适配设备

| 平台 | 机型 | 代号 | 配置文件 | 状态 |
| :--- | :--- | :--- | :--- | :--- |
| **SM8650** (骁龙 8 Gen 3) | 一加 Ace 3 Pro (`PJX110`) | `corvette` | [`SM8650/corvette.toml`](SM8650/corvette.toml) | ✅ 实机验证通过 |

---

## ✨ 相对官方的主要修改与优化

| 模块 | 修改内容 |
| :--- | :--- |
| **显示与背光** | 新增 Oplus 设备树亮度属性识别（`oplus,dsi-bl-normal-max-level` 等），并在渲染前等待 `/dev/dri/card0` 就绪 |
| **Data 解密与挂载** | 实现纯用户态 EROFS / ext4 VNDK APEX 提取至 `/skyward/apex`，无 `loop` 占用且分区可干净卸载；新增 NXP Weaver HAL 识别与 OEM `.rc` 语法容错 |
| **看门狗解除** | 禁用 `phoenix_recovery` 并写入 `/proc/phoenix` 启动完成标志，解除 Oplus 双重看门狗超时重启 |
| **启动与 Fastbootd 提速** | 移除 `vendor.health-recovery` VINTF 阻塞、跳过 `servicemanager` 5s 节流、`fastbootd` 直切 USB 配置并优化连接状态轮询，大幅缩短进入与切换耗时 |
| **Wi-Fi 体验优化** | 新增进入 Recovery 时的后台异步驱动预热，隐藏硬件冷启动校准与超时等待，手动开启速度大幅提升；放宽接口等待超时 |
| **震动反馈** | 支持一加 `/sys/class/qcom-haptics/t_lra_us` 周期换算谐振频率，并针对 0916 Turbo 线性马达调校震动强度上限 |
| **系统信息与 MTP** | 增加 `os_version` 多级属性回退链；移除 `mtp.rc` 中小米专属属性限制，修复解密后 MTP 文件传输 |
| **解压与刷机提速** | `unzip` 支持多核并行解压/校验与 `-p` 双线程管道缓冲；为 `zlib-rs`/`flate2`/`zstd`/`lz4_flex` 开启 `opt-level = 3` 完整优化 |
| **跨平台打包** | 补齐 `skyward-pack` 的 Windows 条件编译与内置 `lz4_legacy` 压缩回退 |

---

## 📂 目录结构

主目录仅保留**所有一加设备通用的核心源码**，特定机型配置按芯片平台分目录存放：

```text
.
├── .github/
│   ├── ISSUE_TEMPLATE/device_request.yml  # 新机型适配申请表单（中英双语）
│   └── workflows/
│       ├── build.yml                      # 手动构建工作流
│       └── device-intake.yml              # 新机型自动分析 + 试编译 + 自动提 PR
├── scripts/gen_device_config.py           # 镜像分析与配置生成脚本
├── SM8650/
│   └── corvette.toml                      # 一加 Ace 3 Pro 机型配置
├── crates/                                # 通用 Skyward 核心源码
├── resources/                             # 打包字体与许可
├── Cargo.toml
└── rust-toolchain.toml
```

---

## ➕ 提交新机型适配 / Submit a New Device

欢迎社区提交其他一加机型进行适配（**先审后合**）：

1. 前往 [**Issues → 新机型适配申请**](https://github.com/VisualTechStudio/skyward-oneplus/issues/new?template=device_request.yml)，填写芯片平台、机型名称/代号、屏幕参数，提供**官方全量包 `.zip` 直链**（自动使用 `payload-dumper-go` 解包，其余三个镜像填 `-` 即可）或单独的 `recovery.img`、`vendor_boot.img`、`vendor_dlkm.img` HTTPS 直链；
2. 维护者审核链接后，为 Issue 添加 `approved-to-build` 标签（或评论 `/build`）触发 GitHub Actions；
3. Actions 将自动解包分析镜像、生成 `<平台>/<代号>.toml`、打包测试版 Recovery 并自动提交 **Pull Request**；
4. 真机测试通过、维护者审核合并 PR 后即正式上线支持。

> **English**: Open a [**New Device Adaptation Request**](https://github.com/VisualTechStudio/skyward-oneplus/issues/new?template=device_request.yml) with either a **full OTA `.zip` URL** (auto-extracted via `payload-dumper-go`) or individual HTTPS links to `recovery.img`, `vendor_boot.img`, and `vendor_dlkm.img`. Once a maintainer adds the `approved-to-build` label (or comments `/build`), GitHub Actions automatically analyzes the images, builds a test recovery artifact, and opens a Pull Request for review before merging.

---

## 🛠️ 构建与刷入

### GitHub Actions 手动构建

1. 进入仓库 **Actions** → **Build Skyward (OnePlus)** → 点击 **Run workflow**；
2. 填写 `platform`（默认 `SM8650`）与 `device`（默认 `corvette`）；
3. 可选填入原厂 `recovery.img` 直链（`stock_recovery_url`）以自动打包可刷入镜像，留空则产出 `skyward` / `system-init` / `skyward-pack` 二进制包。

<details>
<summary><b>本地编译与打包命令（点击展开）</b></summary>

前置依赖：Rust `1.100.0`（含 `aarch64-linux-android`）、`cargo-ndk 4.1.2`、Android NDK `r29`。

```bash
# 编译手机端主程序与双系统引导程序
cargo ndk -t arm64-v8a --platform 34 build --locked --release -p skyward
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo ndk -t arm64-v8a --platform 34 build --locked --release -p skyward-system-init --target-dir target/system-init

# 编译主机端打包工具并打包
cargo build --locked --release -p skyward-pack
./target/release/skyward-pack recovery \
  --stock /path/to/stock_recovery.img \
  --binary target/aarch64-linux-android/release/skyward \
  --system-init target/system-init/aarch64-linux-android/release/system-init \
  --config SM8650/corvette.toml \
  --font resources/fonts/MiSansVF.ttf \
  --mono resources/fonts/KirkMono-Regular.ttf \
  --mono-license resources/fonts/KirkMono-OFL.txt \
  --out skyward-v0.6.1-corvette.img
```

</details>

### 刷入方法

建议同时刷入 A/B 双槽：

```bash
fastboot flash recovery_a skyward-v0.6.1-corvette-PJX110_17.0.1.200.img
fastboot flash recovery_b skyward-v0.6.1-corvette-PJX110_17.0.1.200.img
fastboot reboot recovery
```

---

## 🤝 贡献者与致谢

- **[@VisualTechStudio](https://github.com/VisualTechStudio)** — 仓库维护、真机测试与调校
- **Antigravity (Google DeepMind)** — 一加设备底层适配、内核/驱动调试、源码补丁与自动化构建协助
- 上游项目：[kirklin/skyward](https://github.com/kirklin/skyward) · 开源协议：[AGPL-3.0-or-later](LICENSE)
