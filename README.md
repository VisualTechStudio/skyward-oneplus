# Skyward Recovery (OnePlus Unofficial Fork)

> **⚠️ 声明 / Disclaimer**
>
> **本项目并非 Skyward 官方版本**，而是基于上游官方项目 [kirklin/skyward](https://github.com/kirklin/skyward) 创建的非官方分支（Unofficial Fork）。
>
> 本分支在官方 Skyward（`v0.6.1+`）的基础上，针对 **OnePlus（一加）设备** 的硬件特性、内核/设备树机制与刷机场景进行了专项适配与深度体验优化。所有源码均遵循上游 **AGPL-3.0-or-later** 开源协议。

---

## 目录结构

本仓库主目录仅保留**所有一加设备通用的 Skyward 核心源码**，各平台/机型的特定配置按芯片平台分目录存放：

```text
.
├── .github/
│   ├── actions/setup/        # Rust + Android NDK r29 + cargo-ndk 构建环境
│   └── workflows/build.yml   # GitHub Actions 手动构建工作流 (workflow_dispatch)
├── SM8650/
│   └── corvette.toml         # 一加 Ace 3 Pro (PJX110 / corvette) 机型配置
├── crates/                   # 通用 Skyward 核心源码（已集成一加适配补丁）
├── resources/                # 打包所需字体与开源许可
├── Cargo.toml
├── Cargo.lock
├── LICENSE                   # AGPL-3.0-or-later
└── rust-toolchain.toml
```

### 已适配设备

| 平台 | 机型 | 代号 | 配置文件 | 状态 |
| :--- | :--- | :--- | :--- | :--- |
| **SM8650** (骁龙 8 Gen 3) | 一加 Ace 3 Pro (`PJX110`) | `corvette` | [`SM8650/corvette.toml`](SM8650/corvette.toml) | ✅ 实机验证通过（显示/触控/解密/Wi-Fi/震动/MTP/Fastbootd） |

---

## 相对官方版本的具体修改与优化

在 [kirklin/skyward](https://github.com/kirklin/skyward) 上游源码基础上，本分支做了以下具体修改：

### 1. 显示与背光（Oplus 面板适配）
- **`crates/skyward/src/ui.rs`**：在 `NORMAL_MAX` 亮度属性表中新增 Oplus 设备树属性 `oplus,dsi-bl-normal-max-level` 和 `oplus,dsi-brightness-normal-max-level`，解决一加机型进入 Recovery 后背光异常/黑屏的问题。
- **`crates/skyward/src/ui.rs`**：在打开 `KmsSurface` 前增加 `/dev/dri/card0` 就绪等待（最长 10s），修复 `fastbootd` 早期启动竞态导致渲染崩溃并回退到 Recovery 的问题。

### 2. Data 解密与 VNDK APEX 提取（兼容 ColorOS & HyperOS 移植包）
- **`crates/skyward/src/secure.rs` & `crates/skyward/Cargo.toml`**：引入 `rust-fs-core` 与 `rust-fs-erofs`，实现**纯用户态 EROFS + ext4 VNDK APEX 提取器**，将 `com.android.vndk.v34.apex` 中的 `lib64` 直接解压到 `/skyward/apex/com.android.vndk.v34/lib64`（`0755` 权限）。
  - 彻底绕过 SELinux 拒绝 `loop` 挂载及 `/apex` 分区 `noexec` 限制；
  - 不占用任何 `loop` 设备，彻底解决挂载 `system_ext` 后无法卸载的问题；
  - 同时兼容原厂 ColorOS（EROFS）与第三方 HyperOS 移植包（ext4/EROFS）。
- **`crates/skyward-programs/src/secure.rs`**：新增 NXP Weaver HAL 识别（`.nxp` → `/odm/bin/hw/android.hardware.weaver-service.nxp`），修复一加设备锁屏凭据校验失败的问题。
- **`crates/skyward-programs/src/phone.rs`**：解析 OEM `.rc` 脚本时对非标准语法进行容错跳过，避免因部分一加 `.rc` 注释/语句导致密钥服务发现中断。

### 3. Oplus Phoenix 双重看门狗解除（修复刷机中途自动重启）
- **`crates/skyward-pack/src/main.rs`**：
  - 禁用原厂 ramdisk 中的 `phoenix_recovery` 服务（消除 300 秒强制重启）；
  - 启动阶段向 `/proc/phoenix` 写入 `SET_BOOTSTAGE@ANDROID_BOOT_COMPLETED` 与 `PHOENIX_BOOT_COMPLETED`（解除 240 秒内核看门狗）。
  - 彻底解决 `fastbootd` 刷写大体积 `super` 分区到一半时自动重启的问题。

### 4. Fastbootd 与 Recovery 启动/切换速度优化
- **`crates/skyward-pack/src/main.rs`**：禁用 `vendor.health-recovery` 并从 Recovery VINTF manifest 中移除 `android.hardware.health-service.qti.xml`，消除 `fastbootd` 启动以及 `fastbootd → Recovery` 切换时的 **10 秒卡死**（实测进入 `fastbootd` 耗时从 ~21.2s 缩短至 ~9.1s）。
- **`crates/skyward/src/main.rs`**：在 USB 初始化前提前读取 BCB，当目标模式为 `Work::Fastboot` 时直接设置 `sys.usb.config=fastboot`，跳过冗余的 `adbd` 启停过程。
- **`crates/skyward/src/secure.rs`**：将 `ctl.restart servicemanager` 改为 `ctl.stop` + 等待 `stopped` + `ctl.start`，消除每次进入 Recovery 时的 **5 秒 `init` 重启节流等待**。
- **`crates/skyward/src/ui.rs`**：
  - 优化 `usb_link()` 与 `fastboot_status()`：当 `sys.usb.controller` 或 `sys.usb.state` 尚未切至 `fastboot` 时显示“正在连接”而非误报“未连接电脑”，将状态轮询间隔缩短至 250ms，并将 `USB_TIMEOUT` 放宽至 15s；
  - 在 `enter_recovery()` 挂载分区并加载 VNDK 后重新初始化 `wlan::Worker`，修复从 `fastbootd` 切回 Recovery 后 Wi-Fi 报错的问题。

### 5. Wi-Fi 启动速度优化（后台异步预热）
- **`crates/skyward/src/wlan.rs` & `crates/skyward/src/ui.rs`**：
  - 一加 SM8650（WCN7850 / `qca_cld3_kiwi_v2`）设备树写死了 `qcom,wlan-cbc-enabled`（冷启动射频校准 8.3s）与 `use-nv-mac`（无 Modem 环境下 DMS QMI 超时 11.2s），首次开启需等待 ~22s；
  - 新增**进入 Recovery 时的后台异步驱动预热**（在独立线程完成固件放置、驱动加载与 `fs_ready=1` 触发，不阻塞 UI，不影响 `fastbootd`），使校准与超时在输入解锁密码/浏览界面期间静默完成，之后手动开启 Wi-Fi 耗时降至 **约 1 秒**；
  - 将 `INTERFACE_WAIT` 从 20s 放宽至 40s，避免极端冷启动情况下首次开启超时失败。

### 6. 震动反馈适配与手感调校
- **`crates/skyward/src/haptics.rs`**：支持读取一加 `/sys/class/qcom-haptics/t_lra_us` 谐振周期节点（微秒转频率：`1_000_000 / t_lra_us`，如 `7692 us → 130.0 Hz`），修复一加机型无震动问题。
- **`SM8650/corvette.toml`**：针对 0916 Turbo X 轴线性马达将震动强度区间调校为 `lightest = 0.25, strongest = 0.60`，消除最高档过强发散的问题。

### 7. 系统版本识别与 MTP 文件传输修复
- **`crates/skyward-info/src/lib.rs`**：`os_version` 增加多级属性回退链（`cfg.device.os_version_prop` → `ro.build.display.id.show` → `ro.build.display.id`），无论当前系统是原厂 ColorOS 还是 HyperOS 移植包，关于页面均可正确显示系统版本。
- **`crates/skyward-pack/src/mtp.rc`**：移除小米专属条件 `&& property:sys.usb.config_disable=0`，修复一加设备解密后无法开启 MTP 文件传输的问题。

### 8. Windows 主机打包兼容
- **`crates/skyward-bootimg/src/ramdisk.rs`、`crates/skyward-block/`、`crates/skyward-sys/`**：补齐 `#[cfg(unix)]` 跨平台编译守卫与内置 `lz4_legacy` 压缩回退，使 `skyward-pack` 可直接在 Windows 主机编译与打包。

---

## 构建指南

### 方式一：GitHub Actions 手动构建（推荐）

本仓库提供纯手动触发的 GitHub Actions 工作流（[`.github/workflows/build.yml`](.github/workflows/build.yml)）：

1. 进入仓库 **Actions** → 选择 **Build Skyward (OnePlus)** → 点击 **Run workflow**；
2. 填写参数：
   - **`platform`**：平台目录名（默认 `SM8650`）；
   - **`device`**：机型代号（默认 `corvette`）；
   - **`stock_recovery_url`**（可选）：官方原版 `recovery.img` 的直链。如果填写，CI 会自动调用 `skyward-pack` 生成可直接刷入的 `.img` 压缩包；如果留空，CI 会产出编译好的 `skyward`、`system-init`、`skyward-pack` 二进制包供本地打包；
   - **`stock_version`**（可选）：用于输出文件名标记的底包版本号（如 `PJX110_17.0.1.200`）。
3. 构建完成后在本次运行页面的 **Artifacts** 中下载产物。

### 方式二：本地构建与打包

前置依赖：Rust `1.100.0`（含 `aarch64-linux-android` target）、`cargo-ndk 4.1.2`、Android NDK `r29`。

```bash
# 1. 编译手机端 skyward 主程序
cargo ndk -t arm64-v8a --platform 34 build --locked --release -p skyward

# 2. 静态编译双系统引导程序 system-init
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo ndk -t arm64-v8a --platform 34 build --locked --release -p skyward-system-init --target-dir target/system-init

# 3. 编译主机端打包工具 skyward-pack
cargo build --locked --release -p skyward-pack

# 4. 基于原厂 recovery.img 打包（以一加 Ace 3 Pro 为例）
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

---

## 刷入方式

建议同时刷入 A/B 双槽，确保切换槽位后仍可正常进入：

```bash
fastboot flash recovery_a skyward-v0.6.1-corvette-PJX110_17.0.1.200.img
fastboot flash recovery_b skyward-v0.6.1-corvette-PJX110_17.0.1.200.img
fastboot reboot recovery
```

---

## 贡献者 / Contributors

- **[@VisualTechStudio](https://github.com/VisualTechStudio)** — 仓库维护、真机测试与调校
- **Antigravity (Google DeepMind)** — 一加设备底层适配、内核/驱动调试、源码补丁与自动化构建协助

## 致谢与协议

- 上游项目：[kirklin/skyward](https://github.com/kirklin/skyward)
- 开源协议：[AGPL-3.0-or-later](LICENSE)
