#!/usr/bin/env python3
"""
Parse a GitHub Device Request Issue form, inspect downloaded stock images
(recovery.img, vendor_boot.img, vendor_dlkm.img), and generate a Skyward
OnePlus device configuration TOML plus a bilingual (ZH/EN) analysis report.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import urlparse


SOC_CATALOG: dict[str, dict[str, str]] = {
    "SM8750": {
        "hans": "骁龙®8至尊版移动平台",
        "hant": "Snapdragon® 8 Elite 行動平台",
        "en": "Snapdragon® 8 Elite Mobile Platform",
    },
    "SM8650": {
        "hans": "第三代骁龙®8移动平台",
        "hant": "Snapdragon® 8 Gen 3 行動平台",
        "en": "Snapdragon® 8 Gen 3 Mobile Platform",
    },
    "SM8635": {
        "hans": "第三代骁龙®8s移动平台",
        "hant": "Snapdragon® 8s Gen 3 行動平台",
        "en": "Snapdragon® 8s Gen 3 Mobile Platform",
    },
    "SM8550": {
        "hans": "第二代骁龙®8移动平台",
        "hant": "Snapdragon® 8 Gen 2 行動平台",
        "en": "Snapdragon® 8 Gen 2 Mobile Platform",
    },
    "SM8475": {
        "hans": "第一代骁龙®8+移动平台",
        "hant": "Snapdragon® 8+ Gen 1 行動平台",
        "en": "Snapdragon® 8+ Gen 1 Mobile Platform",
    },
    "SM8450": {
        "hans": "第一代骁龙®8移动平台",
        "hant": "Snapdragon® 8 Gen 1 行動平台",
        "en": "Snapdragon® 8 Gen 1 Mobile Platform",
    },
}

# Maps Issue Form headings (either zh or en substring) to internal field keys.
HEADING_MAP = [
    ("芯片平台", "platform"),
    ("SoC Platform", "platform"),
    ("机型名称", "model"),
    ("Device Model", "model"),
    ("机型代号", "codename"),
    ("Device Codename", "codename"),
    ("屏幕参数", "display"),
    ("Display Specs", "display"),
    ("原厂底包版本号", "stock_version"),
    ("Stock Firmware Version", "stock_version"),
    ("全量包直链", "ota_url"),
    ("Full OTA Zip URL", "ota_url"),
    ("recovery.img", "recovery_url"),
    ("vendor_boot.img", "vendor_boot_url"),
    ("vendor_dlkm.img", "vendor_dlkm_url"),
    ("补充信息", "notes"),
    ("Additional Notes", "notes"),
]


def parse_issue_body(body: str) -> dict[str, str]:
    """Parse GitHub Issue Form markdown (`### Heading\\n\\nValue`)."""
    sections: dict[str, str] = {}
    current_key: str | None = None
    buf: list[str] = []

    def flush() -> None:
        if current_key is not None:
            val = "\n".join(buf).strip()
            if val in ("_No response_", "None", "N/A", "-"):
                val = ""
            sections[current_key] = val

    for line in body.splitlines():
        m = re.match(r"^###\s+(.+?)\s*$", line)
        if m:
            flush()
            heading = m.group(1)
            current_key = None
            for needle, key in HEADING_MAP:
                if needle.lower() in heading.lower():
                    current_key = key
                    break
            buf = []
        else:
            buf.append(line)
    flush()
    return sections


def validate_url(url: str, field: str, required: bool) -> str:
    url = url.strip()
    if not url:
        if required:
            raise ValueError(f"Missing required field: {field}")
        return ""
    parsed = urlparse(url)
    if parsed.scheme != "https" or not parsed.netloc:
        raise ValueError(f"{field} must be a valid https:// URL (got: {url!r})")
    host = parsed.hostname or ""
    if host in ("localhost", "127.0.0.1", "::1") or host.startswith(("10.", "192.168.", "172.16.")):
        raise ValueError(f"{field} points to a disallowed private/local address")
    return url


def parse_display(raw: str) -> tuple[int, int, int, float]:
    m = re.search(r"(\d{3,4})\s*[xX×]\s*(\d{3,4})", raw)
    if not m:
        raise ValueError(f"Cannot parse display resolution from {raw!r}; expected e.g. '1264x2780, 480, 6.78'")
    width, height = int(m.group(1)), int(m.group(2))
    rest = raw[m.end() :]
    nums = re.findall(r"\d+(?:\.\d+)?", rest)
    density = int(float(nums[0])) if len(nums) >= 1 else 480
    diagonal = float(nums[1]) if len(nums) >= 2 else 6.78
    return width, height, density, diagonal


def validate_fields(fields: dict[str, str]) -> dict[str, object]:
    platform = fields.get("platform", "").strip().upper()
    if not re.fullmatch(r"[A-Z0-9_-]{2,24}", platform):
        raise ValueError(f"Invalid platform name: {platform!r}")

    codename = fields.get("codename", "").strip().lower()
    if not re.fullmatch(r"[a-z0-9_-]{2,32}", codename):
        raise ValueError(f"Invalid codename: {codename!r}")

    model = fields.get("model", "").strip()
    if not model:
        raise ValueError("Missing required field: model")

    stock_version = re.sub(r"[^A-Za-z0-9._-]", "_", fields.get("stock_version", "custom").strip()) or "custom"
    width, height, density, diagonal = parse_display(fields.get("display", ""))

    ota_url = validate_url(fields.get("ota_url", ""), "ota_url", required=False)
    recovery_url = validate_url(fields.get("recovery_url", ""), "recovery_url", required=False)
    vendor_boot_url = validate_url(fields.get("vendor_boot_url", ""), "vendor_boot_url", required=False)
    vendor_dlkm_url = validate_url(fields.get("vendor_dlkm_url", ""), "vendor_dlkm_url", required=False)

    if not ota_url and not recovery_url:
        raise ValueError("Must provide either Full OTA Zip URL (ota_url) or Stock recovery.img URL (recovery_url)")

    return {
        "platform": platform,
        "codename": codename,
        "model": model,
        "stock_version": stock_version,
        "width": width,
        "height": height,
        "density": density,
        "diagonal": diagonal,
        "ota_url": ota_url,
        "recovery_url": recovery_url,
        "vendor_boot_url": vendor_boot_url,
        "vendor_dlkm_url": vendor_dlkm_url,
        "notes": fields.get("notes", "").strip(),
    }


def scan_binary_strings(path: Path, pattern: re.Pattern[str]) -> set[str]:
    """Scan a binary image with `strings` (and optional 7z listing) for matching tokens."""
    found: set[str] = set()
    if not path.is_file():
        return found
    try:
        proc = subprocess.run(
            ["strings", "-n", "6", str(path)],
            capture_output=True,
            text=True,
            errors="ignore",
            check=False,
        )
        for m in pattern.finditer(proc.stdout):
            found.add(m.group(0))
    except FileNotFoundError:
        data = path.read_bytes().decode("latin-1", errors="ignore")
        for m in pattern.finditer(data):
            found.add(m.group(0))
    return found


def list_image_files(path: Path) -> list[str]:
    """List filenames inside an EROFS or ext4 partition image when Linux tools are present."""
    if not path.is_file():
        return []
    files: list[str] = []
    # Try erofs-utils (fsck.erofs --extract is not needed; dump.erofs / fsck.erofs --ls works)
    for cmd in (
        ["fsck.erofs", "--ls", str(path)],
        ["debugfs", "-R", "ls -l lib/modules", str(path)],
    ):
        try:
            proc = subprocess.run(cmd, capture_output=True, text=True, errors="ignore", check=False)
            if proc.returncode == 0 and proc.stdout:
                files.extend(proc.stdout.splitlines())
        except FileNotFoundError:
            continue
    return files


def inspect_images(recovery: Path | None, vendor_boot: Path | None, vendor_dlkm: Path | None) -> dict[str, object]:
    wlan_ko_re = re.compile(r"(qca_cld3_[a-z0-9_]+)\.ko")
    interesting_re = re.compile(
        r"(?:qca_cld3_[a-z0-9_]+\.ko|t_lra_us|lra_frequency_hz|modem_st1|modemst1|oplusstanvbk|qcom-haptics|cnss2|rfkill)"
    )

    hits: dict[str, set[str]] = {}
    wlan_found: set[str] = set()
    for label, p in [("recovery", recovery), ("vendor_boot", vendor_boot), ("vendor_dlkm", vendor_dlkm)]:
        if p and p.is_file():
            for line in list_image_files(p):
                for m in wlan_ko_re.finditer(line):
                    wlan_found.add(m.group(1))
            hits[label] = scan_binary_strings(p, interesting_re)
            for h in hits[label]:
                m = wlan_ko_re.fullmatch(h)
                if m:
                    wlan_found.add(m.group(1))
        else:
            hits[label] = set()

    all_hits = set().union(*hits.values())
    wlan_candidates = sorted(wlan_found)
    # Prefer specific chipset drivers (e.g. qca_cld3_kiwi_v2, qca_cld3_peach_v2) over generic qca_cld3_wlan.
    specific_wlan = [w for w in wlan_candidates if w != "qca_cld3_wlan"]
    wlan_module = specific_wlan[0] if specific_wlan else (wlan_candidates[0] if wlan_candidates else "qca_cld3_kiwi_v2")
    wlan_detected = bool(wlan_candidates)

    # Derive firmware subdir (e.g. qca_cld3_kiwi_v2 -> kiwi_v2, qca_cld3_peach_v2 -> peach_v2)
    wlan_chip = wlan_module.removeprefix("qca_cld3_")
    if wlan_chip == "wlan":
        wlan_chip = "qca_cld"

    resonance = "/sys/class/qcom-haptics/t_lra_us"
    if "lra_frequency_hz" in all_hits and "t_lra_us" not in all_hits:
        resonance = "/sys/class/qcom-haptics/lra_frequency_hz"

    efs = ["modem_st1", "modem_st2", "persist", "oplusstanvbk"]
    if "modemst1" in all_hits and "modem_st1" not in all_hits:
        efs = ["modemst1", "modemst2", "persist", "oplusstanvbk"]

    return {
        "wlan_module": wlan_module,
        "wlan_chip": wlan_chip,
        "wlan_detected": wlan_detected,
        "wlan_candidates": wlan_candidates,
        "resonance": resonance,
        "efs": efs,
        "hits_by_image": {k: sorted(v) for k, v in hits.items()},
    }


def render_toml(meta: dict[str, object], info: dict[str, object]) -> str:
    platform = str(meta["platform"])
    soc = SOC_CATALOG.get(platform)
    soc_line = ""
    if soc:
        soc_line = f'soc = {{ hans = "{soc["hans"]}", hant = "{soc["hant"]}", en = "{soc["en"]}" }}\n'

    wlan_module = str(info["wlan_module"])
    wlan_chip = str(info["wlan_chip"])
    resonance = str(info["resonance"])
    efs_list = ", ".join(f'"{p}"' for p in info["efs"])  # type: ignore[arg-type]

    return f"""[device]
