//! What the phone's own secure services need before they will run inside a
//! recovery: the libraries their partitions were built against, and a
//! service directory that knows the phone describes them.

use anyhow::{ensure, Context, Result};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Where a phone keeps the bundles of shared libraries its own partitions
/// were built against.
const BUNDLE_DIRS: [&str; 4] = ["/mnt/system_ext/apex", "/mnt/system/system/apex", "/mnt/product/apex", "/vendor/apex"];

/// The file inside a bundle that holds its filesystem. It is stored whole,
/// so the bundle can be opened where it lies.
const BUNDLE_IMAGE: &str = "apex_payload.img";

/// Where Android opens its bundles, and the directory of 64-bit libraries
/// inside one.
const BUNDLE_MOUNT: &str = "/apex";
const BUNDLE_LIBS: &str = "lib64";

/// Which build of the vendor interface the phone's own partitions were
/// made for.
const VENDOR_INTERFACE: &str = "ro.vndk.version";

/// Where a recovery looks for the descriptions of the services the running
/// system carries, and the one the recovery writes there of the phone's
/// own.
const RECOVERY_DESCRIPTIONS: &str = "/system/etc/vintf/manifest";
const PHONE_DESCRIPTION: &str = "phone.xml";

/// The name init knows the service directory by, and the program it runs.
const DIRECTORY_SERVICE: &str = "servicemanager";
const DIRECTORY_PROGRAM: &str = "/system/bin/servicemanager";

/// Where init says which process each of its services runs as, one
/// property per service, the service's name following this.
const SERVICE_PIDS: &str = "init.svc_debug_pid.";

/// How long a service init starts again may take to register again.
const REGISTER_TIMEOUT: Duration = Duration::from_secs(10);

/// How long init may take to see a service it stopped gone.
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// The loader a program built to run before anything is mounted asks for,
/// and where the installed system keeps the one it was built for: in the
/// bundle that carries the rest of its own runtime.
const EARLY_LOADER: &str = "/system/bin/bootstrap/linker64";
const RUNTIME_BUNDLE: &str = "com.android.runtime";
const BUNDLE_LOADER: &str = "bin/linker64";

/// Which programs may register which hardware services, and where the
/// directory for those services looks for that.
const SERVICE_LABELS: &str = "/mnt/system/system/etc/selinux/plat_hwservice_contexts";
const RECOVERY_LABELS: &str = "/system/etc/selinux";

/// The driver the phone's hardware services talk over, as they expect to
/// find it and as a recovery has it.
const HARDWARE_DRIVER: &str = "/dev/hwbinder";
const HARDWARE_DRIVER_NODE: &str = "/dev/binderfs/hwbinder";

/// The directory for those services is itself one of them, and it turns
/// itself off when the running system does not describe it.
const HARDWARE_DIRECTORY: &str = "android.hidl.manager@1.2::IServiceManager/default";

/// What says the directory is off. It is read by the services, and in a
/// recovery there is nothing else to set it.
const DIRECTORY_OFF: &str = "hwservicemanager.disabled";

/// Where a recovery is given the descriptions of the services the running
/// system carries. A recovery has no framework of its own, so this is read
/// as the framework's description of what it offers.
const RECOVERY_MANIFEST: &str = "/system/etc/vintf/manifest.xml";