codename = "{meta['codename']}"
brand = "OnePlus"
model = "{meta['model']}"
ab = true
{soc_line}os_version_prop = "ro.mi.os.version.incremental"

[display]
width = {meta['width']}
height = {meta['height']}
density = {meta['density']}
diagonal = {meta['diagonal']}
corner_radius = 120

[modules]
sources = ["vendor_boot", "vendor_dlkm", "vendor", "system_dlkm"]
load = []

[firmware]
partition = "modem"

[partitions]
mounted = ["persist"]

[[service]]
path = "/vendor/bin/sh"
args = ["/vendor/bin/init.kernel.post_boot.sh"]
libraries = ["/system/lib64", "/vendor/lib64"]
oneshot = true
user = "root"
groups = ["root", "system", "wakelock", "graphics"]

[wlan]
modules = ["rfkill", "{wlan_module}"]
writes = [{{ path = "/sys/kernel/cnss/fs_ready", value = "1" }}]
firmware = [
    {{ name = "wlan/qca_cld/{wlan_chip}/WCNSS_qcom_cfg.ini", path = "/vendor/etc/wifi/{wlan_chip}/WCNSS_qcom_cfg.ini" }},
    {{ name = "wlan/qca_cld/{wlan_chip}/wlan_mac.bin", path = "/mnt/vendor/persist/{wlan_chip}/wlan_mac.bin", optional = true }},
]
interface = "wlan0"
supplicant = "/vendor/bin/hw/wpa_supplicant"
libraries = ["/system/lib64", "/vendor/lib64"]
service = "android.hardware.wifi.supplicant.ISupplicant/default"
probe = "http://connect.rom.miui.com/generate_204"

[haptics]
resonance = "{resonance}"
strength = {{ lightest = 0.25, strongest = 0.60 }}

[backup]
efs = [{efs_list}]
data_skipped = [
    "vendor/tzstorage",
    "vendor/qtee",
    "vendor/goodix",
    "vendor/fingerprint",
    "vendor/fpdata",
    "vendor/silead",
]

[wipe]
logs = [
    "/data/oplus/log",
    "/data/vendor/diag",
    "/data/vendor/bsplog",
    "/data/vendor/log",
    "/data/vendor/ramdump",
    "/data/vendor/ramdump_ssr",
    "/data/vendor/ssrdump",
    "/data/vendor/tombstones",
    "/data/vendor/wlan_logs",
]
"""


def render_analysis(meta: dict[str, object], info: dict[str, object], config_rel: str) -> str:
    wlan_src = "从镜像自动识别 / Auto-detected from image" if info["wlan_detected"] else "未在镜像中检出，使用默认值 / Default fallback (please verify)"
    return f"""### 🤖 自动分析报告 / Automated Analysis Report

| 项目 / Item | 检测结果 / Detected Value |
| :--- | :--- |
| 平台 / Platform | `{meta['platform']}` |
| 机型 / Model | `{meta['model']}` (`{meta['codename']}`) |
| 屏幕 / Display | `{meta['width']}x{meta['height']}`, `{meta['density']} dpi`, `{meta['diagonal']}"` |
| 底包版本 / Stock Version | `{meta['stock_version']}` |
| 生成配置 / Config Path | `{config_rel}` |
| Wi-Fi 驱动 / WLAN Module | `{info['wlan_module']}` ({wlan_src}) |
| 震动节点 / Haptics Node | `{info['resonance']}` |
| EFS 分区 / EFS Partitions | `{", ".join(info['efs'])}` |