/// What the directory for the phone's hardware services of the older kind
/// needs before it will run inside a recovery. The program is the installed
/// system's own: it is built to run before any partition is mounted, so it
/// asks for a loader under a name a recovery does not carry; it decides what
/// may register from labels a recovery does not carry either; and it reads
/// the driver under a name that a recovery, which has the driver's own
/// filesystem, does not have.
///
/// `wanted` names the hardware services that will be asked for.
pub fn prepare_hardware_directory(wanted: &[String]) -> Result<()> {
    // A loader and the lowest libraries are built together and agree
    // between them on how a program's own storage is laid out, so the
    // installed system's programs are loaded by the installed system's
    // loader rather than by the older one a recovery carries.
    let loader = Path::new(EARLY_LOADER);
    let from = bundle(RUNTIME_BUNDLE)?
        .map(|at| at.join(BUNDLE_LOADER))
        .filter(|p| p.is_file())
        .with_context(|| format!("the installed system carries no {RUNTIME_BUNDLE}, which holds the loader its own programs ask for"))?;
    let dir = loader.parent().expect("the loader is in a directory");
    fs::create_dir_all(dir).with_context(|| format!("make {}", dir.display()))?;
    // Made under the recovery's own umask the folder is root's alone, and
    // the programs that ask for this loader run as the users their init
    // scripts name: as the system's own folder is, it is open to all.
    fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .with_context(|| format!("open {} to every user", dir.display()))?;
    if loader.exists() {
        fs::remove_file(loader).with_context(|| format!("take away {}", loader.display()))?;
    }
    std::os::unix::fs::symlink(&from, loader).with_context(|| format!("point {} at {}", loader.display(), from.display()))?;
    let driver = Path::new(HARDWARE_DRIVER);
    if !driver.exists() {
        std::os::unix::fs::symlink(HARDWARE_DRIVER_NODE, driver)
            .with_context(|| format!("point {HARDWARE_DRIVER} at {HARDWARE_DRIVER_NODE}"))?;
    }
    // The system's own init opens the driver to every program, as it does
    // /dev/binder; a recovery's, which uses none of it, leaves it root's
    // alone, and the directory and the services that register with it run
    // as the users their init scripts name.
    fs::set_permissions(driver, std::os::unix::fs::PermissionsExt::from_mode(0o666))
        .with_context(|| format!("open {HARDWARE_DRIVER} to every program"))?;
    let from = Path::new(SERVICE_LABELS);
    let into = Path::new(RECOVERY_LABELS).join(from.file_name().expect("a named file"));
    fs::create_dir_all(RECOVERY_LABELS).with_context(|| format!("make {RECOVERY_LABELS}"))?;
    // The directory reads both of these as the user its init script names,
    // and what the recovery makes under its own umask is root's alone: they
    // are given the modes the system's own copies have.
    fs::set_permissions(RECOVERY_LABELS, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .with_context(|| format!("open {RECOVERY_LABELS} to every user"))?;
    fs::copy(from, &into).with_context(|| format!("copy {} to {}", from.display(), into.display()))?;
    fs::write(RECOVERY_MANIFEST, describe_hardware(wanted)?).with_context(|| format!("write {RECOVERY_MANIFEST}"))?;
    fs::set_permissions(RECOVERY_MANIFEST, std::os::unix::fs::PermissionsExt::from_mode(0o644))
        .with_context(|| format!("let every user read {RECOVERY_MANIFEST}"))?;
    // The directory turns itself off when it cannot find its own
    // description, and a run of it before this was written may have left
    // that behind.
    skyward_sys::set_prop(DIRECTORY_OFF, "false")?;
    Ok(())
}

/// The description a recovery offers of the hardware services that will be
/// asked for, and of the directory they are asked of. Each is named as the
/// package it is in and the rest of its name, which is how a description
/// holds the two.
fn describe_hardware(wanted: &[String]) -> Result<String> {
    let mut out = String::from("<manifest version=\"1.0\" type=\"framework\">\n");
    for name in std::iter::once(HARDWARE_DIRECTORY).chain(wanted.iter().map(String::as_str)) {
        let (package, rest) = name
            .split_once('@')
            .with_context(|| format!("{name} does not read as a hardware service's name"))?;
        out.push_str("    <hal format=\"hidl\">\n");
        out.push_str(&format!("        <name>{package}</name>\n"));
        out.push_str("        <transport>hwbinder</transport>\n");
        out.push_str(&format!("        <fqname>@{rest}</fqname>\n"));
        out.push_str("    </hal>\n");
    }
    out.push_str("</manifest>\n");
    Ok(out)
}

/// Open the bundle of libraries the phone's own partitions were built
/// against and give the directory they are in. A phone whose partitions
/// need no bundle has none to open.
pub fn libraries() -> Result<Option<PathBuf>> {
    let Some(version) = skyward_sys::prop(VENDOR_INTERFACE) else { return Ok(None) };
    Ok(bundle(&format!("com.android.vndk.v{version}"))?.map(|at| at.join(BUNDLE_LIBS)))
}

/// Open the bundle of this name where it lies, and give where it is. A
/// bundle the phone does not carry gives nothing; one already open is left
/// as it is.
fn bundle(name: &str) -> Result<Option<PathBuf>> {
    let extracted = Path::new("/skyward/apex").join(name);
    if extracted.join(BUNDLE_LIBS).is_dir() {
        return Ok(Some(extracted));
    }
    let at = Path::new(BUNDLE_MOUNT).join(name);
    if skyward_block::mount::is_mount_point(&at)? {
        return Ok(Some(at));
    }
    let Some(file) = BUNDLE_DIRS.iter().map(|d| Path::new(d).join(format!("{name}.apex"))).find(|p| p.is_file()) else {
        return Ok(None);
    };
    let (offset, length) = image(&file)?;
    fs::create_dir_all(&extracted).with_context(|| format!("make {}", extracted.display()))?;
    if extract_erofs_libs(&file, offset, length, &extracted).is_ok()
        || extract_ext4_libs(&file, offset, length, &extracted).is_ok()
    {
        return Ok(Some(extracted));
    }
    let device = skyward_block::loopdev::attach(&file, offset, length)?;
    fs::create_dir_all(&at).with_context(|| format!("make {}", at.display()))?;
    skyward_block::mount::mount_ro(&device, &at)?;
    Ok(Some(at))
}

struct SliceFile {
    file: fs::File,
    offset: u64,
    length: u64,
}

impl fs_core::BlockRead for SliceFile {
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> fs_core::Result<()> {
        use std::os::unix::fs::FileExt;
        self.file.read_exact_at(buf, self.offset + offset).map_err(fs_core::Error::Io)
    }

    fn size_bytes(&self) -> u64 {
        self.length
    }
}

fn extract_erofs_libs(file: &Path, offset: u64, length: u64, at: &Path) -> Result<()> {
    use fs_erofs::{FileType, Filesystem, Inode};
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Arc;
    let f = fs::File::open(file).with_context(|| format!("open {}", file.display()))?;
    let filesystem = Filesystem::open(Arc::new(SliceFile { file: f, offset, length })).context("open erofs apex payload")?;
    let inode = filesystem.lookup_path(BUNDLE_LIBS).with_context(|| format!("lookup {BUNDLE_LIBS} in {}", file.display()))?;
    fn copy_erofs(filesystem: &Filesystem, inode: &Inode, to: &Path) -> Result<()> {
        match inode.file_type() {
            FileType::RegularFile => {
                let size = usize::try_from(inode.size).context("file too large")?;
                let mut data = vec![0u8; size];
                filesystem.read_file(inode, 0, &mut data).context("read file")?;
                fs::write(to, data).with_context(|| format!("write {}", to.display()))?;
                let _ = fs::set_permissions(to, fs::Permissions::from_mode(0o644));
            }
            FileType::Symlink => {
                let size = usize::try_from(inode.size).context("symlink too large")?;
                let mut data = vec![0u8; size];
                filesystem.read_file(inode, 0, &mut data).context("read symlink")?;
                let target = std::str::from_utf8(&data).context("symlink target utf8")?;
                let _ = fs::remove_file(to);
                std::os::unix::fs::symlink(target, to).with_context(|| format!("symlink {}", to.display()))?;
            }
            FileType::Dir => {
                fs::create_dir_all(to).with_context(|| format!("make {}", to.display()))?;
                let _ = fs::set_permissions(to, fs::Permissions::from_mode(0o755));
                for entry in filesystem.read_dir(inode).context("list dir")? {
                    if entry.name == b"." || entry.name == b".." {
                        continue;
                    }
                    let name = std::str::from_utf8(&entry.name).context("entry name utf8")?;
                    let child = filesystem.read_inode(entry.nid).with_context(|| format!("read {name}"))?;
                    copy_erofs(filesystem, &child, &to.join(name))?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    if let Some(parent) = at.parent() {
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o755));
    }
    let _ = fs::set_permissions(at, fs::Permissions::from_mode(0o755));
    copy_erofs(&filesystem, &inode, &at.join(BUNDLE_LIBS))
}

fn extract_ext4_libs(file: &Path, offset: u64, _length: u64, at: &Path) -> Result<()> {
    use std::os::unix::fs::{FileExt, PermissionsExt};
    let f = fs::File::open(file).with_context(|| format!("open {}", file.display()))?;
    let read_exact = |off: u64, buf: &mut [u8]| -> Result<()> {
        f.read_exact_at(buf, offset + off).context("read ext4 image")
    };
    let mut sb = [0u8; 1024];
    read_exact(1024, &mut sb)?;
    let u16_le = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let u32_le = |b: &[u8], o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    if u16_le(&sb, 0x38) != 0xEF53 {
        anyhow::bail!("not ext4");
    }
    let block_size = 1024u64 << u32_le(&sb, 0x18);
    let inodes_per_group = u32_le(&sb, 0x28) as u64;
    let inode_size = {
        let s = u16_le(&sb, 0x58) as u64;
        if s >= 128 { s } else { 128 }
    };
    let incompat = u32_le(&sb, 0x60);
    let desc_size = if (incompat & 0x80) != 0 && u16_le(&sb, 0xFE) >= 64 {
        u16_le(&sb, 0xFE) as u64
    } else {
        32
    };
    let bgdt_off = if block_size == 1024 { 2048 } else { block_size };

    let read_inode = |ino: u32| -> Result<Vec<u8>> {
        let group = (ino as u64 - 1) / inodes_per_group;
        let index = (ino as u64 - 1) % inodes_per_group;
        let mut gd = vec![0u8; desc_size as usize];
        read_exact(bgdt_off + group * desc_size, &mut gd)?;
        let mut table = u32_le(&gd, 8) as u64;
        if desc_size >= 64 {
            table |= (u32_le(&gd, 40) as u64) << 32;
        }
        let mut buf = vec![0u8; inode_size as usize];
        read_exact(table * block_size + index * inode_size, &mut buf)?;
        Ok(buf)
    };

    fn read_extents(
        read_exact: &dyn Fn(u64, &mut [u8]) -> Result<()>,
        block_size: u64,
        node: &[u8],
        out: &mut [u8],
    ) -> Result<()> {
        let u16_le = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let u32_le = |b: &[u8], o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        if u16_le(node, 0) != 0xF30A {
            anyhow::bail!("bad ext4 extent header");
        }
        let entries = u16_le(node, 2) as usize;
        let depth = u16_le(node, 6);
        for i in 0..entries {
            let e = &node[12 + i * 12..24 + i * 12];
            if depth == 0 {
                let logical = u32_le(e, 0) as u64;
                let raw_len = u16_le(e, 4);
                let uninit = raw_len > 32768;
                let len = if uninit { raw_len - 32768 } else { raw_len } as u64;
                if uninit {
                    continue;
                }
                let phys = ((u16_le(e, 6) as u64) << 32) | (u32_le(e, 8) as u64);
                let dst_off = (logical * block_size) as usize;
                let nbytes = (len * block_size) as usize;
                if dst_off < out.len() {
                    let take = nbytes.min(out.len() - dst_off);
                    read_exact(phys * block_size, &mut out[dst_off..dst_off + take])?;
                }
            } else {
                let leaf = ((u16_le(e, 8) as u64) << 32) | (u32_le(e, 4) as u64);
                let mut blk = vec![0u8; block_size as usize];
                read_exact(leaf * block_size, &mut blk)?;
                read_extents(read_exact, block_size, &blk, out)?;
            }
        }
        Ok(())
    }

    let read_inode_data = |inode: &[u8]| -> Result<Vec<u8>> {
        let mode = u16_le(inode, 0);
        let kind = mode & 0xF000;
        let mut size = u32_le(inode, 4) as u64;
        if kind == 0x8000 {
            size |= (u32_le(inode, 0x6C) as u64) << 32;
        }
        let blocks = u32_le(inode, 0x1C);
        let flags = u32_le(inode, 0x20);
        let iblock = &inode[0x28..0x64];
        if kind == 0xA000 && size <= 60 && blocks == 0 {
            return Ok(iblock[..size as usize].to_vec());
        }
        let mut out = vec![0u8; size as usize];
        if (flags & 0x80000) != 0 {
            read_extents(&read_exact, block_size, iblock, &mut out)?;
        } else {
            let mut written = 0usize;
            for i in 0..12 {
                if written >= out.len() {
                    break;
                }
                let blk = u32_le(iblock, i * 4) as u64;
                let take = (block_size as usize).min(out.len() - written);
                if blk != 0 {
                    read_exact(blk * block_size, &mut out[written..written + take])?;
                }
                written += take;
            }
            if written < out.len() {
                let ind = u32_le(iblock, 48) as u64;
                if ind != 0 {
                    let mut ptrs = vec![0u8; block_size as usize];
                    read_exact(ind * block_size, &mut ptrs)?;
                    for chunk in ptrs.chunks_exact(4) {
                        if written >= out.len() {
                            break;
                        }
                        let blk = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as u64;
                        let take = (block_size as usize).min(out.len() - written);
                        if blk != 0 {
                            read_exact(blk * block_size, &mut out[written..written + take])?;
                        }
                        written += take;
                    }
                }
            }
        }
        Ok(out)
    };

    let list_dir = |inode: &[u8]| -> Result<Vec<(String, u32)>> {
        let data = read_inode_data(inode)?;
        let mut entries = Vec::new();
        let mut pos = 0usize;
        while pos + 8 <= data.len() {
            let ino = u32_le(&data, pos);
            let rec_len = u16_le(&data, pos + 4) as usize;
            let name_len = data[pos + 6] as usize;
            if rec_len == 0 || pos + rec_len > data.len() {
                break;
            }
            if ino != 0 && name_len > 0 && pos + 8 + name_len <= pos + rec_len {
                if let Ok(name) = std::str::from_utf8(&data[pos + 8..pos + 8 + name_len]) {
                    if name != "." && name != ".." {
                        entries.push((name.to_string(), ino));
                    }
                }
            }
            pos += rec_len;
        }
        Ok(entries)
    };

    let root = read_inode(2)?;
    let (_, lib_ino) = list_dir(&root)?
        .into_iter()
        .find(|(name, _)| name == BUNDLE_LIBS)
        .with_context(|| format!("lookup {BUNDLE_LIBS} in ext4 {}", file.display()))?;

    fn copy_ext4(
        read_inode: &dyn Fn(u32) -> Result<Vec<u8>>,
        read_inode_data: &dyn Fn(&[u8]) -> Result<Vec<u8>>,
        list_dir: &dyn Fn(&[u8]) -> Result<Vec<(String, u32)>>,
        ino: u32,
        to: &Path,
    ) -> Result<()> {
        let inode = read_inode(ino)?;
        let kind = u16::from_le_bytes([inode[0], inode[1]]) & 0xF000;
        match kind {
            0x8000 => {
                let data = read_inode_data(&inode)?;
                fs::write(to, data).with_context(|| format!("write {}", to.display()))?;
                let _ = fs::set_permissions(to, fs::Permissions::from_mode(0o644));
            }
            0xA000 => {
                let data = read_inode_data(&inode)?;
                let target = std::str::from_utf8(&data).context("symlink utf8")?;
                let _ = fs::remove_file(to);
                std::os::unix::fs::symlink(target, to).with_context(|| format!("symlink {}", to.display()))?;
            }
            0x4000 => {
                fs::create_dir_all(to).with_context(|| format!("make {}", to.display()))?;
                let _ = fs::set_permissions(to, fs::Permissions::from_mode(0o755));
                for (name, child_ino) in list_dir(&inode)? {
                    copy_ext4(read_inode, read_inode_data, list_dir, child_ino, &to.join(name))?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    if let Some(parent) = at.parent() {
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o755));
    }
    let _ = fs::set_permissions(at, fs::Permissions::from_mode(0o755));
    copy_ext4(&read_inode, &read_inode_data, &list_dir, lib_ino, &at.join(BUNDLE_LIBS))
}

/// Where the filesystem lies inside a bundle.
fn image(file: &Path) -> Result<(u64, u64)> {
    let f = fs::File::open(file).with_context(|| format!("open {}", file.display()))?;
    let mut bundle = zip::ZipArchive::new(f).with_context(|| format!("read what is in {}", file.display()))?;
    let entry = bundle.by_name(BUNDLE_IMAGE).with_context(|| format!("{} holds no {BUNDLE_IMAGE}", file.display()))?;
    if entry.compression() != zip::CompressionMethod::Stored {
        anyhow::bail!("{} keeps its {BUNDLE_IMAGE} packed, which cannot be opened where it lies", file.display());
    }
    let start = entry.data_start().with_context(|| format!("{BUNDLE_IMAGE} in {} says where it is not", file.display()))?;
    Ok((start, entry.size()))
}

/// Tell the phone's service directory of the services in `wanted`, which
/// the phone's own programs register and the recovery itself may serve.
/// The directory turns away a hardware service the running system does
/// not describe, and a recovery starts up describing only the few services
/// of its own. The recovery writes one description of its own for them
/// all: where a phone tells of a service differs from phone to phone, in a
/// description of one program or in the one a whole partition shares, and
/// the directory reads the whole of its description directory at once, so
/// that one file it cannot make sense of leaves it describing nothing.
pub fn publish_descriptions(wanted: &[String]) -> Result<()> {
    let into = Path::new(RECOVERY_DESCRIPTIONS);
    fs::create_dir_all(into).with_context(|| format!("make {}", into.display()))?;
    // Both directories read these as the users their init scripts name,
    // and what the recovery makes under its own umask is root's alone: the
    // folder and the description are given the modes the system's own have.
    fs::set_permissions(into, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .with_context(|| format!("open {} to every user", into.display()))?;
    let to = into.join(PHONE_DESCRIPTION);
    // A service told of twice has the directory take none of what it
    // reads, so what the descriptions the recovery ships with tell of
    // already, as they do of the boot control on some phones, is left out.
    let mut shipped = vec![PathBuf::from(RECOVERY_MANIFEST)];
    for entry in fs::read_dir(into).with_context(|| format!("read {}", into.display()))? {
        shipped.push(entry.with_context(|| format!("read {}", into.display()))?.path());
    }
    let mut told = Vec::new();
    for path in shipped.iter().filter(|p| **p != to && p.extension().is_some_and(|e| e == "xml") && p.is_file()) {
        let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let services = skyward_programs::description::read(&text).with_context(|| format!("read {}", path.display()))?;
        told.extend(services.iter().map(skyward_programs::description::Described::name));
    }
    let untold: Vec<String> = wanted.iter().filter(|name| !told.contains(name)).cloned().collect();
    fs::write(&to, skyward_programs::description::offering(&untold)?).with_context(|| format!("write {}", to.display()))?;
    fs::set_permissions(&to, std::os::unix::fs::PermissionsExt::from_mode(0o644)).with_context(|| format!("let every user read {}", to.display()))?;
    let rewritten = say_framework(into)?;
    // The directory reads the descriptions once and keeps to them, so one
    // that read them before these were written has to start again to see
    // these. One an earlier run of the recovery service had start again
    // knows them already, and is left with what has registered with it
    // since.
    let binder = skyward_binder::driver::Binder::open()?;
    // The first it does not know described settles that it starts again.
    let mut unknown = false;
    for name in wanted {
        if !skyward_binder::service::declared(&binder, name).with_context(|| format!("ask the service directory whether it knows {name} described"))? {
            unknown = true;
            break;
        }
    }
    if unknown || rewritten > 0 {
        // It comes back knowing nothing of what had registered with it,
        // and nothing registers again by itself, so init starts each of
        // those services again, as the installed system's init does
        // whenever its directory restarts.
        let registered = registered()?;
        let was = crate::services::running(DIRECTORY_PROGRAM);
        skyward_sys::set_prop("ctl.stop", DIRECTORY_SERVICE).context("have init stop the service directory")?;
        skyward_sys::wait_prop(&format!("init.svc.{DIRECTORY_SERVICE}"), "stopped", STOP_TIMEOUT)?;
        skyward_sys::set_prop("ctl.start", DIRECTORY_SERVICE).context("have init start the service directory again")?;
        answering_again(was)?;
        register_again(&registered)?;
    }
    Ok(())
}

/// What has registered with the service directory, each with the init
/// service whose process serves it; the directory's own entry is left out.
fn registered() -> Result<Vec<(String, String)>> {
    let Some(directory) = crate::services::running(DIRECTORY_PROGRAM) else { return Ok(Vec::new()) };
    let binder = skyward_binder::driver::Binder::open()?;
    let started = skyward_sys::props(SERVICE_PIDS);
    let mut out = Vec::new();
    for name in skyward_binder::service::names(&binder)? {
        let Some(service) = skyward_binder::service::find(&binder, &name)? else { continue };
        let pid = skyward_binder::service::pid(&service).with_context(|| format!("ask which process serves {name}"))?;
        if pid == directory {
            continue;
        }
        let (prop, _) = started
            .iter()
            .find(|(_, value)| value.parse() == Ok(pid))
            .with_context(|| format!("{name} is served by process {pid}, which init does not run, so nothing would register it again"))?;
        out.push((name, prop[SERVICE_PIDS.len()..].to_string()));
    }
    Ok(out)
}

/// Have init start again the services behind what had registered, and wait
/// until each name is registered once more. A restart through init waits
/// out the pause it keeps between two starts of a service, seconds after
/// the service last started; stopping it and starting it does not.
fn register_again(registered: &[(String, String)]) -> Result<()> {
    let services: BTreeSet<&str> = registered.iter().map(|(_, service)| service.as_str()).collect();
    for service in &services {
        skyward_sys::set_prop("ctl.stop", service).with_context(|| format!("have init stop {service}"))?;
    }
    for service in &services {
        skyward_sys::wait_prop(&format!("init.svc.{service}"), "stopped", STOP_TIMEOUT)?;
        skyward_sys::set_prop("ctl.start", service).with_context(|| format!("have init start {service} again"))?;
    }
    let binder = skyward_binder::driver::Binder::open()?;
    let until = Instant::now() + REGISTER_TIMEOUT;
    for (name, service) in registered {
        while skyward_binder::service::find(&binder, name)?.is_none() {
            ensure!(Instant::now() < until, "{name} has not registered again since init started {service} again");
            std::thread::sleep(Duration::from_millis(50));
        }
        skyward_sys::kmsg(&format!("{name} registered again from {service}"))?;
    }
    Ok(())
}

/// A description of what the running system offers, rather than of what
/// the phone's own partitions carry. A recovery publishes a description
/// into the place both readers take as the framework's, and the newer of
/// the two readers drops the whole set over one description that says it
/// is the phone's.
fn as_framework(text: &str) -> String {
    text.replace("type=\"device\"", "type=\"framework\"").replace("type='device'", "type='framework'")
}

/// Say the same of the descriptions already there, which a recovery ships
/// with, and give how many had to be rewritten.
fn say_framework(dir: &Path) -> Result<usize> {
    let mut rewritten = 0;
    for entry in fs::read_dir(dir).with_context(|| format!("read {}", dir.display()))? {
        let path = entry.with_context(|| format!("read {}", dir.display()))?.path();
        if path.extension().is_none_or(|e| e != "xml") {
            continue;
        }
        let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        let said = as_framework(&text);
        if said != text {
            fs::write(&path, said).with_context(|| format!("rewrite {}", path.display()))?;
            rewritten += 1;
        }
    }
    Ok(rewritten)
}

/// Wait until the service directory is a new process and takes calls
/// again. init is only asked to restart it, so for a moment the one that
/// has not read the new descriptions is still the one answering.
fn answering_again(was: Option<u32>) -> Result<()> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let now = crate::services::running(DIRECTORY_PROGRAM);
        // Looking the directory up in itself answers nothing, and that it
        // answers at all is the whole question.
        if now.is_some() && now != was && crate::services::reachable() {
            return Ok(());
        }
        if std::time::Instant::now() >= until {
            anyhow::bail!("the service directory did not come back");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