### ✅ 维护者审核清单 / Maintainer Review Checklist
- [ ] 核对 `{config_rel}` 中的屏幕参数、Wi-Fi 驱动与固件路径 / Verify display, WLAN module, and firmware paths in `{config_rel}`
- [ ] 提交者已下载本次 Actions 产出的测试镜像并真机验证（点亮 / 触控 / 解密 / Wi-Fi / 震动 / Fastbootd） / Submitter verified test image on real device
- [ ] 审核无误后合并 PR 正式上线 / Merge PR to publish device support
"""


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--issue-body-file", required=True)
    ap.add_argument("--parse-only", action="store_true")
    ap.add_argument("--recovery", type=Path)
    ap.add_argument("--vendor-boot", type=Path)
    ap.add_argument("--vendor-dlkm", type=Path)
    ap.add_argument("--out-toml", type=Path)
    ap.add_argument("--out-report", type=Path)
    ap.add_argument("--out-json", type=Path)
    args = ap.parse_args()

    body = Path(args.issue_body_file).read_text(encoding="utf-8")
    raw = parse_issue_body(body)
    meta = validate_fields(raw)

    if args.out_json:
        args.out_json.write_text(json.dumps(meta, ensure_ascii=False, indent=2), encoding="utf-8")

    if args.parse_only:
        print(json.dumps(meta, ensure_ascii=False))
        return 0

    info = inspect_images(args.recovery, args.vendor_boot, args.vendor_dlkm)
    config_rel = f"{meta['platform']}/{meta['codename']}.toml"

    if args.out_toml:
        args.out_toml.parent.mkdir(parents=True, exist_ok=True)
        args.out_toml.write_text(render_toml(meta, info), encoding="utf-8")

    if args.out_report:
        args.out_report.parent.mkdir(parents=True, exist_ok=True)
        args.out_report.write_text(render_analysis(meta, info, config_rel), encoding="utf-8")

    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        raise SystemExit(1)
