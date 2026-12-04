//! java.io / java.net / java.nio / regex / SimpleDateFormat / org.json.

use super::rx::{full_match, Rx};
use super::*;
use crate::value::{DigestState, HostState, InflaterState, Obj, SocketState, V};
use hmac::Mac as _;
use sha2::Digest as _;
use x509_parser::prelude::FromDer as _;

fn virtual_system_file(path: &str) -> Option<Vec<u8>> {
    match path {
        "/proc/version" => Some(
            b"Linux version 6.6.0-ovelo (devin@ovelo) (clang version 17.0.0) #1 SMP PREEMPT\n"
                .to_vec(),
        ),
        "/sys/devices/system/cpu/cpu0/cpufreq/stats/time_in_state" => {
            static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            let d = START.get_or_init(std::time::Instant::now).elapsed();
            let centis = 360_000 + d.as_secs() * 100 + u64::from(d.subsec_nanos() / 10_000_000);
            // Android exposes cumulative jiffies per frequency. ovelo has no
            // Android cpufreq device underneath, so expose a deterministic
            // monotonically increasing virtual policy instead of making every
            // cpufreq consumer render as unsupported hardware.
            let weights = [3u64, 5, 8, 12, 16];
            let total: u64 = weights.iter().sum();
            let freqs = [384000u64, 768000, 1_152_000, 1_536_000, 1_920_000];
            let mut out = String::new();
            for (freq, weight) in freqs.iter().zip(weights) {
                out.push_str(&format!("{} {}\n", freq, centis * weight / total));
            }
            Some(out.into_bytes())
        }
        _ => None,
    }
}

pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    Ok(if class.starts_with("Ljava/nio/file/") {
        nio_file_call(vm, class, name, args)?
    } else if desc_is_a(class, "Ljava/io/PrintStream;") || desc_is_a(class, "Ljava/io/PrintWriter;")
    {
        print_call(vm, name, sig, args)
    } else if class == "Ljava/security/MessageDigest;" {
        digest_call(vm, name, args)?
    } else if class == "Ljavax/crypto/Mac;" {
        mac_call(vm, name, args)?
    } else if class == "Ljavax/crypto/spec/SecretKeySpec;" {
        key_spec_call(vm, name, args)?
    } else if class == "Ljava/util/zip/CRC32;" {
        crc32_call(vm, name, args)
    } else if class == "Ljava/util/zip/Inflater;" {
        inflater_call(vm, name, args)?
    } else if class == "Ljava/util/zip/ZipInputStream;" {
        zip_stream_call(vm, name, args)
    } else if class == "Ljava/util/jar/JarFile;" || class == "Ljava/util/zip/ZipFile;" {
        zip_file_call(vm, class, name, args)
    } else if class == "Ljava/util/jar/JarEntry;" || class == "Ljava/util/zip/ZipEntry;" {
        zip_entry_call(vm, name, args)
    } else if class == "Landroid/util/AtomicFile;" {
        atomic_file_call(vm, name, args)?
    } else if class == "Landroid/security/keystore/KeyGenParameterSpec$Builder;"
        || class == "Landroid/security/keystore/KeyGenParameterSpec;"
        || class == "Ljava/security/KeyStore;"
        || class == "Ljava/security/KeyStore$SecretKeyEntry;"
        || class == "Ljavax/crypto/KeyGenerator;"
    {
        keystore_call(vm, class, name, sig, args)?
    } else if class == "Ljavax/crypto/Cipher;"
        || class == "Ljavax/crypto/spec/GCMParameterSpec;"
        || class == "Ljavax/crypto/spec/IvParameterSpec;"
    {
        cipher_call(vm, class, name, args)?
    } else if class == "Ljavax/crypto/SecretKeyFactory;"
        || class == "Ljavax/crypto/spec/PBEKeySpec;"
    {
        pbkdf_call(vm, class, name, args)?
    } else if class == "Ljava/security/CodeSigner;"
        || class == "Ljava/security/Key;"
        || class == "Ljava/security/PublicKey;"
        || class == "Ljava/security/Principal;"
        || class == "Ljava/security/cert/CertPath;"
        || class == "Ljava/security/cert/Certificate;"
        || class == "Ljava/security/cert/X509Certificate;"
    {
        cert_call(vm, class, name, args)
    } else if class == "Ljava/io/RandomAccessFile;" && name == "<init>" {
        let arg = args.get(1).copied().unwrap_or(V::Ref(0));
        if let Some(path) = stream_arg_path(vm, arg) {
            let path = fspath(vm, &path);
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path)
                .ok();
            match file {
                Some(file) => replace_host_state(vm, args[0], class, HostState::File(file)),
                None => {
                    return Err(vm.throw_builtin(
                        "Ljava/io/FileNotFoundException;",
                        "RandomAccessFile open failed",
                    ));
                }
            }
        }
        Some(None)
    } else if class == "Ljava/io/RandomAccessFile;"
        && matches!(
            name,
            "seek" | "getFilePointer" | "length" | "write" | "close" | "getChannel"
        )
    {
        let mut out = None;
        let this = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        let write_bytes: Vec<u8> = if name == "write" {
            if args.len() == 2 && !matches!(args.get(1), Some(V::Ref(_))) {
                vec![i64v(args[1]) as u8]
            } else {
                let arr = match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                let len = args
                    .get(3)
                    .map(|v| i64v(*v).max(0) as usize)
                    .unwrap_or(usize::MAX);
                match vm.heap.get(arr) {
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .skip(off)
                        .take(len)
                        .map(|v| i64v(*v) as u8)
                        .collect(),
                    _ => Vec::new(),
                }
            }
        } else {
            Vec::new()
        };
        if name == "close" {
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                if matches!(state, HostState::File(_)) {
                    *state = HostState::Empty;
                }
            }
            return Ok(Some(None));
        }
        if let Some(Obj::Host {
            state: HostState::File(f),
            ..
        }) = vm.heap.get_mut(this)
        {
            use std::io::{Seek, SeekFrom};
            if name == "getChannel" {
                let state = f
                    .try_clone()
                    .map(HostState::File)
                    .unwrap_or(HostState::Empty);
                return Ok(Some(Some(host(
                    vm,
                    "Ljava/nio/channels/FileChannel;",
                    state,
                ))));
            }
            match name {
                "seek" => {
                    if let Err(e) = f.seek(SeekFrom::Start(
                        i64v(args.get(1).copied().unwrap_or(V::I64(0))).max(0) as u64,
                    )) {
                        return Err(vm.throw_builtin("Ljava/io/IOException;", &e.to_string()));
                    }
                    return Ok(Some(None));
                }
                "write" => {
                    use std::io::Write as _;
                    if let Err(e) = f.write_all(&write_bytes) {
                        return Err(vm.throw_builtin("Ljava/io/IOException;", &e.to_string()));
                    }
                    return Ok(Some(None));
                }
                "close" => return Ok(Some(None)),
                "getFilePointer" => out = Some(V::I64(f.stream_position().unwrap_or(0) as i64)),
                "length" => out = Some(V::I64(f.metadata().map(|m| m.len()).unwrap_or(0) as i64)),
                _ => {}
            }
        }
        Some(out)
    } else if class == "Ljava/nio/channels/AsynchronousFileChannel;" {
        match name {
            "open" => {
                // Async NIO is emulated synchronously, but its filesystem
                // contract must stay exact: opening a missing read channel
                // throws NoSuchFileException so callers use their
                // missing-resource fallback instead of a hollow channel.
                let guest = args
                    .first()
                    .copied()
                    .and_then(|v| path_text(vm, v))
                    .unwrap_or_default();
                let host_path = fspath(vm, &guest);
                if !host_path.is_file() {
                    return Err(vm.throw_builtin("Ljava/nio/file/NoSuchFileException;", &guest));
                }
                Some(Some(host(vm, class, HostState::Path(guest))))
            }
            "size" => {
                let guest = args
                    .first()
                    .copied()
                    .and_then(|v| path_text(vm, v))
                    .unwrap_or_default();
                let n = std::fs::metadata(fspath(vm, &guest))
                    .map(|m| m.len() as i64)
                    .unwrap_or(0);
                Some(Some(V::I64(n)))
            }
            "close" => Some(None),
            _ => None,
        }
    } else if class == "Ljava/nio/channels/FileChannel;" {
        match name {
            "map" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let pos = i64v(args.get(2).copied().unwrap_or(V::I64(0))).max(0) as u64;
                let len = i64v(args.get(3).copied().unwrap_or(V::I64(0))).max(0) as usize;
                let byte_source = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::Bytes(b, off),
                        ..
                    }) => Some((b.clone(), *off)),
                    _ => None,
                };
                let (bytes, _read_len) = if let Some((b, off)) = byte_source {
                    let start = off.saturating_add(pos as usize).min(b.len());
                    let end = start.saturating_add(len).min(b.len());
                    let bytes = b[start..end].to_vec();
                    let n = bytes.len();
                    (bytes, n)
                } else {
                    let mut bytes = vec![0u8; len];
                    let mut read_len = 0usize;
                    if let Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) = vm.heap.get_mut(this)
                    {
                        use std::io::{Read, Seek, SeekFrom};
                        if f.seek(SeekFrom::Start(pos)).is_ok() {
                            read_len = f.read(&mut bytes).unwrap_or(0);
                        }
                    }
                    bytes.truncate(read_len);
                    (bytes, read_len)
                };
                let vals: Vec<V> = bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect();
                let backing = arr(vm, "B", vals);
                let out = host(vm, "Ljava/nio/MappedByteBuffer;", HostState::Slot(backing));
                // JNI consumers (libgdx-freetype) require a genuine
                // direct-memory address for mapped font files. Keep the
                // byte-array slot for Java buffer operations, but mirror
                // the bytes into stable host memory and expose it through
                // the direct-buffer pseudo fields. The mapping intentionally
                // leaks with the VM object lifetime; unmapping is not part
                // of Java's MappedByteBuffer API.
                if let V::Ref(h) = out {
                    if !bytes.is_empty() {
                        let mut owned = bytes.clone().into_boxed_slice();
                        let p = owned.as_mut_ptr();
                        std::mem::forget(owned);
                        pseudo_set(vm, h, P_DATA, V::I64(p as i64));
                        pseudo_set(vm, h, P_FLAGS, V::I64(bytes.len() as i64));
                    }
                }
                Some(Some(out))
            }
            "close" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                    if matches!(state, HostState::File(_)) {
                        *state = HostState::Empty;
                    }
                }
                Some(None)
            }
            "force" => Some(None),
            // Single-process runtime: advisory file locks are always
            // grantable. Returning a live FileLock keeps guarded
            // sections (store initialisation, cache compaction) on
            // their real code path instead of an exception cascade.
            "lock" | "tryLock" => Some(Some(host(
                vm,
                "Ljava/nio/channels/FileLock;",
                HostState::Empty,
            ))),
            "size" | "position" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let pos = match vm.heap.get_mut(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => {
                        if name == "size" {
                            f.metadata().map(|m| m.len()).unwrap_or(0)
                        } else {
                            use std::io::Seek as _;
                            f.stream_position().unwrap_or(0)
                        }
                    }
                    Some(Obj::Host {
                        state: HostState::Bytes(b, off),
                        ..
                    }) => {
                        if name == "size" {
                            b.len() as u64
                        } else {
                            *off as u64
                        }
                    }
                    _ => 0,
                };
                Some(Some(V::I64(pos as i64)))
            }
            _ => None,
        }
    } else if class == "Ljava/nio/channels/FileLock;" {
        match name {
            "release" | "close" => Some(None),
            "isValid" => Some(Some(V::I32(1))),
            "isShared" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class.ends_with("FileOutputStream;") && name == "getFD" {
        // A live descriptor carrier — sync() on it is a durability no-op
        // (host fs writes flush eagerly enough for guest purposes).
        return Ok(Some(Some(host(
            vm,
            "Ljava/io/FileDescriptor;",
            HostState::Empty,
        ))));
    } else if class == "Ljava/io/FileDescriptor;" && matches!(name, "sync" | "valid" | "<init>") {
        return Ok(Some(match name {
            "valid" => Some(V::I32(1)),
            _ => None,
        }));
    } else if class.ends_with("FileOutputStream;") && name == "<init>" {
        let arg = args.get(1).copied().unwrap_or(V::Ref(0));
        let fd_flags = pseudo_get(
            vm,
            match arg {
                V::Ref(h) => h,
                _ => 0,
            },
            P_FLAGS,
        )
        .map(i32v)
        .unwrap_or(0);
        let append = args.get(2).is_some_and(|v| i32v(*v) != 0) || fd_flags & 1 != 0;
        let positional_rw = fd_flags & 2 != 0;
        if let Some(path) = stream_arg_path(vm, arg) {
            let path = fspath(vm, &path);
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(!append && !positional_rw)
                .append(append)
                .open(path)
                .ok();
            if let Some(file) = file {
                replace_host_state(vm, args[0], class, HostState::File(file));
            }
        }
        Some(None)
    } else if class.ends_with("FileInputStream;") && name == "<init>" {
        // Open the real file: arg is a File (Path host), a String, or a
        // FileDescriptor already carrying bytes (`getFD`/ParcelFileDescriptor).
        let arg = args.get(1).copied().unwrap_or(V::Ref(0));
        let fd_bytes = match arg {
            V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Bytes(b, p),
                    ..
                }) => Some(b[*p..].to_vec()),
                _ => None,
            },
            _ => None,
        };
        let bytes = match fd_bytes {
            Some(bytes) => bytes,
            None => {
                if let Some(p) = stream_arg_path(vm, arg) {
                    match virtual_system_file(&p).or_else(|| std::fs::read(fspath(vm, &p)).ok()) {
                        Some(bytes) => bytes,
                        None => {
                            if crate::dbg_flag("OVELO_FILEDBG") {
                                eprintln!("[filedbg] FileInputStream ENOENT path={p:?}");
                            }
                            return Err(vm.throw_builtin(
                                "Ljava/io/FileNotFoundException;",
                                &format!("{p}: open failed: ENOENT"),
                            ));
                        }
                    }
                } else {
                    Vec::new()
                }
            }
        };
        if let Some(V::Ref(this)) = args.first() {
            let (ci, d, fs) = match vm.heap.get(*this) {
                Some(Obj::Host {
                    class_idx,
                    desc,
                    fields,
                    ..
                }) => (*class_idx, desc.clone(), fields.clone()),
                Some(Obj::Instance { class_idx, fields }) => {
                    (*class_idx, class.to_string(), fields.clone())
                }
                _ => (u64::MAX, class.to_string(), Default::default()),
            };
            if let Some(o) = vm.heap.get_mut(*this) {
                *o = Obj::Host {
                    class_idx: ci,
                    desc: d,
                    fields: fs,
                    state: HostState::Bytes(std::rc::Rc::new(bytes), 0),
                };
            }
        }
        Some(None)
    } else if class == "Ljava/io/ObjectOutputStream;" {
        object_output_call(vm, name, args)?
    } else if class == "Ljava/io/ObjectInputStream;" {
        object_input_call(vm, name, args)?
    } else if class == "Ljava/io/ByteArrayInputStream;" && name == "<init>" {
        // ByteArrayInputStream(byte[]) / (byte[], off, len): store the
        // payload so reads serve the real bytes.
        let arg = args.get(1).copied().unwrap_or(V::Ref(0));
        let mut bytes: Vec<u8> = match arg {
            V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Array { data, .. }) => data.iter().map(|v| i32v(*v) as u8).collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        if args.len() > 3 {
            let off = i64v(args[2]).max(0) as usize;
            let len = i64v(args[3]).max(0) as usize;
            bytes = bytes.into_iter().skip(off).take(len).collect();
        }
        if let Some(V::Ref(this)) = args.first() {
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(*this) {
                *state = HostState::Bytes(std::rc::Rc::new(bytes), 0);
            }
        }
        Some(None)
    } else if name == "<init>" && class.ends_with("Reader;") {
        // Char-stream constructors: materialize the source into a
        // `Chars` payload (StringReader/CharArrayReader), eagerly
        // decode a byte-backed stream (InputStreamReader), or keep
        // the wrapped reader in `in` for delegation (wrapper readers
        // like BufferedReader/FilterReader).
        if let Some(V::Ref(this)) = args.first() {
            let this = *this;
            let arg = args.get(1).copied().unwrap_or(V::Ref(0));
            let chars: Option<Vec<u16>> = if class == "Ljava/io/StringReader;" {
                let s = sv(vm, arg).unwrap_or_default();
                if let Some(p) = std::env::var_os("OVELO_DUMP_READER") {
                    use std::io::Write as _;
                    let _ = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&p)
                        .map(|mut f| {
                            let _ = write!(
                                f,
                                "=== StringReader #{} len={} tail={:?}\n{}\n",
                                this,
                                s.chars().count(),
                                s.chars().rev().take(80).collect::<String>(),
                                s
                            );
                        });
                }
                Some(s.encode_utf16().collect())
            } else if class == "Ljava/io/CharArrayReader;" {
                match arg {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Array { data, .. }) => {
                            Some(data.iter().map(|v| i32v(*v) as u16).collect())
                        }
                        _ => Some(Vec::new()),
                    },
                    _ => Some(Vec::new()),
                }
            } else if class == "Lorg/apache/commons/io/input/XmlStreamReader;" {
                stream_arg_path(vm, arg).and_then(|p| {
                    std::fs::read(fspath(vm, &p))
                        .ok()
                        .map(|b| String::from_utf8_lossy(&b).encode_utf16().collect())
                })
            } else if class.ends_with("FileReader;") {
                stream_arg_path(vm, arg).and_then(|p| {
                    std::fs::read(fspath(vm, &p))
                        .ok()
                        .map(|b| String::from_utf8_lossy(&b).encode_utf16().collect())
                })
            } else if class == "Ljava/io/InputStreamReader;" {
                match arg {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Bytes(b, p),
                            ..
                        }) => {
                            let s = String::from_utf8_lossy(&b[*p..]).into_owned();
                            Some(s.encode_utf16().collect())
                        }
                        _ => None,
                    },
                    _ => None,
                }
            } else {
                None
            };
            match chars {
                Some(c) => {
                    let state = HostState::Chars(std::rc::Rc::new(c), 0, 0);
                    let instance = match vm.heap.get(this) {
                        Some(Obj::Instance { class_idx, fields }) => {
                            Some((*class_idx, fields.clone()))
                        }
                        _ => None,
                    };
                    if let Some((class_idx, fields)) = instance {
                        if let Some(o) = vm.heap.get_mut(this) {
                            *o = Obj::Host {
                                class_idx,
                                desc: class.to_string(),
                                fields,
                                state,
                            };
                        }
                    } else if let Some(Obj::Host { state: st, .. }) = vm.heap.get_mut(this) {
                        *st = state;
                    }
                }
                None => {
                    // Wrapper reader: remember the delegate. P_DATA is
                    // authoritative because JDK-private `in` fields are
                    // commonly absent from the app's dex field table.
                    pseudo_set(vm, this, P_DATA, arg);
                    for owner in ["Ljava/io/FilterReader;", "Ljava/io/Reader;"] {
                        field_set(vm, this, owner, "in", arg);
                    }
                }
            }
        }
        Some(None)
    } else if class.contains("ByteArrayOutputStream") && name == "<init>" {
        // The output side of the Bytes payload: writes append. Dex
        // subclasses (libgdx's optimized stream) also read the protected
        // JDK buf/count fields directly, so keep real field state beside
        // the host byte accumulator.
        if let Some(V::Ref(this)) = args.first() {
            let runtime_desc = class_of(vm, args[0]);
            replace_host_state(
                vm,
                args[0],
                class,
                HostState::Bytes(std::rc::Rc::new(Vec::new()), 0),
            );
            let cap = args.get(1).map(|v| i64v(*v).max(0) as usize).unwrap_or(32);
            let buf = arr(vm, "B", vec![V::I32(0); cap]);
            if let V::Ref(buf) = buf {
                pseudo_set(vm, *this, P_DATA, V::Ref(buf));
                for owner in ["Ljava/io/ByteArrayOutputStream;", runtime_desc.as_str()] {
                    field_set(vm, *this, owner, "buf", V::Ref(buf));
                    field_set(vm, *this, owner, "count", V::I32(0));
                }
            }
        }
        Some(None)
    } else if desc_is_a(class, "Ljava/io/FilterInputStream;") && name == "<init>" {
        // Guest subclasses read the wrapped stream straight out of the
        // `in` field — the java ctor would have stored it.
        if let Some(V::Ref(this)) = args.first() {
            let wrapped = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, *this, P_DATA, wrapped);
            field_set(vm, *this, "Ljava/io/FilterInputStream;", "in", wrapped);
        }
        Some(None)
    } else if desc_is_a(class, "Ljava/io/FilterOutputStream;") && name == "<init>" {
        // BufferedOutputStream/DataOutputStream wrap the real sink in
        // FilterOutputStream.out. Preserve it both as a pseudo link for
        // host forwarding and as the JDK field for guest subclasses.
        if let Some(V::Ref(this)) = args.first() {
            let wrapped = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, *this, P_DATA, wrapped);
            field_set(vm, *this, "Ljava/io/FilterOutputStream;", "out", wrapped);
        }
        Some(None)
    } else if (class.ends_with("FileInputStream;") || class.ends_with("FileOutputStream;"))
        && name == "getChannel"
    {
        let state = match args.first().copied() {
            Some(V::Ref(h)) => match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Bytes(b, p),
                    ..
                }) => HostState::Bytes(b.clone(), *p),
                Some(Obj::Host {
                    state: HostState::File(f),
                    ..
                }) => f
                    .try_clone()
                    .map(HostState::File)
                    .unwrap_or(HostState::Empty),
                _ => HostState::Empty,
            },
            _ => HostState::Empty,
        };
        return Ok(Some(Some(host(
            vm,
            "Ljava/nio/channels/FileChannel;",
            state,
        ))));
    } else if class.ends_with("FileInputStream;") && name == "getFD" {
        // The descriptor keeps the byte payload so decodeFileDescriptor
        // can read it without a second open.
        let (bytes, pos) = match args.first() {
            Some(V::Ref(h)) => match vm.heap.get(*h) {
                Some(Obj::Host {
                    state: HostState::Bytes(b, p),
                    ..
                }) => (b.clone(), *p),
                _ => (std::rc::Rc::new(vec![]), 0),
            },
            _ => (std::rc::Rc::new(vec![]), 0),
        };
        Some(Some(host(
            vm,
            "Ljava/io/FileDescriptor;",
            HostState::Bytes(bytes, pos),
        )))
    } else if desc_is_a(class, "Ljava/io/InputStream;")
        || class.ends_with("InputStream;")
        || class.ends_with("Reader;")
        || class.ends_with("OutputStream;")
        || class.ends_with("Writer;")
    {
        stream_call(vm, name, args)?
    } else if class == "Ljava/io/File;" {
        file_call(vm, name, args)
    } else if class == "Ljava/util/regex/Pattern;" {
        pattern_call(vm, name, args)
    } else if class == "Ljava/util/regex/Matcher;" {
        matcher_call(vm, name, args)?
    } else if desc_is_a(class, "Ljava/text/SimpleDateFormat;")
        || desc_is_a(class, "Ljava/text/DateFormat;")
        || class == "Ljava/text/NumberFormat;"
        || class == "Ljava/text/DecimalFormat;"
        || class == "Ljava/text/DecimalFormatSymbols;"
    {
        format_call(vm, class, name, args)
    } else if class == "Lorg/json/JSONObject;" {
        json_obj(vm, name, sig, args)?
    } else if class == "Lorg/json/JSONArray;" {
        json_arr(vm, name, args)
    } else if class == "Ljavax/net/ssl/TrustManagerFactory;" {
        match name {
            // OkHttp's Platform requires exactly one default trust
            // manager — answer a single X509TrustManager placeholder.
            "getTrustManagers" => {
                let tm = host(vm, "Ljavax/net/ssl/X509TrustManager;", HostState::Empty);
                Some(Some(arr(vm, "Ljavax/net/ssl/TrustManager;", vec![tm])))
            }
            "getDefaultAlgorithm" => Some(Some(jstr(vm, "PKIX"))),
            _ => Some(Some(stub_ret(vm, sig))),
        }
    } else if class == "Ljavax/net/ssl/X509TrustManager;"
        || class == "Ljavax/net/ssl/TrustManager;"
        || class == "Ljavax/net/ssl/SSLContext;"
        || class == "Ljavax/net/ssl/SSLSession;"
    {
        match name {
            "getCipherSuite" if class == "Ljavax/net/ssl/SSLSession;" => {
                let v = args.first().copied().and_then(|v| match v {
                    V::Ref(h) => pseudo_get(vm, h, P_SESSION_CIPHER),
                    _ => None,
                });
                Some(Some(
                    v.unwrap_or_else(|| jstr(vm, "TLS_AES_128_GCM_SHA256")),
                ))
            }
            "getProtocol" if class == "Ljavax/net/ssl/SSLSession;" => {
                let v = args.first().copied().and_then(|v| match v {
                    V::Ref(h) => pseudo_get(vm, h, P_SESSION_PROTOCOL),
                    _ => None,
                });
                Some(Some(v.unwrap_or_else(|| jstr(vm, "TLSv1.3"))))
            }
            "getPeerCertificates" if class == "Ljavax/net/ssl/SSLSession;" => {
                let certs = args
                    .first()
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, h, P_SESSION_PEER_CERTS),
                        _ => None,
                    })
                    .unwrap_or_else(|| arr(vm, "Ljava/security/cert/Certificate;", vec![]));
                Some(Some(certs))
            }
            "getLocalCertificates" if class == "Ljavax/net/ssl/SSLSession;" => {
                Some(Some(arr(vm, "Ljava/security/cert/Certificate;", vec![])))
            }
            "getAcceptedIssuers" => Some(Some(arr(
                vm,
                "Ljava/security/cert/X509Certificate;",
                vec![],
            ))),
            "init" | "checkClientTrusted" | "checkServerTrusted" => Some(None),
            "getSocketFactory" | "getDefault" => Some(Some(host(
                vm,
                "Ljavax/net/ssl/SSLSocketFactory;",
                HostState::Empty,
            ))),
            "getInstance" => Some(Some(host(vm, class, HostState::Empty))),
            _ => Some(Some(stub_ret(vm, sig))),
        }
    } else if class == "Ljava/net/URLEncoder;" || class == "Ljava/net/URLDecoder;" {
        url_codec(vm, name, args)
    } else if class == "Ljava/net/IDN;" {
        match name {
            // IDN.toASCII: ASCII input passes through unchanged; the
            // punycode path only matters for non-ASCII domains.
            "toASCII" | "toUnicode" => Some(args.first().copied().unwrap_or(V::Ref(0))),
            _ => return Ok(None),
        }
        .map(Some)
    } else if class == "Ljava/net/URL;" || class == "Ljava/net/URI;" {
        url_call(vm, name, args)?
    } else if class == "Ljava/net/InetAddress;" {
        inet_address_call(vm, name, args)
    } else if class == "Ljava/net/InetSocketAddress;" {
        inet_socket_address_call(vm, name, args)
    } else if class == "Ljava/net/ServerSocket;" {
        server_socket_call(vm, name, args)?
    } else if class == "Ljava/net/Socket;" || class == "Ljavax/net/ssl/SSLSocket;" {
        socket_call(vm, class, name, args)?
    } else if class == "Ljavax/net/SocketFactory;" || class == "Ljavax/net/ssl/SSLSocketFactory;" {
        socket_factory_call(vm, class, name, sig, args)?
    } else if class == "Ljava/net/ProxySelector;" {
        match name {
            "getDefault" | "<init>" => {
                if name == "getDefault" {
                    Some(Some(host(vm, class, HostState::Empty)))
                } else {
                    Some(None)
                }
            }
            "select" => {
                let proxy = host(vm, "Ljava/net/Proxy;", HostState::Empty);
                if let V::Ref(ph) = proxy {
                    let ty = lang::enum_const(vm, "Ljava/net/Proxy$Type;", "DIRECT");
                    pseudo_set(vm, ph, u32::MAX - 917, ty);
                }
                Some(Some(host(
                    vm,
                    "Ljava/util/ArrayList;",
                    HostState::List(vec![proxy]),
                )))
            }
            "connectFailed" => Some(None),
            _ => return Ok(None),
        }
    } else if class == "Ljava/net/Proxy;" {
        const P_PROXY_TYPE: u32 = u32::MAX - 917;
        const P_PROXY_ADDR: u32 = u32::MAX - 918;
        match name {
            "<init>" => {
                if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                    let ty = args
                        .get(1)
                        .copied()
                        .unwrap_or_else(|| lang::enum_const(vm, "Ljava/net/Proxy$Type;", "DIRECT"));
                    pseudo_set(vm, this, P_PROXY_TYPE, ty);
                    if let Some(&addr) = args.get(2) {
                        pseudo_set(vm, this, P_PROXY_ADDR, addr);
                    }
                }
                Some(None)
            }
            "type" => {
                let ty = match args.first() {
                    Some(V::Ref(h)) => pseudo_get(vm, *h, P_PROXY_ADDR)
                        .map(|_| {
                            pseudo_get(vm, *h, P_PROXY_TYPE).unwrap_or_else(|| {
                                lang::enum_const(vm, "Ljava/net/Proxy$Type;", "HTTP")
                            })
                        })
                        .unwrap_or_else(|| lang::enum_const(vm, "Ljava/net/Proxy$Type;", "DIRECT")),
                    _ => lang::enum_const(vm, "Ljava/net/Proxy$Type;", "DIRECT"),
                };
                Some(Some(ty))
            }
            "address" => {
                let addr = match args.first() {
                    Some(V::Ref(h)) => pseudo_get(vm, *h, P_PROXY_ADDR).unwrap_or(V::Ref(0)),
                    _ => V::Ref(0),
                };
                Some(Some(addr))
            }
            "toString" => {
                let direct = match args.first() {
                    Some(V::Ref(h)) => pseudo_get(vm, *h, P_PROXY_ADDR).is_none(),
                    _ => true,
                };
                Some(Some(if direct {
                    jstr(vm, "DIRECT")
                } else {
                    jstr(vm, "PROXY")
                }))
            }
            _ => return Ok(None),
        }
    } else if class == "Ljava/net/URLConnection;" || desc_is_a(class, "Ljava/net/URLConnection;") {
        match name {
            "connect" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                ensure_urlconn_response(vm, this);
                Some(None)
            }
            "disconnect"
            | "setDoInput"
            | "setConnectTimeout"
            | "setReadTimeout"
            | "setChunkedStreamingMode"
            | "setFixedLengthStreamingMode"
            | "setInstanceFollowRedirects" => Some(None),
            "setRequestProperty" | "addRequestProperty" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let key = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let value = sv(vm, args.get(2).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                if !key.is_empty() {
                    urlconn_set_request_property(
                        vm,
                        this,
                        &key,
                        &value,
                        name == "addRequestProperty",
                    );
                }
                Some(None)
            }
            "setDoOutput" => {
                if let Some(V::Ref(this)) = args.first() {
                    pseudo_set(
                        vm,
                        *this,
                        P_URLCONN_DOOUTPUT,
                        V::I32(i32v(args.get(1).copied().unwrap_or(V::I32(0)))),
                    );
                }
                Some(None)
            }
            "getDoOutput" => {
                let out = match args.first() {
                    Some(V::Ref(h)) => pseudo_get(vm, *h, P_URLCONN_DOOUTPUT).unwrap_or(V::I32(1)),
                    _ => V::I32(1),
                };
                Some(Some(out))
            }
            "setRequestMethod" => {
                if let Some(V::Ref(this)) = args.first() {
                    let method = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                        .unwrap_or_else(|| "GET".into())
                        .to_ascii_uppercase();
                    let mv = jstr(vm, &method);
                    pseudo_set(vm, *this, P_URLCONN_METHOD, mv);
                }
                Some(None)
            }
            "getRequestMethod" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let method = urlconn_method(vm, this);
                Some(Some(jstr(vm, &method)))
            }
            "getResponseCode" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                ensure_urlconn_response(vm, this);
                Some(Some(
                    pseudo_get(vm, this, P_URLCONN_CODE).unwrap_or(V::I32(0)),
                ))
            }
            "getResponseMessage" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                ensure_urlconn_response(vm, this);
                Some(Some(
                    pseudo_get(vm, this, P_URLCONN_MESSAGE).unwrap_or(V::Ref(0)),
                ))
            }
            "getContentType" | "getContentEncoding" | "getHeaderField" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let header_name = if name == "getHeaderField" {
                    sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default()
                } else if name == "getContentType" {
                    "content-type".into()
                } else {
                    "content-encoding".into()
                };
                let values = urlconn_header_values(vm, this, &header_name);
                Some(Some(match values.first() {
                    Some(v) => jstr(vm, v),
                    None => V::Ref(0),
                }))
            }
            "getRequestProperty" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let key = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let value = urlconn_request_headers(vm, this)
                    .into_iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(&key))
                    .map(|(_, v)| v);
                Some(Some(match value {
                    Some(v) => jstr(vm, &v),
                    None => V::Ref(0),
                }))
            }
            "getURL" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let url = urlconn_url(vm, this);
                Some(Some(host(vm, "Ljava/net/URL;", HostState::StrBuf(url))))
            }
            "getContentLength" | "getContentLengthLong" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let values = urlconn_header_values(vm, this, "content-length");
                let n = values
                    .first()
                    .and_then(|v| v.parse::<i64>().ok())
                    .unwrap_or(-1);
                Some(Some(if name.ends_with("Long") {
                    V::I64(n)
                } else {
                    V::I32(n as i32)
                }))
            }
            "getDate" | "getExpiration" | "getLastModified" => Some(Some(V::I64(0))),
            "getHeaderFieldInt" | "getHeaderFieldLong" => Some(Some(V::I64(0))),
            "getInputStream" | "getErrorStream" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                ensure_urlconn_response(vm, this);
                let stream = pseudo_get(vm, this, P_URLCONN_STREAM).unwrap_or_else(|| {
                    let url = urlconn_url(vm, this);
                    url_input_stream(vm, &url)
                });
                Some(Some(stream))
            }
            "getOutputStream" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let stream = match pseudo_get(vm, this, P_URLCONN_OUTPUT) {
                    Some(v @ V::Ref(h)) if h != 0 => v,
                    _ => {
                        let stream = host(
                            vm,
                            "Ljava/io/ByteArrayOutputStream;",
                            HostState::Bytes(std::rc::Rc::new(Vec::new()), 0),
                        );
                        pseudo_set(vm, this, P_URLCONN_OUTPUT, stream);
                        stream
                    }
                };
                Some(Some(stream))
            }
            "getHeaderFields" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                ensure_urlconn_response(vm, this);
                Some(Some(
                    pseudo_get(vm, this, P_URLCONN_HEADERS).unwrap_or(V::Ref(0)),
                ))
            }
            _ => None,
        }
    } else if desc_is_a(class, "Ljava/nio/charset/Charset;")
        || class == "Ljava/nio/charset/StandardCharsets;"
        || class == "Ljava/nio/charset/CharsetDecoder;"
        || class == "Ljava/nio/charset/CharsetEncoder;"
        || class == "Ljava/nio/charset/CoderResult;"
        || class == "Ljava/nio/charset/CodingErrorAction;"
    {
        charset_call(vm, class, name, args)
    } else if desc_is_a(class, "Ljava/nio/Buffer;") || class.starts_with("Ljava/nio/") {
        nio_call(vm, class, name, args)
    } else if class == "Ljava/util/Base64;"
        || class == "Ljava/util/Base64$Encoder;"
        || class == "Ljava/util/Base64$Decoder;"
        || class == "Landroid/util/Base64;"
    {
        base64_call(vm, name, args)
    } else if class == "Ljava/util/Formatter;"
        || class == "Ljava/util/Scanner;"
        || class == "Ljava/util/Locale;"
        || class == "Ljava/text/MessageFormat;"
        || class.starts_with("Ljava/text/")
    {
        misc_fmt(vm, class, name, args)
    } else {
        return Ok(None);
    })
}

const P_URLCONN_DONE: u32 = u32::MAX - 1010;
const P_URLCONN_CODE: u32 = u32::MAX - 1011;
const P_URLCONN_MESSAGE: u32 = u32::MAX - 1012;
const P_URLCONN_STREAM: u32 = u32::MAX - 1013;
const P_URLCONN_HEADERS: u32 = u32::MAX - 1014;
const P_URLCONN_METHOD: u32 = u32::MAX - 1015;
const P_URLCONN_PROPS: u32 = u32::MAX - 1016;
const P_URLCONN_OUTPUT: u32 = u32::MAX - 1017;
const P_URLCONN_DOOUTPUT: u32 = u32::MAX - 1018;

fn urlconn_url(vm: &Vm, h: u32) -> String {
    match vm.heap().get(h) {
        Some(Obj::Host {
            state: HostState::StrBuf(url),
            ..
        }) => url.clone(),
        _ => String::new(),
    }
}

fn urlconn_method(vm: &Vm, h: u32) -> String {
    pseudo_get(vm, h, P_URLCONN_METHOD)
        .and_then(|v| sv(vm, v))
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "GET".into())
}

fn urlconn_request_headers(vm: &mut Vm, h: u32) -> Vec<(String, String)> {
    let Some(V::Ref(map)) = pseudo_get(vm, h, P_URLCONN_PROPS) else {
        return Vec::new();
    };
    let entries = match vm.heap().get(map) {
        Some(Obj::Host {
            state: HostState::Map(entries),
            ..
        }) => entries.clone(),
        _ => Vec::new(),
    };
    entries
        .into_iter()
        .filter_map(|(k, v)| Some((sv(vm, k)?, sv(vm, v)?)))
        .collect()
}

fn urlconn_set_request_property(vm: &mut Vm, h: u32, key: &str, value: &str, add: bool) {
    let map_h = match pseudo_get(vm, h, P_URLCONN_PROPS) {
        Some(V::Ref(map)) if map != 0 => map,
        _ => {
            let map = host(vm, "Ljava/util/LinkedHashMap;", HostState::Map(vec![]));
            if let V::Ref(map_h) = map {
                pseudo_set(vm, h, P_URLCONN_PROPS, map);
                map_h
            } else {
                return;
            }
        }
    };
    let mut entries = match vm.heap().get(map_h) {
        Some(Obj::Host {
            state: HostState::Map(entries),
            ..
        }) => entries.clone(),
        _ => Vec::new(),
    };
    if !add {
        entries.retain(|(k, _)| {
            sv(vm, *k)
                .map(|existing| !existing.eq_ignore_ascii_case(key))
                .unwrap_or(true)
        });
    }
    let key_v = jstr(vm, key);
    let value_v = jstr(vm, value);
    entries.push((key_v, value_v));
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(map_h) {
        *state = HostState::Map(entries);
    }
}

fn urlconn_request_body(vm: &Vm, h: u32) -> Vec<u8> {
    let Some(V::Ref(out)) = pseudo_get(vm, h, P_URLCONN_OUTPUT) else {
        return Vec::new();
    };
    match vm.heap().get(out) {
        Some(Obj::Host {
            state: HostState::Bytes(bytes, _),
            ..
        }) => bytes.as_ref().clone(),
        _ => Vec::new(),
    }
}

fn ensure_urlconn_response(vm: &mut Vm, h: u32) {
    if pseudo_get(vm, h, P_URLCONN_DONE).is_some() {
        return;
    }
    pseudo_set(vm, h, P_URLCONN_DONE, V::I32(1));
    let url = urlconn_url(vm, h);
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        pseudo_set(vm, h, P_URLCONN_CODE, V::I32(0));
        return;
    }
    let method = urlconn_method(vm, h);
    let mut headers = urlconn_request_headers(vm, h);
    if !headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("accept"))
    {
        headers.push(("Accept".into(), "*/*".into()));
    }
    let body = urlconn_request_body(vm, h);
    let result = super::http::blocking_request_full(&method, &url, headers, body);
    let (code, message, headers, body) = match result {
        Ok(resp) => (resp.code as i32, resp.message, resp.headers, resp.body),
        Err(_) => (0, String::new(), Vec::new(), Vec::new()),
    };
    pseudo_set(vm, h, P_URLCONN_CODE, V::I32(code));
    let message_v = jstr(vm, &message);
    pseudo_set(vm, h, P_URLCONN_MESSAGE, message_v);
    let stream = host(
        vm,
        "Ljava/io/ByteArrayInputStream;",
        HostState::Bytes(std::rc::Rc::new(body), 0),
    );
    pseudo_set(vm, h, P_URLCONN_STREAM, stream);
    let mut entries = Vec::new();
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    for (k, v) in headers {
        if let Some((_, vals)) = grouped
            .iter_mut()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(&k))
        {
            vals.push(v);
        } else {
            grouped.push((k, vec![v]));
        }
    }
    for (k, vals) in grouped {
        let key = jstr(vm, &k);
        let vals = vals.iter().map(|v| jstr(vm, v)).collect();
        let list = host(vm, "Ljava/util/ArrayList;", HostState::List(vals));
        entries.push((key, list));
    }
    let map = host(vm, "Ljava/util/LinkedHashMap;", HostState::Map(entries));
    pseudo_set(vm, h, P_URLCONN_HEADERS, map);
}

fn urlconn_header_values(vm: &mut Vm, h: u32, name: &str) -> Vec<String> {
    ensure_urlconn_response(vm, h);
    let Some(V::Ref(map)) = pseudo_get(vm, h, P_URLCONN_HEADERS) else {
        return Vec::new();
    };
    let entries = match vm.heap().get(map) {
        Some(Obj::Host {
            state: HostState::Map(entries),
            ..
        }) => entries.clone(),
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for (k, v) in entries {
        let key = sv(vm, k).unwrap_or_default();
        if !key.eq_ignore_ascii_case(name) {
            continue;
        }
        if let V::Ref(list) = v {
            if let Some(Obj::Host {
                state: HostState::List(vals),
                ..
            }) = vm.heap().get(list)
            {
                out.extend(vals.iter().filter_map(|v| sv(vm, *v)));
            }
        }
    }
    out
}

fn url_input_stream(vm: &mut Vm, url: &str) -> V {
    if url.starts_with("http://") || url.starts_with("https://") {
        match super::http::blocking_get(url) {
            Ok((code, bytes)) if (200..300).contains(&code) => {
                if crate::dbg_flag("URLDBG") {
                    eprintln!("[url] GET {url} -> {code} {} bytes", bytes.len());
                }
                return host(
                    vm,
                    "Ljava/io/ByteArrayInputStream;",
                    HostState::Bytes(std::rc::Rc::new(bytes), 0),
                );
            }
            Ok((code, _)) => {
                if crate::dbg_flag("URLDBG") {
                    eprintln!("[url] GET {url} -> HTTP {code}");
                }
            }
            Err(e) => {
                if crate::dbg_flag("URLDBG") {
                    eprintln!("[url] GET {url} -> {e}");
                }
            }
        }
        return host(vm, "Ljava/io/InputStream;", HostState::Empty);
    }
    let path = url.strip_prefix("file:").unwrap_or(url);
    match std::fs::read(path) {
        Ok(bytes) => host(
            vm,
            "Ljava/io/ByteArrayInputStream;",
            HostState::Bytes(std::rc::Rc::new(bytes), 0),
        ),
        Err(_) => host(vm, "Ljava/io/InputStream;", HostState::Empty),
    }
}

// ---------------------------------------------------------------------
// PrintStream / PrintWriter — mirror to stderr

fn print_call(vm: &mut Vm, name: &str, _sig: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "print" | "println" => {
            let mut t = if args.len() > 1 {
                v_to_s(vm, args[1])
            } else {
                String::new()
            };
            if name == "println" {
                t.push('\n');
            }
            // Forward into the wrapped writer's buffer when there is
            // one; a non-buffered sink (e.g. PrintWriter(System.out))
            // mirrors to stderr instead of dropping the text.
            if !push_strbuf(vm, h_of(args[0]), &t) {
                eprint!("{t}");
            }
            Some(None)
        }
        "printf" | "format" => {
            let fmt = if args.len() > 2 {
                sv(vm, args[2]).unwrap_or_default()
            } else {
                sv(vm, args[1]).unwrap_or_default()
            };
            let flat: Vec<V> = args
                .iter()
                .skip(if args.len() > 2 { 3 } else { 2 })
                .copied()
                .collect();
            eprint!("{}", simple_format(vm, &fmt, &flat));
            Some(Some(args[0]))
        }
        "write" | "append" => {
            // PrintWriter(Writer) forwards — the wrapped writer is under
            // P_DATA so prints land in its buffer.
            if let Some(&a1) = args.get(1) {
                let t = writer_text(
                    vm,
                    a1,
                    args.get(2).copied(),
                    args.get(3).copied(),
                    name == "write",
                );
                if !push_strbuf(vm, h_of(args[0]), &t) {
                    eprint!("{t}");
                }
            }
            if name == "append" {
                Some(Some(args[0]))
            } else {
                Some(None)
            }
        }
        "flush" | "close" | "checkError" => {
            if name == "checkError" {
                Some(Some(V::I32(0)))
            } else {
                Some(None)
            }
        }
        "<init>" => {
            if let Some(&V::Ref(w)) = args.get(1) {
                pseudo_set(vm, h_of(args[0]), P_DATA, V::Ref(w));
            }
            Some(None)
        }
        _ => None,
    }
}

/// Follow the P_DATA chain of wrapper writers (PrintWriter,
/// BufferedWriter, OutputStreamWriter) to the innermost target.
fn wrapped_writer(vm: &mut Vm, this: u32) -> Option<u32> {
    let mut h = this;
    for _ in 0..4 {
        match pseudo_get(vm, h, P_DATA) {
            Some(V::Ref(n)) if n != h => h = n,
            _ => break,
        }
    }
    if h != this {
        Some(h)
    } else {
        None
    }
}

fn h_of(v: V) -> u32 {
    match v {
        V::Ref(h) => h,
        _ => 0,
    }
}

/// Append `t` to the innermost wrapped writer's StrBuf — returns false
/// when the chain ends somewhere that cannot hold text.
fn push_strbuf(vm: &mut Vm, this: u32, t: &str) -> bool {
    let Some(w) = wrapped_writer(vm, this) else {
        return false;
    };
    match vm.heap.get_mut(w) {
        Some(Obj::Host {
            state: HostState::StrBuf(b),
            ..
        }) => {
            b.push_str(t);
            true
        }
        _ => false,
    }
}

/// The text a writer's `write`/`append` argument denotes: an int is a
/// single UTF-16 unit, a char[] is decoded as UTF-16 (surrogate pairs
/// survive), anything else is its CharSequence view. `lo_v`/`hi_v` are
/// the optional (off,len) bounds of `write` or the (start,end) bounds
/// of `append` — `len_mode` picks which.
fn writer_text(vm: &mut Vm, v: V, lo_v: Option<V>, hi_v: Option<V>, len_mode: bool) -> String {
    match v {
        V::I32(c) => char::from_u32(c as u32)
            .map(|c| c.to_string())
            .unwrap_or_default(),
        V::Ref(ah) if matches!(vm.heap.get(ah), Some(Obj::Array { .. })) => {
            let Some(Obj::Array { data, .. }) = vm.heap.get(ah) else {
                return String::new();
            };
            let lo = lo_v
                .map(|v| i64v(v).max(0) as usize)
                .unwrap_or(0)
                .min(data.len());
            let hi = if len_mode {
                hi_v.map(|v| lo + i64v(v).max(0) as usize)
            } else {
                hi_v.map(|v| i64v(v).max(0) as usize)
            }
            .unwrap_or(data.len())
            .min(data.len());
            let units: Vec<u16> = data[lo..hi.max(lo)]
                .iter()
                .map(|v| i64v(*v) as u16)
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => {
            let t = v_to_s(vm, v);
            let n = t.chars().count();
            let lo = lo_v.map(|v| i64v(v).max(0) as usize).unwrap_or(0).min(n);
            let hi = if len_mode {
                hi_v.map(|v| lo + i64v(v).max(0) as usize)
            } else {
                hi_v.map(|v| i64v(v).max(0) as usize)
            }
            .unwrap_or(n)
            .min(n);
            if lo == 0 && hi == n {
                t
            } else {
                t.chars().skip(lo).take(hi.max(lo) - lo).collect()
            }
        }
    }
}

const OVELO_SER_MAGIC: &[u8; 8] = b"OVLSER1\0";

fn object_output_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first().copied() {
        Some(V::Ref(h)) => h,
        _ => 0,
    };
    Ok(Some(match name {
        "<init>" => {
            pseudo_set(vm, this, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
            None
        }
        "writeObject" => {
            let obj = args.get(1).copied().unwrap_or(V::Ref(0));
            let h = match obj {
                V::Ref(h) => h,
                _ => 0,
            };
            let mut bytes = OVELO_SER_MAGIC.to_vec();
            bytes.extend_from_slice(&h.to_le_bytes());
            let arr_v = byte_arr(vm, &bytes);
            if let Some(sink) = pseudo_get(vm, this, P_DATA) {
                let write_args = [sink, arr_v, V::I32(0), V::I32(bytes.len() as i32)];
                let _ = stream_call(vm, "write", &write_args)?;
            }
            None
        }
        "flush" | "close" => {
            if let Some(sink) = pseudo_get(vm, this, P_DATA) {
                let close_args = [sink];
                let _ = stream_call(vm, name, &close_args)?;
            }
            None
        }
        _ => return Ok(None),
    }))
}

fn object_input_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first().copied() {
        Some(V::Ref(h)) => h,
        _ => 0,
    };
    Ok(Some(match name {
        "<init>" => {
            pseudo_set(vm, this, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
            None
        }
        "readObject" => {
            let source = pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0));
            let bytes = match source {
                V::Ref(sh) => match vm.heap.get(sh) {
                    Some(Obj::Host {
                        state: HostState::Bytes(b, p),
                        ..
                    }) => b[*p..].to_vec(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            if bytes.len() >= 12 && bytes[..8] == OVELO_SER_MAGIC[..] {
                let h = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
                Some(shallow_clone_object(vm, h))
            } else {
                Some(V::Ref(0))
            }
        }
        "close" => None,
        _ => return Ok(None),
    }))
}

/// Serialization-roundtrip object copy used by ObjectInputStream above.
/// Copying the instance field map gives the deep-clone callers the
/// object identity and assignability they need while immutable leaves
/// (strings, UUID placeholders) can safely stay shared.
fn shallow_clone_object(vm: &mut Vm, h: u32) -> V {
    let cloned = match vm.heap.get(h) {
        Some(Obj::Instance { class_idx, fields }) => Some((*class_idx, fields.clone())),
        _ => None,
    };
    if let Some((class_idx, fields)) = cloned {
        return V::Ref(vm.heap.alloc(Obj::Instance { class_idx, fields }));
    }
    V::Ref(h)
}

/// android.util.AtomicFile. Aegis uses this for vault persistence; the
/// compatibility implementation writes the base file directly (no backup
/// rename dance), which preserves the API contract apps rely on.
fn atomic_file_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first().copied() {
        Some(V::Ref(h)) => h,
        _ => 0,
    };
    let path_of = |vm: &Vm| -> String {
        match vm.heap.get(this) {
            Some(Obj::Host {
                state: HostState::Path(p),
                ..
            }) => p.clone(),
            _ => pseudo_get(vm, this, P_DATA)
                .and_then(|v| stream_arg_path(vm, v))
                .unwrap_or_default(),
        }
    };
    Ok(Some(match name {
        "<init>" => {
            let file = args.get(1).copied().unwrap_or(V::Ref(0));
            if let Some(path) = stream_arg_path(vm, file) {
                replace_host_state(
                    vm,
                    args[0],
                    "Landroid/util/AtomicFile;",
                    HostState::Path(path),
                );
                pseudo_set(vm, this, P_DATA, file);
            }
            None
        }
        "getBaseFile" => Some(pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0))),
        "startWrite" => {
            let guest = path_of(vm);
            let path = fspath(vm, &guest);
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            // Preserve the last complete file until the replacement is
            // finished. AtomicFile's contract is exactly this recovery
            // dance; truncating in place would lose the vault on error.
            let bak = fspath(vm, &format!("{guest}.bak"));
            if path.exists() {
                let _ = std::fs::remove_file(&bak);
                if std::fs::rename(&path, &bak).is_err() {
                    return Err(vm.throw_builtin(
                        "Ljava/io/IOException;",
                        "AtomicFile backup rename failed",
                    ));
                }
            }
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(path)
                .ok();
            let Some(file) = file else {
                return Err(
                    vm.throw_builtin("Ljava/io/IOException;", "AtomicFile startWrite failed")
                );
            };
            Some(host(
                vm,
                "Ljava/io/FileOutputStream;",
                HostState::File(file),
            ))
        }
        "finishWrite" => {
            if let Some(V::Ref(h)) = args.get(1).copied() {
                let close_args = [V::Ref(h)];
                let _ = stream_call(vm, "close", &close_args)?;
            }
            let guest = path_of(vm);
            let _ = std::fs::remove_file(fspath(vm, &format!("{guest}.bak")));
            None
        }
        "failWrite" => {
            if let Some(V::Ref(h)) = args.get(1).copied() {
                let close_args = [V::Ref(h)];
                let _ = stream_call(vm, "close", &close_args)?;
            }
            let guest = path_of(vm);
            let path = fspath(vm, &guest);
            let bak = fspath(vm, &format!("{guest}.bak"));
            let _ = std::fs::remove_file(&path);
            if bak.exists() {
                let _ = std::fs::rename(&bak, &path);
            }
            None
        }
        "openRead" => {
            let guest = path_of(vm);
            match std::fs::File::open(fspath(vm, &guest)) {
                Ok(file) => Some(host(vm, "Ljava/io/FileInputStream;", HostState::File(file))),
                Err(_) => {
                    return Err(vm.throw_builtin(
                        "Ljava/io/FileNotFoundException;",
                        "AtomicFile base file not found",
                    ));
                }
            }
        }
        "readFully" => {
            let guest = path_of(vm);
            let bytes = std::fs::read(fspath(vm, &guest)).unwrap_or_default();
            Some(byte_arr(vm, &bytes))
        }
        "delete" => {
            let guest = path_of(vm);
            let _ = std::fs::remove_file(fspath(vm, &guest));
            let _ = std::fs::remove_file(fspath(vm, &format!("{guest}.bak")));
            None
        }
        _ => return Ok(None),
    }))
}

fn stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    let first_array_len = match args.get(1) {
        Some(&V::Ref(h)) => match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => Some(data.len()),
            _ => None,
        },
        _ => None,
    };
    // DataOutputStream/DataInputStream binary primitives — big-endian
    // per the java.io spec. These appear on every database/parcel
    // decode path; typed stubs returning zero silently corrupt any
    // file parsed through them (the chompass food database load died
    // here). Structurally keyed on the FilterStream wrapper link rather
    // than exact class names.
    let inner_stream = match pseudo_get(vm, this, P_DATA) {
        Some(V::Ref(h)) if h != 0 && h != this => Some(h),
        _ => None,
    };
    if let Some(inner) = inner_stream {
        let write_be = |vm: &mut Vm, bytes: &[u8]| {
            let arr = vm.alloc_array("byte", bytes.iter().map(|b| V::I32(*b as i32)).collect());
            let _ = stream_call(
                vm,
                "write",
                &[V::Ref(inner), arr, V::I32(0), V::I32(bytes.len() as i32)],
            );
        };
        let read_exact = |vm: &mut Vm, n: usize| -> Option<Vec<u8>> {
            let arr = vm.alloc_array("byte", vec![V::I32(0); n]);
            let mut got = 0usize;
            while got < n {
                let r = stream_call(
                    vm,
                    "read",
                    &[
                        V::Ref(inner),
                        arr,
                        V::I32(got as i32),
                        V::I32((n - got) as i32),
                    ],
                );
                let count = match r {
                    Ok(Some(Some(v))) => i32v(v),
                    _ => -1,
                };
                if count <= 0 {
                    return None;
                }
                got += count as usize;
            }
            if let V::Ref(ah) = arr {
                if let Some(Obj::Array { data, .. }) = vm.heap.get(ah) {
                    return Some(data.iter().map(|v| i32v(*v) as u8).collect());
                }
            }
            None
        };
        match name {
            "writeInt" => {
                write_be(
                    vm,
                    &i32v(args.get(1).copied().unwrap_or(V::I32(0))).to_be_bytes(),
                );
                return Ok(Some(None));
            }
            "writeLong" => {
                write_be(
                    vm,
                    &i64v(args.get(1).copied().unwrap_or(V::I64(0))).to_be_bytes(),
                );
                return Ok(Some(None));
            }
            "writeShort" => {
                write_be(
                    vm,
                    &(i32v(args.get(1).copied().unwrap_or(V::I32(0))) as i16).to_be_bytes(),
                );
                return Ok(Some(None));
            }
            "writeByte" | "writeBoolean" => {
                write_be(vm, &[i32v(args.get(1).copied().unwrap_or(V::I32(0))) as u8]);
                return Ok(Some(None));
            }
            "writeChar" => {
                write_be(
                    vm,
                    &(i32v(args.get(1).copied().unwrap_or(V::I32(0))) as u16).to_be_bytes(),
                );
                return Ok(Some(None));
            }
            "writeFloat" => {
                let f = match args.get(1).copied() {
                    Some(V::F32(f)) => f,
                    Some(v) => i32v(v) as f32,
                    _ => 0.0,
                };
                write_be(vm, &f.to_bits().to_be_bytes());
                return Ok(Some(None));
            }
            "writeDouble" => {
                let f = match args.get(1).copied() {
                    Some(V::F64(f)) => f,
                    Some(v) => i64v(v) as f64,
                    _ => 0.0,
                };
                write_be(vm, &f.to_bits().to_be_bytes());
                return Ok(Some(None));
            }
            "writeBytes" => {
                if let Some(text) = args.get(1).copied().and_then(|v| sv(vm, v)) {
                    write_be(vm, text.bytes().collect::<Vec<_>>().as_slice());
                }
                return Ok(Some(None));
            }
            "writeChars" => {
                if let Some(text) = args.get(1).copied().and_then(|v| sv(vm, v)) {
                    let mut out = Vec::new();
                    for c in text.chars() {
                        out.extend_from_slice(&(c as u16).to_be_bytes());
                    }
                    write_be(vm, &out);
                }
                return Ok(Some(None));
            }
            "writeUTF" => {
                if let Some(text) = args.get(1).copied().and_then(|v| sv(vm, v)) {
                    // Modified UTF-8: NUL is encoded as two bytes, the
                    // stream opens with a big-endian u16 length.
                    let mut body: Vec<u8> = Vec::new();
                    for c in text.chars() {
                        match c as u32 {
                            0 => body.extend_from_slice(&[0xc0, 0x80]),
                            1..=0x7f => body.push(c as u8),
                            0x80..=0x7ff => {
                                body.push(0xc0 | ((c as u32 >> 6) as u8));
                                body.push(0x80 | ((c as u32 & 0x3f) as u8));
                            }
                            _ => {
                                body.push(0xe0 | ((c as u32 >> 12) as u8));
                                body.push(0x80 | (((c as u32 >> 6) & 0x3f) as u8));
                                body.push(0x80 | ((c as u32 & 0x3f) as u8));
                            }
                        }
                    }
                    let mut out = (body.len() as u16).to_be_bytes().to_vec();
                    out.extend_from_slice(&body);
                    write_be(vm, &out);
                }
                return Ok(Some(None));
            }
            "readInt" => {
                let v = read_exact(vm, 4)
                    .map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
                    .unwrap_or(0);
                return Ok(Some(Some(V::I32(v))));
            }
            "readLong" => {
                let v = read_exact(vm, 8)
                    .map(|b| i64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
                    .unwrap_or(0);
                return Ok(Some(Some(V::I64(v))));
            }
            "readShort" => {
                let v = read_exact(vm, 2)
                    .map(|b| i16::from_be_bytes([b[0], b[1]]) as i32)
                    .unwrap_or(0);
                return Ok(Some(Some(V::I32(v))));
            }
            "readUnsignedShort" => {
                let v = read_exact(vm, 2)
                    .map(|b| u16::from_be_bytes([b[0], b[1]]) as i32)
                    .unwrap_or(0);
                return Ok(Some(Some(V::I32(v))));
            }
            "readByte" | "readUnsignedByte" | "readBoolean" => {
                let v = read_exact(vm, 1).map(|b| b[0] as i32).unwrap_or(0);
                return Ok(Some(Some(V::I32(v))));
            }
            "readChar" => {
                let v = read_exact(vm, 2)
                    .map(|b| u16::from_be_bytes([b[0], b[1]]) as i32)
                    .unwrap_or(0);
                return Ok(Some(Some(V::I32(v))));
            }
            "readFloat" => {
                let v = read_exact(vm, 4)
                    .map(|b| f32::from_bits(u32::from_be_bytes([b[0], b[1], b[2], b[3]])))
                    .unwrap_or(0.0);
                return Ok(Some(Some(V::F32(v))));
            }
            "readDouble" => {
                let v = read_exact(vm, 8)
                    .map(|b| {
                        f64::from_bits(u64::from_be_bytes([
                            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
                        ]))
                    })
                    .unwrap_or(0.0);
                return Ok(Some(Some(V::F64(v))));
            }
            "readFully" => {
                if let Some(V::Ref(dst)) = args.get(1).copied() {
                    let off = args.get(2).map(|v| i32v(*v).max(0) as usize).unwrap_or(0);
                    let len = args
                        .get(3)
                        .map(|v| i32v(*v).max(0) as usize)
                        .unwrap_or_else(|| match vm.heap.get(dst) {
                            Some(Obj::Array { data, .. }) => data.len(),
                            _ => 0,
                        });
                    let arr = vm.alloc_array("byte", vec![V::I32(0); len]);
                    let mut got = 0usize;
                    while got < len {
                        let r = stream_call(
                            vm,
                            "read",
                            &[
                                V::Ref(inner),
                                arr,
                                V::I32(got as i32),
                                V::I32((len - got) as i32),
                            ],
                        );
                        let count = match r {
                            Ok(Some(Some(v))) => i32v(v),
                            _ => -1,
                        };
                        if count <= 0 {
                            break;
                        }
                        got += count as usize;
                    }
                    let bytes: Vec<V> = if let V::Ref(ah) = arr {
                        match vm.heap.get(ah) {
                            Some(Obj::Array { data, .. }) => {
                                data.iter().take(got).copied().collect()
                            }
                            _ => Vec::new(),
                        }
                    } else {
                        Vec::new()
                    };
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dst) {
                        for (i, b) in bytes.iter().enumerate() {
                            if off + i < data.len() {
                                data[off + i] = *b;
                            }
                        }
                    }
                }
                return Ok(Some(None));
            }
            "flush"
                if !matches!(
                    vm.heap.get(this),
                    Some(Obj::Host {
                        state: HostState::File(_) | HostState::Bytes(..),
                        ..
                    })
                ) =>
            {
                let _ = stream_call(vm, "flush", &[V::Ref(inner)]);
                return Ok(Some(None));
            }
            "size" => return Ok(Some(Some(V::I32(0)))),
            "skipBytes" => {
                let n = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0);
                if n > 0 {
                    let _ = read_exact(vm, n as usize);
                }
                return Ok(Some(Some(V::I32(n))));
            }
            _ => {}
        }
    }
    // `Writer.write(String)` is a concrete JDK default that delegates to
    // `write(String, off, len)`. Gson's AppendableWriter is a dex Writer
    // subclass which overrides only the ranged overload, so host dispatch
    // must perform that virtual delegation instead of dropping the text.
    if name == "write" && args.len() == 2 {
        if let (Some(V::Ref(text_h)), Some(ci)) = (args.get(1).copied(), vm.heap.class_of(this)) {
            if matches!(vm.heap.get(this), Some(Obj::Instance { .. })) {
                if let Some(text) = sv(vm, V::Ref(text_h)) {
                    if let Ok(Some(midx)) =
                        vm.find_method_on_chain_sig(ci, "write", &["Ljava/lang/String;", "I", "I"])
                    {
                        let len = text.chars().count() as i32;
                        vm.invoke_no_host(
                            midx,
                            vec![V::Ref(this), V::Ref(text_h), V::I32(0), V::I32(len)],
                            crate::InvokeKind::Virtual,
                        )?;
                        return Ok(Some(None));
                    }
                }
            }
        }
    }
    // Binary output wrappers (BufferedOutputStream/DataOutputStream)
    // record their sink in P_DATA. Forward byte writes into host-backed
    // sinks such as ByteArrayOutputStream/FileOutputStream; otherwise the
    // wrapper silently swallows every byte and callers see empty output.
    if name == "write" {
        if let Some(V::Ref(inner)) = pseudo_get(vm, this, P_DATA) {
            if inner != 0 && inner != this {
                let host_sink = matches!(
                    vm.heap.get(inner),
                    Some(Obj::Host {
                        state: HostState::Bytes(..) | HostState::File(_) | HostState::Socket(_),
                        ..
                    })
                );
                if host_sink {
                    let mut inner_args = vec![V::Ref(inner)];
                    inner_args.extend(args.iter().skip(1).copied());
                    return stream_call(vm, name, &inner_args);
                }
            }
        }
    }
    // ByteArrayOutputStream accumulates into the same Bytes payload —
    // handled before the mutable borrow below because the write source
    // and the returned array/string need second heap accesses.
    let is_baos = matches!(
        vm.heap.get(this),
        Some(Obj::Host {
            desc,
            state: HostState::Bytes(..),
            ..
        }) if desc.contains("ByteArrayOutputStream")
    );
    if is_baos {
        match name {
            "write" => {
                let mut chunk: Vec<u8> = Vec::new();
                match args.get(1) {
                    Some(&V::Ref(bh)) => {
                        if let Some(Obj::Array { data: src, .. }) = vm.heap.get(bh) {
                            let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                            let want = args
                                .get(3)
                                .map(|v| i64v(*v).max(0) as usize)
                                .unwrap_or(src.len());
                            chunk = src
                                .iter()
                                .skip(off)
                                .take(want)
                                .map(|v| i64v(*v) as u8)
                                .collect();
                        }
                    }
                    Some(v) => chunk.push(i64v(*v) as u8),
                    _ => {}
                }
                if crate::dbg_flag("OVELO_BAOSDBG") {
                    let hex: String = chunk.iter().take(24).map(|b| format!("{b:02x}")).collect();
                    eprintln!(
                        "[baos] h{this} argc={} len={} {hex}",
                        args.len(),
                        chunk.len()
                    );
                }
                if let Some(Obj::Host {
                    state: HostState::Bytes(data, _),
                    ..
                }) = vm.heap.get_mut(this)
                {
                    std::rc::Rc::make_mut(data).extend_from_slice(&chunk);
                }
                sync_baos_fields(vm, this);
                return Ok(Some(None));
            }
            "toByteArray" => {
                let bytes = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::Bytes(d, _),
                        ..
                    }) => d.clone(),
                    _ => std::rc::Rc::new(Vec::new()),
                };
                let out: Vec<V> = bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect();
                return Ok(Some(Some(arr(vm, "B", out))));
            }
            "size" => {
                let n = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::Bytes(d, _),
                        ..
                    }) => d.len() as i32,
                    _ => 0,
                };
                return Ok(Some(Some(V::I32(n))));
            }
            "reset" => {
                if let Some(Obj::Host {
                    state: HostState::Bytes(d, p),
                    ..
                }) = vm.heap.get_mut(this)
                {
                    std::rc::Rc::make_mut(d).clear();
                    *p = 0;
                }
                sync_baos_fields(vm, this);
                return Ok(Some(None));
            }
            "toString" => {
                let bytes = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::Bytes(d, _),
                        ..
                    }) => d.clone(),
                    _ => std::rc::Rc::new(Vec::new()),
                };
                let t = String::from_utf8_lossy(&bytes).into_owned();
                return Ok(Some(Some(jstr(vm, &t))));
            }
            "writeTo" | "flush" | "close" => return Ok(Some(None)),
            _ => {}
        }
    }
    let socket_stream_shared = match vm.heap.get(this) {
        Some(Obj::Host {
            state: HostState::Socket(shared),
            ..
        }) => Some(shared.clone()),
        _ => None,
    };
    if let Some(shared) = socket_stream_shared {
        match name {
            "read" => {
                if args.len() == 1 {
                    let mut b = [0u8; 1];
                    return Ok(Some(Some(match shared.borrow_mut().read(&mut b) {
                        Ok(0) => V::I32(-1),
                        Ok(_) => V::I32(b[0] as i32),
                        Err(e)
                            if matches!(
                                e.kind(),
                                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                            ) =>
                        {
                            return Err(vm.throw_builtin(
                                "Ljava/net/SocketTimeoutException;",
                                "socket read timed out",
                            ));
                        }
                        Err(e) => {
                            return Err(vm.throw_builtin("Ljava/io/IOException;", &e.to_string()));
                        }
                    })));
                }
                let len = first_array_len.unwrap_or(0);
                let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                let want = args
                    .get(3)
                    .map(|v| i64v(*v).max(0) as usize)
                    .unwrap_or(len.saturating_sub(off))
                    .min(len.saturating_sub(off));
                let mut buf = vec![0u8; want];
                let n = match shared.borrow_mut().read(&mut buf) {
                    Ok(n) => n,
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                        ) =>
                    {
                        return Err(vm.throw_builtin(
                            "Ljava/net/SocketTimeoutException;",
                            "socket read timed out",
                        ));
                    }
                    Err(e) => {
                        return Err(vm.throw_builtin("Ljava/io/IOException;", &e.to_string()));
                    }
                };
                if n == 0 && want != 0 {
                    return Ok(Some(Some(V::I32(-1))));
                }
                if let Some(&V::Ref(dst)) = args.get(1) {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dst) {
                        for (i, b) in buf.iter().take(n).enumerate() {
                            if off + i < data.len() {
                                data[off + i] = V::I32(*b as i8 as i32);
                            }
                        }
                    }
                }
                return Ok(Some(Some(V::I32(n as i32))));
            }
            "write" => {
                let mut chunk = Vec::new();
                match args.get(1) {
                    Some(&V::Ref(bh)) => {
                        if let Some(Obj::Array { data: src, .. }) = vm.heap.get(bh) {
                            let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                            let want = args
                                .get(3)
                                .map(|v| i64v(*v).max(0) as usize)
                                .unwrap_or(src.len());
                            chunk = src
                                .iter()
                                .skip(off)
                                .take(want)
                                .map(|v| i64v(*v) as u8)
                                .collect();
                        }
                    }
                    Some(v) => chunk.push(i64v(*v) as u8),
                    _ => {}
                }
                if let Err(e) = shared.borrow_mut().write_all(&chunk) {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", &e.to_string()));
                }
                return Ok(Some(None));
            }
            "flush" => return Ok(Some(None)),
            "available" => return Ok(Some(Some(V::I32(0)))),
            "close" => {
                shared.borrow_mut().shutdown();
                return Ok(Some(None));
            }
            _ => {}
        }
    }
    // Byte-backed streams (raw resources, assets): real reads.
    if let Some(Obj::Host {
        desc: stream_desc,
        state: HostState::Bytes(data, pos),
        ..
    }) = vm.heap.get_mut(this)
    {
        match name {
            "read" => {
                if args.len() == 1 {
                    return Ok(Some(Some(if *pos < data.len() {
                        let b = data[*pos] as i32;
                        *pos += 1;
                        V::I32(b)
                    } else {
                        V::I32(-1)
                    })));
                }
                // read(byte[]) / read(byte[], off, len)
                let buf = match args.get(1) {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                };
                let (mut off, mut want) = (0usize, usize::MAX);
                if args.len() > 3 {
                    off = i64v(args[2]).max(0) as usize;
                    want = i64v(args[3]).max(0) as usize;
                } else if args.len() == 2 {
                    want = first_array_len.unwrap_or(usize::MAX);
                }
                let avail = data.len() - *pos;
                if avail == 0 && want != 0 {
                    return Ok(Some(Some(V::I32(-1))));
                }
                let n = want.min(avail);
                let chunk: Vec<u8> = data[*pos..*pos + n].to_vec();
                *pos += n;
                if crate::dbg_flag("OVELO_STREAMDBG") {
                    eprintln!(
                        "[sdbg] read {stream_desc}#{this} pos-{} n={} want={} off={} args={:?} head={:?}",
                        *pos,
                        n,
                        want,
                        off,
                        args,
                        chunk.iter().take(24).collect::<Vec<_>>()
                    );
                }
                if let Some(Obj::Array { data: dst, .. }) = vm.heap.get_mut(buf) {
                    for (i, b) in chunk.iter().enumerate() {
                        if let Some(slot) = dst.get_mut(off + i) {
                            *slot = V::I32(*b as i8 as i32);
                        }
                    }
                }
                return Ok(Some(Some(V::I32(n as i32))));
            }
            "available" => {
                return Ok(Some(Some(V::I32((data.len() - *pos) as i32))));
            }
            "skip" => {
                let n = i64v(args.get(1).copied().unwrap_or(V::I64(0))).max(0) as usize;
                let took = n.min(data.len() - *pos);
                *pos += took;
                return Ok(Some(Some(V::I64(took as i64))));
            }
            "reset" => {
                *pos = 0;
                return Ok(Some(None));
            }
            "mark" | "close" => return Ok(Some(None)),
            "markSupported" => return Ok(Some(Some(V::I32(1)))),
            _ => {}
        }
    }
    // Real readable files (AtomicFile/FileInputStream): byte reads must
    // consume the host file. Without this FileInputStream reports EOF
    // immediately, so persistence readers decode an empty string.
    if matches!(name, "read" | "available" | "skip" | "close")
        && matches!(
            vm.heap.get(this),
            Some(Obj::Host {
                state: HostState::File(_),
                ..
            })
        )
    {
        match name {
            "read" => {
                use std::io::Read as _;
                if args.len() == 1 {
                    let mut b = [0u8; 1];
                    let n = match vm.heap.get_mut(this) {
                        Some(Obj::Host {
                            state: HostState::File(f),
                            ..
                        }) => f.read(&mut b).unwrap_or(0),
                        _ => 0,
                    };
                    return Ok(Some(Some(if n == 0 {
                        V::I32(-1)
                    } else {
                        V::I32(b[0] as i8 as i32)
                    })));
                }
                let len = first_array_len.unwrap_or(0);
                let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                let want = args
                    .get(3)
                    .map(|v| i64v(*v).max(0) as usize)
                    .unwrap_or(len.saturating_sub(off))
                    .min(len.saturating_sub(off));
                let mut buf = vec![0u8; want];
                let n = match vm.heap.get_mut(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => f.read(&mut buf).unwrap_or(0),
                    _ => 0,
                };
                if n == 0 && want != 0 {
                    return Ok(Some(Some(V::I32(-1))));
                }
                if let Some(&V::Ref(dst)) = args.get(1) {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dst) {
                        for (i, b) in buf.iter().take(n).enumerate() {
                            if off + i < data.len() {
                                data[off + i] = V::I32(*b as i8 as i32);
                            }
                        }
                    }
                }
                return Ok(Some(Some(V::I32(n as i32))));
            }
            "available" => {
                use std::io::Seek as _;
                let n = match vm.heap.get_mut(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => {
                        let end = f.metadata().map(|m| m.len()).unwrap_or(0);
                        let pos = f.stream_position().unwrap_or(end);
                        end.saturating_sub(pos).min(i32::MAX as u64) as i32
                    }
                    _ => 0,
                };
                return Ok(Some(Some(V::I32(n))));
            }
            "skip" => {
                use std::io::Seek as _;
                let n = i64v(args.get(1).copied().unwrap_or(V::I64(0))).max(0);
                let took = match vm.heap.get_mut(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => {
                        let end = f.metadata().map(|m| m.len()).unwrap_or(0);
                        let pos = f.stream_position().unwrap_or(end);
                        let took = (n as u64).min(end.saturating_sub(pos));
                        let _ = f.seek(std::io::SeekFrom::Start(pos + took));
                        took
                    }
                    _ => 0,
                };
                return Ok(Some(Some(V::I64(took as i64))));
            }
            _ => return Ok(Some(None)),
        }
    }
    // Char-backed readers (StringReader & friends): real char reads.
    if let Some(Obj::Host {
        state: HostState::Chars(data, pos, mark),
        ..
    }) = vm.heap.get_mut(this)
    {
        match name {
            "read" => {
                if args.len() == 1 {
                    return Ok(Some(Some(if *pos < data.len() {
                        let c = data[*pos] as i32;
                        *pos += 1;
                        V::I32(c)
                    } else {
                        V::I32(-1)
                    })));
                }
                // read(char[]) / read(char[], off, len)
                let buf = match args.get(1) {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                };
                let (mut off, mut want) = (0usize, usize::MAX);
                if args.len() > 3 {
                    off = i64v(args[2]).max(0) as usize;
                    want = i64v(args[3]).max(0) as usize;
                }
                let avail = data.len() - *pos;
                if avail == 0 && want != 0 {
                    return Ok(Some(Some(V::I32(-1))));
                }
                let n = want.min(avail);
                let chunk: Vec<u16> = data[*pos..*pos + n].to_vec();
                *pos += n;
                if let Some(Obj::Array { data: dst, .. }) = vm.heap.get_mut(buf) {
                    for (i, c) in chunk.iter().enumerate() {
                        if let Some(slot) = dst.get_mut(off + i) {
                            *slot = V::I32(*c as i32);
                        }
                    }
                }
                return Ok(Some(Some(V::I32(n as i32))));
            }
            "available" | "ready" => {
                return Ok(Some(Some(V::I32(if *pos < data.len() { 1 } else { 0 }))));
            }
            "skip" => {
                let n = i64v(args.get(1).copied().unwrap_or(V::I64(0))).max(0) as usize;
                let took = n.min(data.len() - *pos);
                *pos += took;
                return Ok(Some(Some(V::I64(took as i64))));
            }
            "mark" => {
                *mark = *pos;
                return Ok(Some(None));
            }
            "reset" => {
                *pos = *mark;
                return Ok(Some(None));
            }
            "markSupported" => return Ok(Some(Some(V::I32(1)))),
            "close" => return Ok(Some(None)),
            _ => {}
        }
    }
    // `FilterInputStream`-style wrappers: the java methods we don't
    // model delegate to the protected `in` field (stored by the
    // `<init>` shim). A guest IOException propagates so the app's own
    // catch blocks see it.
    if matches!(
        name,
        "read"
            | "readLine"
            | "available"
            | "skip"
            | "mark"
            | "reset"
            | "markSupported"
            | "ready"
            | "close"
    ) {
        let inner = pseudo_get(vm, this, P_DATA)
            .or_else(|| {
                [
                    "Ljava/io/FilterInputStream;",
                    "Ljava/io/FilterReader;",
                    "Ljava/io/Reader;",
                    "Ljava/io/BufferedReader;",
                    "Ljava/io/InputStreamReader;",
                ]
                .iter()
                .find_map(|owner| field_get(vm, this, owner, "in"))
            })
            .and_then(|v| match v {
                V::Ref(h) => Some(h),
                _ => None,
            });
        if let Some(inner) = inner {
            if inner != 0 && inner != this {
                if crate::dbg_flag("OVELO_STREAMDBG") {
                    let td = match vm.heap.get(this) {
                        Some(Obj::Host { desc, .. }) => desc.clone(),
                        Some(Obj::Instance { class_idx, .. }) => {
                            vm.type_desc_of(*class_idx).unwrap_or_default()
                        }
                        _ => "?".into(),
                    };
                    let id = match vm.heap.get(inner) {
                        Some(Obj::Host { desc, .. }) => desc.clone(),
                        Some(Obj::Instance { class_idx, .. }) => {
                            vm.type_desc_of(*class_idx).unwrap_or_default()
                        }
                        _ => "?".into(),
                    };
                    eprintln!("[sdbg] {name} {td}#{this} -> {id}#{inner}");
                }
                if name == "readLine" {
                    // BufferedReader implements readLine itself; delegating
                    // readLine to an InputStreamReader is meaningless because
                    // byte streams have no line API. Read one character at a
                    // time through the normal wrapper chain instead. This is
                    // enough for line-oriented socket/file protocols (HTTP
                    // headers, simple text protocols) and preserves EOF/null.
                    let mut units: Vec<u16> = Vec::new();
                    let mut saw_any = false;
                    loop {
                        let one = match vm.call_virtual_rt(inner, "read", &[]) {
                            Ok(Some(v)) => i32v(v),
                            Ok(None) => {
                                let inner_args = [V::Ref(inner)];
                                match stream_call(vm, "read", &inner_args)? {
                                    Some(Some(v)) => i32v(v),
                                    _ => -1,
                                }
                            }
                            Err(e) => return Err(e),
                        };
                        if one < 0 {
                            break;
                        }
                        saw_any = true;
                        if one == 10 {
                            break;
                        }
                        if one == 13 {
                            // HTTP and most line protocols use CRLF. Consume
                            // the paired LF when present; losing a lone next
                            // character is preferable to blocking forever in
                            // the common network case.
                            let next = match vm.call_virtual_rt(inner, "read", &[]) {
                                Ok(Some(v)) => i32v(v),
                                Ok(None) => {
                                    let inner_args = [V::Ref(inner)];
                                    match stream_call(vm, "read", &inner_args)? {
                                        Some(Some(v)) => i32v(v),
                                        _ => -1,
                                    }
                                }
                                Err(e) => return Err(e),
                            };
                            if next >= 0 && next != 10 {
                                units.push(next as u16);
                            }
                            break;
                        }
                        units.push(one as u16);
                    }
                    if !saw_any && units.is_empty() {
                        return Ok(Some(Some(V::Ref(0))));
                    }
                    let line = String::from_utf16_lossy(&units);
                    let line_v = jstr(vm, &line);
                    return Ok(Some(Some(line_v)));
                }
                let mut dargs = args[1..].to_vec();
                if name == "read" && dargs.len() == 1 {
                    let len = match dargs[0] {
                        V::Ref(h) => match vm.heap.get(h) {
                            Some(Obj::Array { data, .. }) => data.len() as i32,
                            _ => 0,
                        },
                        _ => 0,
                    };
                    dargs.push(V::I32(0));
                    dargs.push(V::I32(len));
                }
                let delegated = vm.call_virtual_rt(inner, name, &dargs);
                if crate::dbg_flag("OVELO_STREAMDBG") {
                    match &delegated {
                        Ok(v) => eprintln!("[sdbg] delegate {name} inner#{inner} -> {v:?}"),
                        Err(_) => eprintln!("[sdbg] delegate {name} inner#{inner} -> error"),
                    }
                }
                if let Some(v) = delegated? {
                    if matches!(name, "mark" | "reset" | "close") {
                        return Ok(Some(None));
                    }
                    return Ok(Some(Some(v)));
                }
                // Host receivers (ByteArrayInputStream, another builtin
                // wrapper, ...) have no dex method to resolve — re-enter
                // this dispatcher with `inner` as `this` so byte-backed
                // reads and deeper `in` chains keep working.
                let mut inner_args = Vec::with_capacity(args.len());
                inner_args.push(V::Ref(inner));
                inner_args.extend_from_slice(&args[1..]);
                if let Some(res) = stream_call(vm, name, &inner_args)? {
                    return Ok(Some(res));
                }
            }
        }
    }
    let _ = vm;
    // Character writers whose chain ends at a real file encode text as
    // UTF-8 and write it to that file. FileWriter itself is converted to
    // this shape by its constructor below; OutputStreamWriter reaches it
    // through the wrapped FileOutputStream in P_DATA.
    let byte_array_write = name == "write"
        && matches!(
            args.get(1).and_then(|v| match v {
                V::Ref(h) => vm.heap.get(*h),
                _ => None,
            }),
            Some(Obj::Array { elem, .. }) if elem == "B"
        );
    if matches!(name, "write" | "append" | "flush" | "close") && !byte_array_write {
        let target = wrapped_writer(vm, this).unwrap_or(this);
        let file_sink = matches!(
            vm.heap.get(target),
            Some(Obj::Host {
                state: HostState::File(_),
                ..
            })
        );
        if file_sink {
            if matches!(name, "write" | "append") {
                if let Some(&a1) = args.get(1) {
                    let text = writer_text(
                        vm,
                        a1,
                        args.get(2).copied(),
                        args.get(3).copied(),
                        name == "write",
                    );
                    if let Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) = vm.heap.get_mut(target)
                    {
                        use std::io::Write as _;
                        let _ = f.write_all(text.as_bytes());
                    }
                }
            } else if name == "flush" {
                if let Some(Obj::Host {
                    state: HostState::File(f),
                    ..
                }) = vm.heap.get_mut(target)
                {
                    use std::io::Write as _;
                    let _ = f.flush();
                }
            }
            return Ok(Some(if name == "append" {
                Some(args[0])
            } else {
                None
            }));
        }
    }
    // Real writable files (SAF `openOutputStream` → FileOutputStream):
    // `write`/`flush`/`close` hit the host file so guest writes persist.
    if matches!(name, "write" | "flush" | "close")
        && matches!(
            vm.heap.get(this),
            Some(Obj::Host {
                state: HostState::File(_),
                ..
            })
        )
    {
        if name == "write" {
            // write(byte[]) has the same arity as write(int) — the
            // argument's TYPE decides: a Ref points at a byte array.
            let is_arr = matches!(
                vm.heap.get(match args.get(1) {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                }),
                Some(Obj::Array { .. })
            );
            let bytes: Vec<u8> = if args.len() == 2 && !is_arr {
                vec![i64v(args[1]) as u8]
            } else {
                let arr_h = match args.get(1) {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                };
                let (off, len) = if args.len() > 3 {
                    (i64v(args[2]).max(0) as usize, i64v(args[3]).max(0) as usize)
                } else {
                    (0, usize::MAX)
                };
                match vm.heap.get(arr_h) {
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .skip(off)
                        .take(len)
                        .map(|v| i64v(*v) as u8)
                        .collect(),
                    _ => Vec::new(),
                }
            };
            if std::env::var("OVELO_WRITEDBG").is_ok() && bytes.len() <= 256 {
                let hex: String = bytes.iter().take(48).map(|b| format!("{b:02x}")).collect();
                let arrinfo = match args.get(1) {
                    Some(&V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Array { data, elem, .. }) => {
                            let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                            let req = args.get(3).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                            let tail: String = data
                                .iter()
                                .skip(off + req)
                                .take(32)
                                .map(|v| format!("{:02x}", i64v(*v) as u8))
                                .collect();
                            format!(
                                "arrlen={} elem={} off={} req={} tail={}",
                                data.len(),
                                elem,
                                off,
                                req,
                                tail
                            )
                        }
                        _ => "notarray".to_string(),
                    },
                    _ => "scalar".to_string(),
                };
                eprintln!(
                    "[writedbg] write len={} argc={} {} hex={}",
                    bytes.len(),
                    args.len(),
                    arrinfo,
                    hex
                );
            }
            if let Some(Obj::Host {
                state: HostState::File(f),
                ..
            }) = vm.heap.get_mut(this)
            {
                use std::io::Write as _;
                let _ = f.write_all(&bytes);
            }
        } else if let Some(Obj::Host {
            state: HostState::File(f),
            ..
        }) = vm.heap.get_mut(this)
        {
            use std::io::Write as _;
            let _ = f.flush();
        }
        return Ok(Some(None));
    }
    // `<init>(Writer/OutputStream)` wrappers record the wrapped sink so
    // writes can be forwarded into the innermost buffer.
    if name == "<init>" {
        let desc = class_of(vm, args[0]);
        if desc.ends_with("FileWriter;") {
            let arg = args.get(1).copied().unwrap_or(V::Ref(0));
            if let Some(path) = stream_arg_path(vm, arg) {
                let append = args.get(2).is_some_and(|v| i32v(*v) != 0);
                if let Ok(file) = std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(!append)
                    .append(append)
                    .open(fspath(vm, &path))
                {
                    replace_host_state(vm, args[0], &desc, HostState::File(file));
                    return Ok(Some(None));
                }
            }
        }
        if let Some(&V::Ref(w)) = args.get(1) {
            pseudo_set(vm, this, P_DATA, V::Ref(w));
        }
        return Ok(Some(None));
    }
    // StringWriter/CharArrayWriter accumulate into a StrBuf — writes
    // append text and toString()/getBuffer() hand it back. A bare
    // `toString` that returned the identity string poisoned resource
    // strings in tasks.org (Okio.Utf8 getString via StringWriter).
    let wthis = wrapped_writer(vm, this).unwrap_or(this);
    let is_strbuf = matches!(
        vm.heap.get(wthis),
        Some(Obj::Host {
            state: HostState::StrBuf(_),
            ..
        })
    );
    if is_strbuf {
        match name {
            "write" => {
                let t = match args.get(1).copied() {
                    Some(V::I32(c)) => char::from_u32(c as u32)
                        .map(|c| c.to_string())
                        .unwrap_or_default(),
                    Some(V::Ref(ah)) => match vm.heap.get(ah) {
                        Some(Obj::Array { data, .. }) => {
                            // char[] is UTF-16 — decode code units so
                            // surrogate pairs (emoji) survive.
                            let lo = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                            let hi = args
                                .get(3)
                                .map(|v| (lo + i64v(*v).max(0) as usize).min(data.len()))
                                .unwrap_or(data.len());
                            let units: Vec<u16> = data[lo.min(data.len())..hi]
                                .iter()
                                .map(|v| i64v(*v) as u16)
                                .collect();
                            String::from_utf16_lossy(&units)
                        }
                        _ => {
                            let t = sv(vm, args[1]).unwrap_or_default();
                            let lo = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                            let hi = args
                                .get(3)
                                .map(|v| lo + i64v(*v).max(0) as usize)
                                .unwrap_or(t.chars().count());
                            t.chars().skip(lo).take(hi - lo.min(hi)).collect()
                        }
                    },
                    _ => String::new(),
                };
                if let Some(Obj::Host {
                    state: HostState::StrBuf(b),
                    ..
                }) = vm.heap.get_mut(wthis)
                {
                    b.push_str(&t);
                }
                return Ok(Some(None));
            }
            "append" => {
                let t = args
                    .get(1)
                    .map(|v| writer_text(vm, *v, args.get(2).copied(), args.get(3).copied(), false))
                    .unwrap_or_default();
                if let Some(Obj::Host {
                    state: HostState::StrBuf(b),
                    ..
                }) = vm.heap.get_mut(wthis)
                {
                    b.push_str(&t);
                }
                return Ok(Some(Some(args[0])));
            }
            "getBuffer" => {
                // StringWriter.getBuffer() returns the *shared* buffer:
                // hand back a StringBuffer view that delegates through
                // P_DATA to this writer's StrBuf so guest-side appends
                // land in the same storage.
                let b = host(vm, "Ljava/lang/StringBuffer;", HostState::Empty);
                if let V::Ref(bh) = b {
                    pseudo_set(vm, bh, P_DATA, V::Ref(wthis));
                }
                return Ok(Some(Some(b)));
            }
            "toString" | "toCharArray" => {
                let t = match vm.heap.get(wthis) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(b),
                        ..
                    }) => b.clone(),
                    _ => String::new(),
                };
                if name == "toCharArray" {
                    // char[] is UTF-16 units, not scalar values.
                    let cs: Vec<V> = t.encode_utf16().map(|u| V::I32(u as i32)).collect();
                    return Ok(Some(Some(arr(vm, "C", cs))));
                }
                return Ok(Some(Some(jstr(vm, &t))));
            }
            "flush" | "close" => return Ok(Some(None)),
            _ => {}
        }
    }
    Ok(match name {
        "read" => {
            // Streams without a byte payload report EOF so callers exit
            // loops cleanly.
            Some(Some(V::I32(-1)))
        }
        "available" => Some(Some(V::I32(0))),
        "readLine" => {
            let found = if let Some(Obj::Host {
                state: HostState::Chars(chars, pos, _),
                ..
            }) = vm.heap.get_mut(this)
            {
                if *pos >= chars.len() {
                    None
                } else {
                    let start = *pos;
                    let mut end = start;
                    while end < chars.len() && chars[end] != 10 && chars[end] != 13 {
                        end += 1;
                    }
                    let line = String::from_utf16_lossy(&chars[start..end]);
                    if end < chars.len() {
                        let nl = chars[end];
                        end += 1;
                        if nl == 13 && end < chars.len() && chars[end] == 10 {
                            end += 1;
                        }
                    }
                    *pos = end;
                    Some(line)
                }
            } else {
                None
            };
            Some(Some(match found {
                Some(line) => jstr(vm, &line),
                None => V::Ref(0),
            }))
        }
        "ready" | "markSupported" => Some(Some(V::I32(0))),
        "skip" => Some(Some(V::I64(0))),
        "write" | "flush" | "close" | "mark" | "reset" => {
            if crate::dbg_flag("OVELO_WRITEDROP") && name == "write" {
                let desc = match args.first() {
                    Some(V::Ref(h)) => vm.class_descriptor_of(*h).unwrap_or_else(|| "?".into()),
                    _ => "nonref".into(),
                };
                eprintln!("[writedrop] write on {desc} argc={}", args.len());
            }
            Some(None)
        }
        "toByteArray" => {
            let _ = args;
            Some(Some(V::Ref(0)))
        }
        "toString" if args.len() == 1 => Some(Some(V::Ref(0))),
        "size" => Some(Some(V::I32(0))),
        _ => None,
    })
}

// ---------------------------------------------------------------------
// java.nio.file paths used by Okio/DataStore atomic writes.

fn path_text(vm: &Vm, v: V) -> Option<String> {
    fn scan(vm: &Vm, v: V, depth: u8) -> Option<String> {
        if depth > 4 {
            return None;
        }
        if let Some(p) = stream_arg_path(vm, v) {
            return Some(p);
        }
        let V::Ref(h) = v else { return None };
        let fields = match vm.heap.get(h) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                fields.values().copied().collect::<Vec<_>>()
            }
            _ => Vec::new(),
        };
        // Okio Path wrappers are dex objects around a java.nio.file.Path
        // (or its string form). Prefer absolute-looking text, then any
        // nested path value.
        let mut relative = None;
        for f in fields {
            if let Some(p) = scan(vm, f, depth + 1) {
                if p.starts_with('/') {
                    return Some(p);
                }
                relative.get_or_insert(p);
            }
        }
        relative
    }
    scan(vm, v, 0)
}

fn file_millis(path: &std::path::Path) -> i64 {
    path.metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn options_include(vm: &mut Vm, args: &[V], idx: usize, needle: &str) -> bool {
    let Some(V::Ref(h)) = args.get(idx) else {
        return false;
    };
    let values = match vm.heap.get(*h) {
        Some(Obj::Array { data, .. }) => data.clone(),
        _ => return false,
    };
    values
        .iter()
        .any(|v| v_to_s(vm, *v).to_ascii_uppercase().contains(needle))
}

fn nio_file_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if class == "Ljava/nio/file/FileSystem;" {
        // Glue surface: a path's filesystem object. Real usage in the
        // java8.nio backport only ever routes back to the provider.
        return Ok(Some(match name {
            "provider" => Some(host(
                vm,
                "Ljava/nio/file/spi/FileSystemProvider;",
                HostState::Empty,
            )),
            "getPath" => {
                let mut out = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                if let Some(V::Ref(more)) = args.get(2) {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get(*more) {
                        for part in data {
                            if let Some(p) = sv(vm, *part) {
                                if !p.is_empty() {
                                    if !out.is_empty() && !out.ends_with('/') {
                                        out.push('/');
                                    }
                                    out.push_str(p.trim_start_matches('/'));
                                }
                            }
                        }
                    }
                }
                Some(host(vm, "Ljava/nio/file/Path;", HostState::Path(out)))
            }
            "getSeparator" => Some(jstr(vm, "/")),
            "isOpen" | "isReadOnly" => Some(V::I32(1)),
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/nio/file/spi/FileSystemProvider;" {
        // Provider face of the host filesystem — the backport funnels
        // nearly every Files.* call through one of these. The desugared
        // java8.nio backport calls the PROVIDER methods directly (not the
        // Files facade), so the fs operations must live here.
        let arg_path = |vm: &Vm| -> String {
            args.get(1)
                .copied()
                .and_then(|v| path_text(vm, v))
                .unwrap_or_default()
        };
        return Ok(Some(match name {
            "getFileSystem" | "getFileStore" => {
                Some(host(vm, "Ljava/nio/file/FileSystem;", HostState::Empty))
            }
            "getScheme" => Some(jstr(vm, "file")),
            "createDirectory" => {
                let guest = arg_path(vm);
                let _ = std::fs::create_dir_all(fspath(vm, &guest));
                Some(args.get(1).copied().unwrap_or(V::Ref(0)))
            }
            "delete" | "deleteIfExists" => {
                let guest = arg_path(vm);
                let p = fspath(vm, &guest);
                let Ok(meta) = std::fs::symlink_metadata(&p) else {
                    return Ok(Some(Some(V::I32(0))));
                };
                let ok = if meta.is_dir() && !meta.file_type().is_symlink() {
                    std::fs::remove_dir(&p).is_ok()
                } else {
                    std::fs::remove_file(&p).is_ok()
                };
                let _ = ok;
                Some(V::I32(1))
            }
            "readAttributes" => {
                // (Path, Class, options) → BasicFileAttributes carrier —
                // accessors read live metadata off the stored path.
                let guest = arg_path(vm);
                // Real Files.readAttributes throws NoSuchFileException for
                // absent paths; okio's metadataOrNull depends on that to
                // answer null (file missing) instead of a zeroed metadata.
                let hp = fspath(vm, &guest);
                let missing = std::fs::symlink_metadata(&hp).is_err();
                if crate::dbg_flag("OVELO_FILEDBG") {
                    eprintln!(
                        "[filedbg] readAttributes guest={guest:?} host={hp:?} missing={missing}"
                    );
                }
                if missing {
                    return Err(vm.throw_builtin("Ljava/nio/file/NoSuchFileException;", &guest));
                }
                Some(host(
                    vm,
                    "Ljava/nio/file/attribute/BasicFileAttributes;",
                    HostState::Path(guest),
                ))
            }
            "getFileAttributeView" => {
                let guest = arg_path(vm);
                Some(host(
                    vm,
                    "Ljava/nio/file/attribute/PosixFileAttributeView;",
                    HostState::Path(guest),
                ))
            }
            "exists" | "notExists" | "isDirectory" | "isRegularFile" => {
                let p = fspath(vm, &arg_path(vm));
                let yes = match name {
                    "exists" => p.exists(),
                    "notExists" => !p.exists(),
                    "isDirectory" => p.is_dir(),
                    _ => p.is_file(),
                };
                Some(V::I32(yes as i32))
            }
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/nio/file/attribute/BasicFileAttributes;"
        || class.ends_with("PosixFileAttributeView;")
        || class.ends_with("BasicFileAttributeView;")
    {
        // Attribute carriers: HostState::Path holds the guest path; every
        // accessor resolves live host metadata so existence/type/size
        // checks in the backport behave like real Files calls.
        let this = args.first().copied().unwrap_or(V::Ref(0));
        let guest = path_text(vm, this).unwrap_or_default();
        let p = fspath(vm, &guest);
        let meta = std::fs::symlink_metadata(&p).ok();
        return Ok(Some(match name {
            "isDirectory" => Some(V::I32(meta.as_ref().is_some_and(|m| m.is_dir()) as i32)),
            "isRegularFile" => Some(V::I32(meta.as_ref().is_some_and(|m| m.is_file()) as i32)),
            "isSymbolicLink" => Some(V::I32(
                meta.as_ref().is_some_and(|m| m.file_type().is_symlink()) as i32,
            )),
            "isOther" => Some(V::I32(0)),
            "size" => Some(V::I64(meta.as_ref().map(|m| m.len() as i64).unwrap_or(0))),
            "exists" => Some(V::I32(meta.is_some() as i32)),
            "lastModifiedTime" | "creationTime" | "lastAccessTime" => {
                let millis = meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                Some(host(
                    vm,
                    "Ljava/nio/file/attribute/FileTime;",
                    HostState::Millis(millis),
                ))
            }
            "readAttributes" => Some(host(
                vm,
                "Ljava/nio/file/attribute/BasicFileAttributes;",
                HostState::Path(guest),
            )),
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/nio/file/attribute/FileTime;" {
        let millis = match args.first().copied() {
            Some(V::Ref(th)) => match vm.heap.get(th) {
                Some(Obj::Host {
                    state: HostState::Millis(m),
                    ..
                }) => *m,
                _ => 0,
            },
            _ => 0,
        };
        return Ok(Some(match name {
            "toMillis" => Some(V::I64(millis)),
            "toString" => Some(jstr(vm, &format!("{millis}ms"))),
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/nio/file/FileSystems;" && name == "getDefault" {
        return Ok(Some(Some(host(
            vm,
            "Ljava/nio/file/FileSystem;",
            HostState::Empty,
        ))));
    }
    if class == "Ljava/nio/file/Paths;" && name == "get" {
        let mut out = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
        if let Some(V::Ref(more)) = args.get(1) {
            if let Some(Obj::Array { data, .. }) = vm.heap.get(*more) {
                for part in data {
                    if let Some(p) = sv(vm, *part) {
                        if !p.is_empty() {
                            if !out.is_empty() && !out.ends_with('/') {
                                out.push('/');
                            }
                            out.push_str(p.trim_start_matches('/'));
                        }
                    }
                }
            }
        }
        return Ok(Some(Some(host(
            vm,
            "Ljava/nio/file/Path;",
            HostState::Path(out),
        ))));
    }
    if class == "Ljava/nio/file/Path;" {
        let this = args.first().copied().unwrap_or(V::Ref(0));
        let path = path_text(vm, this).unwrap_or_default();
        return Ok(Some(match name {
            "resolve" => {
                let other = args.get(1).copied().unwrap_or(V::Ref(0));
                let tail = path_text(vm, other)
                    .or_else(|| sv(vm, other))
                    .unwrap_or_default();
                let joined = if tail.starts_with('/') || path.is_empty() {
                    tail
                } else {
                    format!("{}/{}", path.trim_end_matches('/'), tail)
                };
                Some(host(vm, class, HostState::Path(joined)))
            }
            "getParent" => {
                let p = std::path::Path::new(&path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string());
                Some(match p {
                    Some(p) => host(vm, class, HostState::Path(p)),
                    None => V::Ref(0),
                })
            }
            "getFileName" => {
                let n = std::path::Path::new(&path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                Some(host(vm, class, HostState::Path(n)))
            }
            "toAbsolutePath" | "normalize" => Some(host(vm, class, HostState::Path(path))),
            "toFile" => Some(host(vm, "Ljava/io/File;", HostState::Path(path))),
            "getFileSystem" => Some(host(vm, "Ljava/nio/file/FileSystem;", HostState::Empty)),
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/nio/file/Files;" {
        let path_at = |idx: usize| args.get(idx).copied().and_then(|v| path_text(vm, v));
        return Ok(Some(match name {
            "move" | "copy" => {
                let (Some(from), Some(to)) = (path_at(0), path_at(1)) else {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "missing path"));
                };
                let (from_h, to_h) = (fspath(vm, &from), fspath(vm, &to));
                if std::fs::symlink_metadata(&from_h).is_err() {
                    return Err(vm.throw_builtin("Ljava/nio/file/NoSuchFileException;", &from));
                }
                let replace = options_include(vm, args, 2, "REPLACE_EXISTING");
                if std::fs::symlink_metadata(&to_h).is_ok() && !replace {
                    return Err(vm.throw_builtin("Ljava/nio/file/FileAlreadyExistsException;", &to));
                }
                if let Some(parent) = to_h.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let ok = if name == "move" {
                    std::fs::rename(&from_h, &to_h).is_ok()
                        || (std::fs::copy(&from_h, &to_h).is_ok()
                            && std::fs::remove_file(&from_h).is_ok())
                } else {
                    std::fs::copy(&from_h, &to_h).is_ok()
                };
                if !ok {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "file operation failed"));
                }
                Some(args.get(1).copied().unwrap_or(V::Ref(0)))
            }
            "exists" | "notExists" | "isDirectory" | "isRegularFile" => {
                let p = path_at(0).map(|p| fspath(vm, &p)).unwrap_or_default();
                let yes = match name {
                    "exists" => p.exists(),
                    "notExists" => !p.exists(),
                    "isDirectory" => p.is_dir(),
                    _ => p.is_file(),
                };
                Some(V::I32(yes as i32))
            }
            "createDirectory" | "createDirectories" => {
                let p = path_at(0).map(|p| fspath(vm, &p)).unwrap_or_default();
                let _ = std::fs::create_dir_all(p);
                Some(args.first().copied().unwrap_or(V::Ref(0)))
            }
            "delete" | "deleteIfExists" => {
                let guest = path_at(0).unwrap_or_default();
                let p = fspath(vm, &guest);
                let Ok(meta) = std::fs::symlink_metadata(&p) else {
                    if name == "deleteIfExists" {
                        return Ok(Some(Some(V::I32(0))));
                    }
                    return Err(vm.throw_builtin("Ljava/nio/file/NoSuchFileException;", &guest));
                };
                let is_link = meta.file_type().is_symlink();
                let nonempty_dir = !is_link
                    && meta.is_dir()
                    && std::fs::read_dir(&p).is_ok_and(|mut d| d.next().is_some());
                if nonempty_dir {
                    return Err(
                        vm.throw_builtin("Ljava/nio/file/DirectoryNotEmptyException;", &guest)
                    );
                }
                let ok = if !is_link && meta.is_dir() {
                    std::fs::remove_dir(&p).is_ok()
                } else {
                    std::fs::remove_file(&p).is_ok()
                };
                if !ok {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "delete failed"));
                }
                Some(if name == "deleteIfExists" {
                    V::I32(1)
                } else {
                    V::I32(0)
                })
            }
            "newInputStream" => {
                let bytes = path_at(0)
                    .and_then(|p| std::fs::read(fspath(vm, &p)).ok())
                    .unwrap_or_default();
                Some(host(
                    vm,
                    "Ljava/io/FileInputStream;",
                    HostState::Bytes(std::rc::Rc::new(bytes), 0),
                ))
            }
            "newOutputStream" => {
                let file = path_at(0).and_then(|p| {
                    let p = fspath(vm, &p);
                    if let Some(parent) = p.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let append = options_include(vm, args, 1, "APPEND");
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(!append)
                        .append(append)
                        .open(p)
                        .ok()
                });
                let Some(f) = file else {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "open failed"));
                };
                Some(host(vm, "Ljava/io/FileOutputStream;", HostState::File(f)))
            }
            "readAttributes" => {
                let p = path_at(0).unwrap_or_default();
                // Real Files.readAttributes throws NoSuchFileException for
                // absent paths; okio's metadataOrNull relies on that to
                // report a missing file instead of zeroed metadata (which
                // read as "exists" and broke datastore first-run).
                if std::fs::symlink_metadata(fspath(vm, &p)).is_err() {
                    return Err(vm.throw_builtin("Ljava/nio/file/NoSuchFileException;", &p));
                }
                Some(host(
                    vm,
                    "Ljava/nio/file/attribute/BasicFileAttributes;",
                    HostState::Path(p),
                ))
            }
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/nio/file/attribute/BasicFileAttributes;" {
        let path = path_text(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
        let p = fspath(vm, &path);
        let ms = file_millis(&p);
        return Ok(Some(Some(match name {
            "size" => V::I64(p.metadata().map(|m| m.len() as i64).unwrap_or(0)),
            "isDirectory" => V::I32(p.is_dir() as i32),
            "isRegularFile" => V::I32(p.is_file() as i32),
            "isSymbolicLink" => V::I32(
                p.symlink_metadata()
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false) as i32,
            ),
            "lastModifiedTime" | "lastAccessTime" | "creationTime" => host(
                vm,
                "Ljava/nio/file/attribute/FileTime;",
                HostState::Millis(ms),
            ),
            _ => return Ok(None),
        })));
    }
    if class == "Ljava/nio/file/attribute/FileTime;" && name == "toMillis" {
        let ms = match args.first() {
            Some(V::Ref(h)) => match vm.heap.get(*h) {
                Some(Obj::Host {
                    state: HostState::Millis(ms),
                    ..
                }) => *ms,
                _ => 0,
            },
            _ => 0,
        };
        return Ok(Some(Some(V::I64(ms))));
    }
    Ok(None)
}

// ---------------------------------------------------------------------
// File

/// Guest-visible path -> host path under `vm.guest_root`. Absolute
/// guest paths and `..` can never escape the sandbox: root/prefix
/// components are dropped and `..` above the root is discarded.
fn abs_guest_path(path: &str) -> String {
    if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    }
}

fn canon_guest_path(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let abs = abs_guest_path(path);
    for part in abs.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    format!("/{}", out.join("/"))
}

pub(crate) fn fspath(vm: &Vm, guest: &str) -> std::path::PathBuf {
    // External-storage aliases resolve against external_root — shared
    // media the app-private guest_root has no business holding.
    for pre in [
        "/storage/emulated/0",
        "/storage/self/primary",
        "/mnt/sdcard",
        "/sdcard",
    ] {
        if guest == pre {
            return vm.external_root.clone();
        }
        if let Some(rest) = guest.strip_prefix(&format!("{pre}/")) {
            // Android/data and Android/obb are app-private even though they
            // live below shared external storage. Never let one guest reach
            // another package's subtree through the shared host root.
            let mut parts = rest.split('/').filter(|p| !p.is_empty());
            if matches!(parts.next(), Some("Android"))
                && matches!(parts.next(), Some("data" | "obb"))
            {
                if let (Some(owner), Some(pkg)) = (parts.next(), vm.guest_package.as_deref()) {
                    if owner != pkg {
                        return under(&vm.guest_root, &format!(".foreign-storage/{rest}"));
                    }
                }
            }
            return under(&vm.external_root, rest);
        }
    }
    // /proc/self/* is a process interface android apps probe for
    // their own process name/state (myexpenses dies in Application
    // .onCreate when /proc/self/cmdline is absent). Synthesize the
    // common entries as real files so every read path (FileInputStream,
    // nio, stat) sees them uniformly.
    if let Some(rest) = guest.strip_prefix("/proc/self/") {
        if !rest.contains("..") && !rest.is_empty() {
            let mapped = under(&vm.guest_root, &format!(".proc-self/{rest}"));
            if !mapped.exists() {
                let content: Option<Vec<u8>> = match rest {
                    "cmdline" => {
                        let mut c = vm
                            .guest_package
                            .clone()
                            .unwrap_or_else(|| "ovelo.app".into())
                            .into_bytes();
                        c.push(0);
                        Some(c)
                    }
                    "status" => Some(
                        format!(
                            "Name:\t{}\nState:\tR (running)\n",
                            vm.guest_package.as_deref().unwrap_or("ovelo.app")
                        )
                        .into_bytes(),
                    ),
                    _ => None,
                };
                if let Some(c) = content {
                    if let Some(parent) = mapped.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::write(&mapped, c);
                }
            }
            return mapped;
        }
    }
    under(&vm.guest_root, guest)
}

/// Sanitized join: `..` can't climb above `root`, absolute/CurDir parts
/// are ignored. Used for both guest_root and external_root mappings.
pub(crate) fn under(root: &std::path::Path, guest: &str) -> std::path::PathBuf {
    use std::path::Component as C;
    let mut out = root.to_path_buf();
    let mut depth = 0usize;
    for c in std::path::Path::new(guest).components() {
        match c {
            C::RootDir | C::Prefix(_) | C::CurDir => {}
            C::ParentDir => {
                if depth > 0 {
                    out.pop();
                    depth -= 1;
                }
            }
            C::Normal(p) => {
                out.push(p);
                depth += 1;
            }
        }
    }
    out
}

fn file_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let path = s(
        vm,
        match args[0] {
            V::Ref(h) => h,
            _ => 0,
        },
    )
    .unwrap_or_default();
    let std_path = fspath(vm, &path);
    match name {
        "<init>" => {
            // File(path) / File(parent, child) — fold the args into the
            // receiver's stored path. A File parent contributes its own
            // stored path; everything else reads as its string form.
            // A File parent contributes its stored path — sv() cannot
            // stringify host objects, which used to silently drop the
            // parent from File(parent, child) constructions.
            let parts: Vec<String> = args[1..]
                .iter()
                .map(|v| {
                    sv(vm, *v)
                        .or_else(|| match v {
                            V::Ref(h) => s(vm, *h),
                            _ => None,
                        })
                        .unwrap_or_default()
                })
                .filter(|p| !p.is_empty())
                .collect();
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(*h) {
                    let joined = parts.join("/");
                    if std::env::var("OVELO_FILEDBG").is_ok() {
                        eprintln!("[filedbg] <init> parts={parts:?} -> {joined:?}");
                    }
                    *state = HostState::Path(joined);
                }
            }
            // Void: the class-not-in-DEX stub already answers handled.
            None
        }
        "getPath" | "toString" => {
            if std::env::var("OVELO_FILEDBG").is_ok() {
                eprintln!("[filedbg] {name} -> {path:?}");
            }
            Some(jstr(vm, &path))
        }
        "getAbsolutePath" | "getCanonicalPath" => {
            let p = abs_guest_path(&path);
            let p = if name == "getCanonicalPath" {
                canon_guest_path(&p)
            } else {
                p
            };
            Some(jstr(vm, &p))
        }
        "getAbsoluteFile" | "getCanonicalFile" => {
            let p = abs_guest_path(&path);
            let p = if name == "getCanonicalFile" {
                canon_guest_path(&p)
            } else {
                p
            };
            Some(host(vm, "Ljava/io/File;", HostState::Path(p)))
        }
        "getName" => {
            let n = std::path::Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            Some(jstr(vm, &n))
        }
        "getParent" | "getParentFile" => {
            let p = std::path::Path::new(&path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            if name == "getParent" {
                Some(jstr(vm, &p))
            } else {
                Some(host(vm, "Ljava/io/File;", HostState::Path(p)))
            }
        }
        "exists" => {
            if crate::dbg_flag("OVELO_FILEDBG") && filedbg_tick() {
                eprintln!("[filedbg] File.exists({path:?}) = {}", std_path.exists());
            }
            Some(V::I32(std_path.exists() as i32))
        }
        "isDirectory" => {
            if crate::dbg_flag("OVELO_FILEDBG") && filedbg_tick() {
                eprintln!("[filedbg] File.isDirectory({path:?})={}", std_path.is_dir());
            }
            Some(V::I32(std_path.is_dir() as i32))
        }
        "isFile" => {
            if crate::dbg_flag("OVELO_FILEDBG") && filedbg_tick() {
                eprintln!("[filedbg] File.isFile({path:?})={}", std_path.is_file());
            }
            Some(V::I32(std_path.is_file() as i32))
        }
        "isAbsolute" => Some(V::I32(path.starts_with('/') as i32)),
        "canRead" | "canWrite" | "canExecute" => Some(V::I32(1)),
        "length" => {
            let len = std_path.metadata().map(|m| m.len() as i64).unwrap_or(0);
            if crate::dbg_flag("OVELO_FILEDBG") && filedbg_tick() {
                eprintln!("[filedbg] File.length({path:?})={len}");
            }
            Some(V::I64(len))
        }
        "lastModified" => {
            let lm = std_path
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            if crate::dbg_flag("OVELO_FILEDBG") && filedbg_tick() {
                eprintln!("[filedbg] File.lastModified({path:?})={lm}");
            }
            Some(V::I64(lm))
        }
        "mkdir" | "mkdirs" => Some(V::I32(std::fs::create_dir_all(&std_path).is_ok() as i32)),
        "delete" => {
            // `new File("")` maps onto the storage root — deleting it
            // would wipe the whole sandbox, which a failed delete must
            // never do.
            let guarded = std_path == vm.guest_root || std_path == vm.external_root;
            Some(V::I32(
                (!guarded
                    && (std::fs::remove_file(&std_path)
                        .or_else(|_| std::fs::remove_dir_all(&std_path))
                        .is_ok())) as i32,
            ))
        }
        "createNewFile" => Some(V::I32(
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&std_path)
                .is_ok() as i32,
        )),
        "renameTo" => {
            let to = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            Some(V::I32(
                std::fs::rename(&std_path, fspath(vm, &to)).is_ok() as i32
            ))
        }
        "list" | "listFiles" => {
            let names: Vec<String> = std::fs::read_dir(&std_path)
                .map(|rd| {
                    rd.filter_map(|e| e.ok())
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .collect()
                })
                .unwrap_or_default();
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!(
                    "[viewdbg] {name} {path} -> {} ({} entries)",
                    std_path.display(),
                    names.len()
                );
            }
            if name == "list" {
                let vs: Vec<V> = names.iter().map(|n| jstr(vm, n)).collect();
                Some(arr(vm, STRING, vs))
            } else {
                let mut out = vec![];
                for n in names {
                    let full = format!("{path}/{n}");
                    out.push(host(vm, "Ljava/io/File;", HostState::Path(full)));
                }
                Some(arr(vm, "Ljava/io/File;", out))
            }
        }
        "getFreeSpace" | "getTotalSpace" | "getUsableSpace" => Some(V::I64(1i64 << 32)),
        // Hidden on Android == getName() starts with '.' — Java's
        // getName is the raw last segment, so "." and ".." count too
        // (std::path's file_name would normalize them away).
        "isHidden" => Some(V::I32(
            path.trim_end_matches('/')
                .rsplit('/')
                .next()
                .is_some_and(|n| n.starts_with('.')) as i32,
        )),
        "createTempFile" => {
            // Static method: args are (prefix, suffix, directory?) with no
            // receiver. Android apps rely on unique, real files here; a
            // shared placeholder makes downloads write outside the cache or
            // overwrite one another.
            let prefix = sv(vm, args[0]).unwrap_or_else(|| "tmp".to_string());
            let suffix = sv(vm, args[1]).unwrap_or_else(|| ".tmp".to_string());
            let dir = args
                .get(2)
                .and_then(|v| stream_arg_path(vm, *v))
                .unwrap_or_else(|| "/data/local/ovelo/cache".to_string());
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let name = format!("{}-{}-{}{}", prefix, std::process::id(), n, suffix);
            let safe = name.replace('/', "_");
            let guest = format!("{dir}/{safe}");
            let host_path = fspath(vm, &guest);
            if let Some(parent) = host_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(host_path);
            Some(host(vm, "Ljava/io/File;", HostState::Path(guest)))
        }
        "setReadable" | "setWritable" | "setExecutable" | "setReadOnly" | "setLastModified"
        | "deleteOnExit" | "toPath" | "toURI" | "toURL" | "listRoots" | "compareTo" => {
            if name == "listRoots" {
                Some(host(vm, "Ljava/io/File;", HostState::Path("/".into())))
            } else if name == "toPath" {
                Some(host(vm, "Ljava/nio/file/Path;", HostState::Path(path)))
            } else if matches!(name, "toURI" | "toURL") {
                Some(V::Ref(0))
            } else if name == "compareTo" {
                let other = args.get(1).copied().and_then(|v| match v {
                    V::Ref(h) if h != 0 => s(vm, h),
                    _ => None,
                });
                let ord = match other {
                    Some(o) => path.cmp(&o) as i32,
                    None => 1,
                };
                Some(V::I32(ord))
            } else {
                Some(V::I32(1))
            }
        }
        // kotlin.io's startsWith/relativeTo decompose paths into per-segment
        // File objects and compare them with List equality — identity or
        // always-true equality both corrupt that evaluation (Material Files'
        // root-access decision misroutes every path). Real semantics compare
        // the exact path strings.
        "equals" => {
            let other = args.get(1).copied().and_then(|v| match v {
                V::Ref(h) if h != 0 => s(vm, h),
                _ => None,
            });
            let eq = other.as_deref() == Some(path.as_str());
            if std::env::var("OVELO_FILEDBG").is_ok() {
                eprintln!("[filedbg] equals {path:?} vs {other:?} -> {eq}");
            }
            Some(V::I32(eq as i32))
        }
        // java.io.File.hashCode: path.hashCode() ^ 1234321.
        "hashCode" => {
            let mut h: i32 = 0;
            for c in path.chars() {
                h = h.wrapping_mul(31).wrapping_add(c as i32);
            }
            Some(V::I32((h as i64 ^ 1234321) as i32))
        }
        _ => return None,
    }
    .map(Some)
}

#[cfg_attr(not(debug_assertions), allow(dead_code))]
pub(crate) fn filedbg_tick() -> bool {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    N.fetch_add(1, Ordering::Relaxed) < 60
}

// ---------------------------------------------------------------------
// regex (literal / light-meta matcher)

/// Test `text` against a regex-ish pattern: handles literal text plus
/// `.*`, `.`, character classes, and `?`/`+` quantified single chars —
/// anything more exotic falls back to literal equality.
pub(crate) fn literal_match(pat: &str, text: &str) -> bool {
    if pat == text {
        return true;
    }
    // Very small recursive matcher for common metachars.
    fn class_ok(spec: &[char], c: char) -> bool {
        let (neg, spec) = match spec.first() {
            Some('^') => (true, &spec[1..]),
            _ => (false, spec),
        };
        let mut hit = false;
        let mut i = 0;
        while i < spec.len() {
            let lo = if spec[i] == '\\' && i + 1 < spec.len() {
                i += 1;
                match spec[i] {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'd' | 'w' | 's' => {
                        // \d \w \s inside a class — set membership, no range
                        let ok = match spec[i] {
                            'd' => c.is_ascii_digit(),
                            'w' => c.is_alphanumeric() || c == '_',
                            _ => c.is_whitespace(),
                        };
                        hit |= ok;
                        i += 1;
                        continue;
                    }
                    x => x,
                }
            } else {
                spec[i]
            };
            if i + 2 < spec.len() && spec[i + 1] == '-' {
                hit |= (lo..=spec[i + 2]).contains(&c);
                i += 3;
            } else {
                hit |= lo == c;
                i += 1;
            }
        }
        hit != neg
    }
    // Position of the `]` that closes a class starting at p[0]='['.
    fn class_end(p: &[char]) -> Option<usize> {
        let mut i = 1;
        while i < p.len() {
            match p[i] {
                '\\' => i += 1,
                ']' if i > 1 => return Some(i),
                _ => {}
            }
            i += 1;
        }
        None
    }
    fn m(p: &[char], t: &[char]) -> bool {
        if p.is_empty() {
            return t.is_empty();
        }
        // [...] with an optional *, + or ? quantifier.
        if p[0] == '[' {
            if let Some(end) = class_end(p) {
                let spec = &p[1..end];
                let after = &p[end + 1..];
                let (quant, rest): (char, &[char]) = match after.first() {
                    Some('*') => ('*', &after[1..]),
                    Some('+') => ('+', &after[1..]),
                    Some('?') => ('?', &after[1..]),
                    _ => ('\0', after),
                };
                return match quant {
                    '*' | '+' => {
                        let mut max = 0;
                        while max < t.len() && class_ok(spec, t[max]) {
                            max += 1;
                        }
                        // `+` requires at least one consumed char;
                        // `*` may consume none.
                        let lo = usize::from(quant == '+');
                        for skip in (lo..=max).rev() {
                            if m(rest, &t[skip..]) {
                                return true;
                            }
                        }
                        false
                    }
                    '?' => {
                        (!t.is_empty() && class_ok(spec, t[0]) && m(rest, &t[1..])) || m(rest, t)
                    }
                    _ => !t.is_empty() && class_ok(spec, t[0]) && m(rest, &t[1..]),
                };
            }
        }
        match p[0] {
            '*' => false, // stray star
            '.' if p.len() > 1 && p[1] == '*' => {
                // .* — try consuming 0..n chars
                let rest = &p[2..];
                if rest.is_empty() {
                    return true;
                }
                for skip in 0..=t.len() {
                    if m(rest, &t[skip..]) {
                        return true;
                    }
                }
                false
            }
            c if p.len() > 1 && p[1] == '*' => {
                // x*
                if !t.is_empty() && (t[0] == c || c == '.') && m(p, &t[1..]) {
                    return true;
                }
                m(&p[2..], t)
            }
            c if p.len() > 1 && p[1] == '+' => {
                if t.is_empty() || (t[0] != c && c != '.') {
                    return false;
                }
                for skip in 1..=t.len() {
                    if m(&p[2..], &t[skip..]) {
                        return true;
                    }
                }
                false
            }
            '\\' if p.len() > 1 => {
                // \d \w \s
                let cls = p[1];
                if t.is_empty() {
                    return false;
                }
                let ok = match cls {
                    'd' => t[0].is_ascii_digit(),
                    'w' => t[0].is_alphanumeric() || t[0] == '_',
                    's' => t[0].is_whitespace(),
                    c => t[0] == c,
                };
                ok && m(&p[2..], &t[1..])
            }
            '^' => m(&p[1..], t),
            '$' if p.len() == 1 => t.is_empty(),
            c => !t.is_empty() && t[0] == c && m(&p[1..], &t[1..]),
        }
    }
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    m(&p, &t)
}

fn pattern_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "compile" => {
            let pat = sv(vm, args[0]).unwrap_or_default();
            Some(Some(host(
                vm,
                "Ljava/util/regex/Pattern;",
                HostState::Regex(pat),
            )))
        }
        "matches" => {
            if args.len() == 1 {
                // instance: matcher already bound
                return Some(Some(V::I32(0)));
            }
            let pat = sv(vm, args[0]).unwrap_or_default();
            let t = sv(vm, args[1]).unwrap_or_default();
            Some(Some(V::I32(
                (full_match(&pat, &t) || literal_match(&pat, &t)) as i32,
            )))
        }
        "matcher" => {
            let h = vm.alloc_host("Ljava/util/regex/Matcher;", HostState::Slot(args[1]));
            if let V::Ref(ph) = args[0] {
                pseudo_set(vm, h, P_RX_PATTERN, V::Ref(ph));
                if let Some(pat) = s(vm, ph) {
                    let pv = jstr(vm, &pat);
                    pseudo_set(vm, h, P_ACTION, pv);
                }
            }
            Some(Some(V::Ref(h)))
        }
        "pattern" | "toString" => {
            let t = s(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            Some(Some(jstr(vm, &t)))
        }
        "split" => {
            let pat = s(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            let t = sv(vm, args[1]).unwrap_or_default();
            let lim = args.get(2).map(|v| i32v(*v)).unwrap_or(0);
            let parts: Vec<V> = rx::regex_split(&pat, &t, lim)
                .into_iter()
                .map(|x| jstr(vm, &x))
                .collect();
            Some(Some(arr(vm, STRING, parts)))
        }
        "quote" => Some(args.first().copied()),
        _ => None,
    }
}

// Matcher state pseudo-fields (`P_*` sentinels live in mod.rs): the
// last match's group spans, the match region, and find()'s resume point.
const P_RX_SPANS: u64 = 0xFFFD_FEF4;
const P_RX_LO: u64 = 0xFFFD_FEF5;
const P_RX_HI: u64 = 0xFFFD_FEF6;
const P_RX_FROM: u64 = 0xFFFD_FEF7;
const P_RX_APPEND_POS: u64 = 0xFFFD_FEF8;
const P_RX_PATTERN: u64 = 0xFFFD_FE60;

/// Persist a search result on the matcher: `Ref(0)` = searched, no
/// match; `Ref([I)` = flat slot array `[g0s, g0e, g1s, g1e, …]`, -1 for
/// a group that did not participate.
fn rx_store(vm: &mut Vm, h: u32, m: Option<Vec<Option<usize>>>) {
    match m {
        None => pseudo_set(vm, h, P_RX_SPANS, V::Ref(0)),
        Some(s) => {
            let flat: Vec<V> = s
                .iter()
                .map(|o| V::I32(o.map(|x| x as i32).unwrap_or(-1)))
                .collect();
            let a = arr(vm, "I", flat);
            pseudo_set(vm, h, P_RX_SPANS, a);
        }
    }
}

/// The stored span array, or None when no search ran yet.
fn rx_spans(vm: &Vm, h: u32) -> Option<Vec<i32>> {
    match pseudo_get(vm, h, P_RX_SPANS)? {
        V::Ref(0) => None,
        V::Ref(a) => match vm.heap.get(a) {
            Some(Obj::Array { data, .. }) => Some(data.iter().map(|v| i32v(*v)).collect()),
            _ => None,
        },
        _ => None,
    }
}

fn append_to_strbuf(vm: &mut Vm, mut h: u32, add: &str) {
    for _ in 0..4 {
        if matches!(
            vm.heap.get(h),
            Some(Obj::Host {
                state: HostState::StrBuf(_),
                ..
            })
        ) {
            break;
        }
        match pseudo_get(vm, h, P_DATA) {
            Some(V::Ref(next)) if next != h => h = next,
            _ => break,
        }
    }
    if let Some(Obj::Host {
        state: HostState::StrBuf(buf),
        ..
    }) = vm.heap.get_mut(h)
    {
        buf.push_str(add);
    }
}

fn rx_expand_replacement(t: &[char], m: &[Option<usize>], rep: &str) -> String {
    let mut out: Vec<char> = Vec::new();
    let rep_chars: Vec<char> = rep.chars().collect();
    let mut i = 0;
    while i < rep_chars.len() {
        if rep_chars[i] == '$' && i + 1 < rep_chars.len() {
            if rep_chars[i + 1] == '{' {
                if let Some(close) = rep_chars[i + 2..].iter().position(|c| *c == '}') {
                    let name: String = rep_chars[i + 2..i + 2 + close].iter().collect();
                    if let Ok(g) = name.parse::<usize>() {
                        if 2 * g + 1 < m.len() {
                            if let (Some(a), Some(b)) = (m[2 * g], m[2 * g + 1]) {
                                out.extend_from_slice(&t[a..b]);
                            }
                        }
                    }
                    i += 3 + close;
                    continue;
                }
            } else if rep_chars[i + 1].is_ascii_digit() {
                let mut j = i + 1;
                while j < rep_chars.len() && rep_chars[j].is_ascii_digit() {
                    j += 1;
                }
                let mut k = j;
                loop {
                    let g: usize = rep_chars[i + 1..k]
                        .iter()
                        .collect::<String>()
                        .parse()
                        .unwrap_or(usize::MAX);
                    if 2 * g + 1 < m.len() || k <= i + 2 {
                        if 2 * g + 1 < m.len() {
                            if let (Some(a), Some(b)) = (m[2 * g], m[2 * g + 1]) {
                                out.extend_from_slice(&t[a..b]);
                            }
                        }
                        out.extend_from_slice(&rep_chars[k..j]);
                        break;
                    }
                    k -= 1;
                }
                i = j;
                continue;
            }
        }
        out.push(rep_chars[i]);
        i += 1;
    }
    out.into_iter().collect()
}

fn matcher_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    let text = slot_of(vm, h).and_then(|v| sv(vm, v)).unwrap_or_default();
    let t: Vec<char> = text.chars().collect();
    let pat = pseudo_get(vm, h, P_ACTION)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    let lo = pseudo_get(vm, h, P_RX_LO)
        .map(|v| i32v(v).max(0) as usize)
        .unwrap_or(0);
    let hi = pseudo_get(vm, h, P_RX_HI)
        .map(|v| i32v(v).max(0) as usize)
        .unwrap_or(t.len());
    let rx = || Rx::compile(&pat).ok();
    Ok(match name {
        "matches" => {
            let m = rx().and_then(|rx| rx.matches(&t, lo, hi));
            let found = m.is_some() || literal_match(&pat, &text);
            rx_store(vm, h, m);
            Some(Some(V::I32(found as i32)))
        }
        "lookingAt" => {
            let m = rx().and_then(|rx| rx.looking_at(&t, lo, lo, hi));
            let found = m.is_some() || literal_match(&pat, &text);
            rx_store(vm, h, m);
            Some(Some(V::I32(found as i32)))
        }
        "find" => {
            let from = if args.len() > 1 {
                i32v(args[1]).max(0) as usize
            } else {
                pseudo_get(vm, h, P_RX_FROM)
                    .map(|v| i32v(v).max(0) as usize)
                    .unwrap_or(lo)
            };
            let m = rx().and_then(|rx| rx.find(&t, lo, from, hi));
            let found = m.is_some() || (!pat.is_empty() && text.contains(&pat));
            if let Some(s) = &m {
                let st = s[0].unwrap_or(0) as i32;
                let en = s[1].unwrap_or(0) as i32;
                // Java resumes after the match; empty matches advance 1.
                pseudo_set(vm, h, P_RX_FROM, V::I32(if en > st { en } else { en + 1 }));
            }
            rx_store(vm, h, m);
            Some(Some(V::I32(found as i32)))
        }
        "group" => {
            let i = i32v(*args.get(1).unwrap_or(&V::I32(0))).max(0) as usize;
            let chars: Vec<char> = text.chars().collect();
            let out = match rx_spans(vm, h) {
                Some(sp) if 2 * i + 1 < sp.len() && sp[2 * i] >= 0 => {
                    let (a, b) = (sp[2 * i] as usize, sp[2 * i + 1] as usize);
                    jstr(
                        vm,
                        &chars[a.min(chars.len())..b.min(chars.len())]
                            .iter()
                            .collect::<String>(),
                    )
                }
                _ => V::Ref(0),
            };
            Some(Some(out))
        }
        "groupCount" => {
            let n = rx().map(|rx| rx.ngroups()).unwrap_or(0) as i32;
            Some(Some(V::I32(n)))
        }
        "start" | "end" => {
            let i = i32v(*args.get(1).unwrap_or(&V::I32(0))).max(0) as usize;
            let v = match rx_spans(vm, h) {
                Some(sp) if 2 * i + 1 < sp.len() => {
                    sp[if name == "start" { 2 * i } else { 2 * i + 1 }]
                }
                _ => -1,
            };
            Some(Some(V::I32(v)))
        }
        "region" => {
            let a = i32v(*args.get(1).unwrap_or(&V::I32(0))).max(0);
            let b = i32v(*args.get(2).unwrap_or(&V::I32(0))).max(0);
            pseudo_set(vm, h, P_RX_LO, V::I32(a));
            pseudo_set(vm, h, P_RX_HI, V::I32(b));
            Some(Some(args[0]))
        }
        "regionStart" => Some(Some(V::I32(lo as i32))),
        "regionEnd" => Some(Some(V::I32(hi as i32))),
        "replaceAll" | "replaceFirst" => {
            let rep = sv(vm, args[1]).unwrap_or_default();
            let out = if let Some(rx) = rx() {
                rx_replace(&rx, &t, &rep, name == "replaceFirst")
            } else if pat.is_empty() {
                text.clone()
            } else if name == "replaceFirst" {
                text.replacen(&pat, &rep, 1)
            } else {
                text.replace(&pat, &rep)
            };
            Some(Some(jstr(vm, &out)))
        }
        "quoteReplacement" => Some(args.first().copied()),
        "reset" => {
            pseudo_set(vm, h, P_RX_APPEND_POS, V::I32(0));
            Some(Some(args[0]))
        }
        "usePattern" => {
            match args.get(1) {
                Some(V::Ref(0)) | None => {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        "Pattern cannot be null",
                    ));
                }
                Some(&v) => {
                    pseudo_set(vm, h, P_RX_PATTERN, v);
                    if let Some(p2) = sv(vm, v) {
                        let pv = jstr(vm, &p2);
                        pseudo_set(vm, h, P_ACTION, pv);
                    }
                }
            }
            Some(Some(args[0]))
        }
        "useAnchoringBounds" | "useTransparentBounds" => Some(Some(args[0])),
        "appendReplacement" => {
            let spans = rx_spans(vm, h);
            let pos = pseudo_get(vm, h, P_RX_APPEND_POS)
                .map(|v| i32v(v).max(0) as usize)
                .unwrap_or(lo);
            if let (Some(sp), Some(V::Ref(sb)), Some(rep)) = (
                spans,
                args.get(1).copied(),
                args.get(2).copied().and_then(|v| sv(vm, v)),
            ) {
                let ms = sp.first().copied().unwrap_or(-1);
                let me = sp.get(1).copied().unwrap_or(-1);
                if ms >= 0 && me >= ms {
                    let (ms, me) = (ms as usize, me as usize);
                    let before: String = t[pos.min(t.len())..ms.min(t.len())].iter().collect();
                    let mut m: Vec<Option<usize>> = Vec::new();
                    for ab in sp.as_chunks::<2>().0 {
                        if ab[0] >= 0 && ab[1] >= 0 {
                            m.push(Some(ab[0] as usize));
                            m.push(Some(ab[1] as usize));
                        } else {
                            m.push(None);
                            m.push(None);
                        }
                    }
                    let expanded = rx_expand_replacement(&t, &m, &rep);
                    append_to_strbuf(vm, sb, &(before + &expanded));
                    pseudo_set(vm, h, P_RX_APPEND_POS, V::I32(me as i32));
                }
            }
            Some(Some(args[0]))
        }
        "appendTail" => {
            if let Some(V::Ref(sb)) = args.get(1).copied() {
                let pos = pseudo_get(vm, h, P_RX_APPEND_POS)
                    .map(|v| i32v(v).max(0) as usize)
                    .unwrap_or(lo);
                let tail: String = t[pos.min(t.len())..].iter().collect();
                append_to_strbuf(vm, sb, &tail);
            }
            Some(Some(args[1]))
        }
        "pattern" => {
            let out = pseudo_get(vm, h, P_RX_PATTERN).unwrap_or(V::Ref(0));
            Some(Some(out))
        }
        "requireEnd" | "hasAnchoringBounds" | "hasTransparentBounds" => Some(Some(V::I32(0))),
        "namedGroups" => Some(Some(host(vm, "Ljava/util/Set;", HostState::List(vec![])))),
        _ => None,
    })
}

/// `Matcher.replaceAll/First` over real match spans, expanding `$g` and
/// `${g}` references in the replacement (Java semantics minus quoting —
/// callers pass `quoteReplacement` output through already).
pub(crate) fn rx_replace(rx: &Rx, t: &[char], rep: &str, first_only: bool) -> String {
    let mut out: Vec<char> = Vec::new();
    let mut pos = 0usize;
    let hi = t.len();
    while let Some(m) = rx.find(t, 0, pos, hi) {
        let (ms, me) = (m[0].unwrap_or(pos), m[1].unwrap_or(pos));
        out.extend_from_slice(&t[pos..ms]);
        out.extend(rx_expand_replacement(t, &m, rep).chars());
        if first_only {
            pos = me;
            break;
        }
        pos = if me > ms {
            me
        } else {
            // Zero-width match: the char it sits on is unmatched text —
            // emit it before advancing past it (Java emits it through
            // the following `t[pos..ms]` region).
            if me < hi {
                out.push(t[me]);
            }
            me + 1
        };
        if pos > hi {
            pos = hi;
            break;
        }
    }
    if pos <= hi {
        out.extend_from_slice(&t[pos.min(hi)..]);
    }
    out.into_iter().collect()
}

// ---------------------------------------------------------------------
// printf-style % formatting

pub(crate) fn simple_format(vm: &mut Vm, fmt: &str, args: &[V]) -> String {
    let mut out = String::new();
    let mut chars = fmt.chars().peekable();
    let mut i = 0usize;
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'%') {
            chars.next();
            out.push('%');
            continue;
        }
        if chars.peek() == Some(&'n') {
            chars.next();
            out.push('\n');
            continue;
        }
        // flags/width/precision, ending at the conversion letter itself
        let mut spec = String::new();
        let conv = loop {
            let Some(c2) = chars.next() else {
                break 's';
            };
            if c2.is_ascii_alphabetic() {
                break c2;
            }
            spec.push(c2);
        };
        // Java's positional form is `%<index>$<conversion>`. Preserve
        // the remaining flags/width after stripping that prefix; simple
        // sequential `%s` keeps consuming arguments in order.
        let mut arg_i = None;
        let mut width_spec = spec.as_str();
        if let Some(dollar) = spec.find('$') {
            let pos = &spec[..dollar];
            if !pos.is_empty() && pos.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(n) = pos.parse::<usize>() {
                    arg_i = n.checked_sub(1);
                    width_spec = &spec[dollar + 1..];
                }
            }
        }
        let (v, consumed) = if let Some(ai) = arg_i {
            (args.get(ai).copied().unwrap_or(V::Ref(0)), false)
        } else {
            (args.get(i).copied().unwrap_or(V::Ref(0)), true)
        };
        if consumed {
            i += 1;
        }
        let body = match conv {
            'd' | 'x' | 'X' | 'o' => {
                let n = i64v(match v {
                    V::Ref(h) => slot_of(vm, h).unwrap_or(v),
                    _ => v,
                });
                let width = width_spec
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<usize>()
                    .unwrap_or(0);
                // Java formats negative Byte/Short/Integer/Long values as
                // unsigned at their type width. Narrow host wrappers carry
                // their type in the descriptor; primitive slots default to
                // the platform integer width.
                let bits = match v {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host { desc, .. }) => match desc.as_str() {
                            "Ljava/lang/Byte;" => 8,
                            "Ljava/lang/Short;" => 16,
                            "Ljava/lang/Integer;" => 32,
                            _ => 64,
                        },
                        _ => 64,
                    },
                    _ => 32,
                };
                let mask = if bits == 64 {
                    u64::MAX
                } else {
                    (1u64 << bits) - 1
                };
                let u = (n as u64) & mask;
                match conv {
                    'x' => format!("{u:0width$x}"),
                    'X' => format!("{u:0width$X}"),
                    'o' => format!("{u:0width$o}"),
                    _ => format!("{n:0width$}"),
                }
            }
            'f' | 'e' | 'g' | 'a' => {
                let f = f64v(match v {
                    V::Ref(h) => slot_of(vm, h).unwrap_or(v),
                    _ => v,
                });
                // honor ".N" precision
                let prec = width_spec
                    .rsplit('.')
                    .next()
                    .and_then(|s| s.parse::<usize>().ok());
                match (conv, prec) {
                    ('f', Some(p)) => format!("{f:.p$}"),
                    ('f', None) => format!("{f:.6}"),
                    ('e', _) => format!("{f:e}"),
                    _ => fmt_f64(f),
                }
            }
            'c' => char::from_u32(i32v(v) as u32)
                .map(|c| c.to_string())
                .unwrap_or_default(),
            'b' | 'B' => (!is_null(v) && i32v(v) != 0).to_string(),
            's' | 'S' | 'h' | 'H' => {
                let t = v_to_s(vm, v);
                if conv.is_uppercase() {
                    t.to_uppercase()
                } else {
                    t
                }
            }
            't' | 'T' => {
                chars.next(); // eat date suffix char
                "0".to_string()
            }
            _ => v_to_s(vm, v),
        };
        out.push_str(&body);
    }
    out
}

fn parse_date_pattern(pat: &str, text: &str) -> Option<i64> {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.trim().chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut y, mut mo, mut d, mut h, mut mi, mut sec, mut milli) = (1970, 1, 1, 0, 0, 0, 0);
    let (mut h12, mut pm, mut tzoff) = (false, false, 0i64);
    while pi < p.len() {
        let c = p[pi];
        if c == '\'' {
            pi += 1;
            while pi < p.len() && p[pi] != '\'' {
                if t.get(ti) != Some(&p[pi]) {
                    return None;
                }
                pi += 1;
                ti += 1;
            }
            pi += 1;
            continue;
        }
        if !c.is_ascii_alphabetic() {
            if t.get(ti) != Some(&c) {
                return None;
            }
            pi += 1;
            ti += 1;
            continue;
        }
        let mut n = 1;
        while pi + n < p.len() && p[pi + n] == c {
            n += 1;
        }
        let next_numeric = p
            .get(pi + n)
            .is_some_and(|nc| nc.is_ascii_alphabetic() && *nc != '\'');
        let start = ti;
        let limit = if next_numeric { n } else { usize::MAX };
        while ti < t.len() && t[ti].is_ascii_digit() && ti - start < limit {
            ti += 1;
        }
        if ti == start {
            return None;
        }
        if c == 'a' {
            let word: String = t[ti..t.len().min(ti + 2)].iter().collect();
            if word.eq_ignore_ascii_case("am") || word.eq_ignore_ascii_case("pm") {
                pm = word.eq_ignore_ascii_case("pm");
                ti += 2;
                pi += n;
                continue;
            }
            return None;
        }
        if matches!(c, 'X' | 'x' | 'z') {
            let rest: String = t[ti..].iter().collect();
            if rest.starts_with('Z')
                || rest.to_ascii_uppercase().starts_with("UTC")
                || rest.to_ascii_uppercase().starts_with("GMT")
            {
                ti += if rest.starts_with('Z') { 1 } else { 3 };
            } else if matches!(rest.as_bytes().first(), Some(b'+') | Some(b'-')) {
                let sign = if rest.starts_with('-') { -1 } else { 1 };
                let digits: String = rest[1..]
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .take(4)
                    .collect();
                if digits.len() < 2 {
                    return None;
                }
                let hh: i64 = digits[..2].parse().ok()?;
                let mm: i64 = if digits.len() >= 4 {
                    digits[2..4].parse().ok()?
                } else {
                    0
                };
                tzoff = sign * (hh * 3_600_000 + mm * 60_000);
                ti += 1 + rest[1..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == ':')
                    .count();
            } else {
                return None;
            }
            pi += n;
            continue;
        }
        if c == 'M' && n >= 3 {
            let word: String = t[ti..t.len().min(ti + 3)]
                .iter()
                .collect::<String>()
                .to_ascii_lowercase();
            let names = [
                "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
            ];
            let idx = names.iter().position(|m| *m == word)?;
            mo = idx as i64 + 1;
            ti += 3;
            pi += n;
            continue;
        }
        let v: i64 = t[start..ti].iter().collect::<String>().parse().ok()?;
        match c {
            'y' => {
                y = if n == 2 && v < 100 {
                    let now = crate::jdk::time::ms_fields(
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis() as i64,
                    )
                    .0;
                    let pivot = now - 80;
                    v + if pivot % 100 <= v {
                        (pivot / 100) * 100
                    } else {
                        (pivot / 100 + 1) * 100
                    }
                } else {
                    v
                }
            }
            'M' => mo = v,
            'd' | 'D' => d = v,
            'H' | 'k' => h = v,
            'h' | 'K' => {
                h = v;
                h12 = true;
            }
            'm' => mi = v,
            's' => sec = v,
            'S' => milli = v,
            _ => {}
        }
        pi += n;
    }
    (1..=12).contains(&mo).then(|| {
        if h12 {
            h %= 12;
            if pm {
                h += 12;
            }
        }
        crate::jdk::time::days_from_civil(y, mo, d) * 86_400_000
            + h * 3_600_000
            + mi * 60_000
            + sec * 1000
            + milli
            - tzoff
    })
}

// ---------------------------------------------------------------------
// java.text.Format family

fn format_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    fn set_pattern(vm: &mut Vm, this: u32, pat: String) {
        if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
            *state = HostState::StrBuf(pat);
        }
    }
    fn pattern_of(vm: &Vm, this: u32) -> Option<String> {
        match vm.heap.get(this) {
            Some(Obj::Host {
                state: HostState::StrBuf(p),
                ..
            }) if !p.is_empty() => Some(p.clone()),
            _ => None,
        }
    }
    fn numeric_arg(vm: &Vm, v: V) -> Option<f64> {
        match v {
            V::F64(f) => Some(f),
            V::F32(f) => Some(f as f64),
            V::I64(i) => Some(i as f64),
            V::I32(i) => Some(i as f64),
            V::Ref(h) if h != 0 => match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Slot(inner),
                    ..
                }) => numeric_arg(vm, *inner),
                _ => None,
            },
            _ => None,
        }
    }
    fn decimal_pattern(p: &str) -> bool {
        p.contains('#') || p.contains('@')
    }
    fn trim_frac(mut s: String, min_frac: usize) -> String {
        if s.contains('.') {
            while s.ends_with('0') && s.rsplit('.').next().is_some_and(|f| f.len() > min_frac) {
                s.pop();
            }
            if s.ends_with('.') && min_frac == 0 {
                s.pop();
            }
        }
        s
    }
    fn format_decimal(p: &str, x: f64) -> String {
        let positive = p.split(';').next().unwrap_or(p);
        if positive.contains('@') {
            let max_sig = positive
                .chars()
                .filter(|c| matches!(c, '@' | '#'))
                .count()
                .max(1) as i32;
            if x == 0.0 || !x.is_finite() {
                return format!("{x}");
            }
            if positive.contains('E') {
                let exp = x.abs().log10().floor() as i32;
                let mant = x / 10f64.powi(exp);
                let mut m = format!("{:.prec$}", mant, prec = (max_sig - 1).max(0) as usize);
                m = trim_frac(m, 0);
                return format!("{m}E{exp}");
            }
            let exp = x.abs().log10().floor() as i32;
            let frac = (max_sig - 1 - exp).max(0) as usize;
            trim_frac(format!("{x:.frac$}"), 0)
        } else {
            let frac_spec = positive
                .split('.')
                .nth(1)
                .unwrap_or("")
                .split('E')
                .next()
                .unwrap_or("");
            let max_frac = frac_spec.chars().filter(|c| matches!(c, '0' | '#')).count();
            let min_frac = frac_spec.chars().filter(|c| *c == '0').count();
            if max_frac == 0 {
                format!("{x:.0}")
            } else {
                trim_frac(format!("{x:.max_frac$}"), min_frac)
            }
        }
    }
    match name {
        "<init>" => {
            if let (Some(V::Ref(this)), Some(pat)) = (
                args.first().copied(),
                args.get(1)
                    .and_then(|v| sv(vm, *v))
                    .filter(|p| !p.is_empty()),
            ) {
                set_pattern(vm, this, pat);
            }
            Some(None)
        }
        "format" => {
            // SimpleDateFormat.format(Date) — honor the constructor's
            // pattern; undecorated placeholders fall back to ISO-ish text.
            let date_formatter = match args.first().copied() {
                Some(V::Ref(this)) => match vm.heap.get(this) {
                    Some(Obj::Host { desc, .. }) => desc_is_a(desc, "Ljava/text/DateFormat;"),
                    _ => false,
                },
                _ => false,
            };
            if let Some(ms) = args.get(1).and_then(|v| match v {
                V::Ref(h) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Millis(m),
                        ..
                    }) => Some(*m),
                    Some(Obj::Host {
                        state: HostState::Slot(V::I64(m)),
                        ..
                    }) if date_formatter => Some(*m),
                    Some(Obj::Host {
                        state: HostState::Slot(V::I32(m)),
                        ..
                    }) if date_formatter => Some(i64::from(*m)),
                    _ => None,
                },
                _ => None,
            }) {
                let text = match args.first().copied() {
                    Some(V::Ref(this)) => pattern_of(vm, this)
                        .map(|p| crate::jdk::view::clock_pattern(&p, ms))
                        .unwrap_or_else(|| crate::jdk::time::date_to_string(ms)),
                    _ => crate::jdk::time::date_to_string(ms),
                };
                Some(Some(jstr(vm, &text)))
            } else {
                let value = numeric_arg(vm, *args.get(1).unwrap_or(&V::Ref(0)));
                let pat = match args.first().copied() {
                    Some(V::Ref(this)) => pattern_of(vm, this),
                    _ => None,
                };
                let t = match (pat.as_deref(), value) {
                    (Some(p), Some(x)) if decimal_pattern(p) => format_decimal(p, x),
                    _ => v_to_s(vm, *args.get(1).unwrap_or(&V::Ref(0))),
                };
                Some(Some(jstr(vm, &t)))
            }
        }
        "parse" => {
            let t = sv(vm, *args.get(1).unwrap_or(&V::Ref(0))).unwrap_or_default();
            let numeric_fmt = match args.first().copied() {
                Some(V::Ref(this)) => {
                    pattern_of(vm, this).as_deref().is_some_and(decimal_pattern)
                        || class_of(vm, V::Ref(this)).contains("NumberFormat")
                        || class_of(vm, V::Ref(this)).contains("DecimalFormat")
                }
                _ => false,
            };
            if numeric_fmt {
                let n = t.trim().parse::<f64>().unwrap_or(0.0);
                return Some(Some(host(
                    vm,
                    "Ljava/lang/Double;",
                    HostState::Slot(V::F64(n)),
                )));
            }
            let ms = match args.first().copied() {
                Some(V::Ref(this)) => pattern_of(vm, this)
                    .and_then(|p| parse_date_pattern(&p, &t))
                    .unwrap_or_else(|| crate::jdk::time::parse_date(&t)),
                _ => crate::jdk::time::parse_date(&t),
            };
            Some(Some(host(vm, "Ljava/util/Date;", HostState::Millis(ms))))
        }
        "applyPattern" | "applyLocalizedPattern" => {
            if let (Some(V::Ref(this)), Some(pat)) = (
                args.first().copied(),
                args.get(1)
                    .and_then(|v| sv(vm, *v))
                    .filter(|p| !p.is_empty()),
            ) {
                set_pattern(vm, this, pat);
            }
            Some(None)
        }
        "setLenient"
        | "setTimeZone"
        | "setCalendar"
        | "setNumberFormat"
        | "setDateFormatSymbols" => Some(None),
        "toPattern" | "toLocalizedPattern" => Some(Some(match args.first().copied() {
            Some(V::Ref(this)) => pattern_of(vm, this)
                .map(|p| jstr(vm, &p))
                .unwrap_or_else(|| jstr(vm, "")),
            _ => jstr(vm, ""),
        })),
        "getTimeZone" => Some(Some(host(
            vm,
            "Ljava/util/TimeZone;",
            HostState::StrBuf("UTC".into()),
        ))),
        "getCalendar" | "clone" => Some(Some(args[0])),
        "isLenient" => Some(Some(V::I32(1))),
        "getDateInstance"
        | "getTimeInstance"
        | "getDateTimeInstance"
        | "getInstance"
        | "getNumberInstance"
        | "getIntegerInstance"
        | "getCurrencyInstance"
        | "getPercentInstance" => {
            let desc = if class == "Ljava/text/NumberFormat;"
                || matches!(
                    name,
                    "getNumberInstance"
                        | "getIntegerInstance"
                        | "getCurrencyInstance"
                        | "getPercentInstance"
                ) {
                "Ljava/text/DecimalFormat;"
            } else {
                "Ljava/text/SimpleDateFormat;"
            };
            Some(Some(host(vm, desc, HostState::Empty)))
        }
        "getAvailableLocales" => Some(Some(arr(vm, "Ljava/util/Locale;", vec![]))),
        "getDecimalSeparator" => Some(Some(V::I32('.' as i32))),
        "getGroupingSeparator" => Some(Some(V::I32(',' as i32))),
        "get2DigitYearStart" | "set2DigitYearStart" => Some(Some(V::Ref(0))),
        "parseObject" => Some(Some(V::Ref(0))),
        _ => None,
    }
}

// ---------------------------------------------------------------------
// org.json — JSONObject on a Map host, JSONArray on a List host, with a
// small recursive-descent parser for `new JSONObject(String)` / toString.

fn json_ws(b: &[char], mut i: usize) -> usize {
    while i < b.len() && b[i].is_whitespace() {
        i += 1;
    }
    i
}

fn json_string(b: &[char], mut i: usize) -> Option<(String, usize)> {
    let mut s = String::new();
    while i < b.len() && b[i] != '"' {
        if b[i] == '\\' && i + 1 < b.len() {
            s.push(match b[i + 1] {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                c => c,
            });
            i += 2;
        } else {
            s.push(b[i]);
            i += 1;
        }
    }
    Some((s, i + 1))
}

fn json_value(vm: &mut Vm, b: &[char], i: &mut usize, depth: u32) -> Option<V> {
    // Host-side recursion on untrusted text: cap nesting so a deep
    // `[[[[...` can't exhaust the native stack past the guest budget.
    if depth > 128 {
        return None;
    }
    *i = json_ws(b, *i);
    match *b.get(*i)? {
        '{' => {
            *i += 1;
            let hv = host(vm, "Lorg/json/JSONObject;", HostState::Map(vec![]));
            let V::Ref(h) = hv else { return None };
            loop {
                *i = json_ws(b, *i);
                match *b.get(*i)? {
                    '}' => {
                        *i += 1;
                        return Some(hv);
                    }
                    '"' => {
                        let (k, n) = json_string(b, *i + 1)?;
                        *i = json_ws(b, n);
                        if b.get(*i) != Some(&':') {
                            return None;
                        }
                        *i += 1;
                        let v = json_value(vm, b, i, depth + 1)?;
                        let kv = jstr(vm, &k);
                        map_put(vm, h, kv, v);
                        *i = json_ws(b, *i);
                        if b.get(*i) == Some(&',') {
                            *i += 1;
                        }
                    }
                    _ => return None,
                }
            }
        }
        '[' => {
            *i += 1;
            let hv = host(vm, "Lorg/json/JSONArray;", HostState::List(vec![]));
            let V::Ref(h) = hv else { return None };
            loop {
                *i = json_ws(b, *i);
                if b.get(*i) == Some(&']') {
                    *i += 1;
                    return Some(hv);
                }
                let v = json_value(vm, b, i, depth + 1)?;
                if let Some(l) = list_mut(vm, h) {
                    l.push(v);
                }
                *i = json_ws(b, *i);
                match b.get(*i)? {
                    ',' => *i += 1,
                    ']' => {
                        *i += 1;
                        return Some(hv);
                    }
                    _ => return None,
                }
            }
        }
        '"' => json_string(b, *i + 1).map(|(s, n)| {
            *i = n;
            jstr(vm, &s)
        }),
        c => {
            // number, true, false, null
            let start = *i;
            let mut end = *i;
            while end < b.len() && (b[end].is_ascii_alphanumeric() || ".-+eE".contains(b[end])) {
                end += 1;
            }
            let tok: String = b[start..end].iter().collect();
            *i = end;
            match tok.as_str() {
                // Box booleans as java.lang.Boolean mirrors — a bare
                // I32 stored into an Object[] canonicalizes to null
                // and dumps as 0/1 instead of false/true.
                "true" => Some(host(vm, "Ljava/lang/Boolean;", HostState::Slot(V::I32(1)))),
                "false" => Some(host(vm, "Ljava/lang/Boolean;", HostState::Slot(V::I32(0)))),
                "null" | "null." | "" => Some(V::Ref(0)),
                _ => {
                    if c == '-' || c.is_ascii_digit() {
                        if let Ok(i) = tok.parse::<i64>() {
                            let (desc, v) = if i32::try_from(i).is_ok() {
                                ("Ljava/lang/Integer;", V::I32(i as i32))
                            } else {
                                ("Ljava/lang/Long;", V::I64(i))
                            };
                            Some(host(vm, desc, HostState::Slot(v)))
                        } else if let Ok(f) = tok.parse::<f64>() {
                            Some(host(vm, "Ljava/lang/Double;", HostState::Slot(V::F64(f))))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            }
        }
    }
}

/// A boxed primitive stored in a JSON container reads back as the
/// wrapped value for the numeric getters (`getBoolean`/`optInt`/…).
fn json_unbox(vm: &Vm, v: V) -> V {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Slot(inner),
                ..
            }) => *inner,
            _ => v,
        },
        x => x,
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn json_dump_v(vm: &Vm, v: V) -> String {
    json_dump_d(vm, v, 0)
}

fn json_dump_d(vm: &Vm, v: V, depth: u32) -> String {
    // Depth cap: a cyclic structure built with put() would otherwise
    // recurse until the host stack dies — real org.json throws
    // StackOverflowError; degrading the cycle to null keeps the host up.
    if depth > 64 {
        return "null".into();
    }
    match v {
        V::Ref(0) => "null".into(),
        V::Ref(h) => {
            // Mirrored java.lang.String instances are not Obj::Str, but
            // they are still JSON string values.
            let as_string = match vm.heap.get(h) {
                Some(Obj::Str(s)) => Some(s.clone()),
                Some(Obj::Host { desc, .. }) if desc == "Ljava/lang/String;" => sv(vm, V::Ref(h)),
                _ => None,
            };
            if let Some(text) = as_string {
                return format!("\"{}\"", json_escape(&text));
            }
            match vm.heap.get(h) {
                Some(Obj::Host {
                    desc,
                    state: HostState::Slot(v),
                    ..
                }) if desc == "Ljava/lang/Boolean;" => {
                    if matches!(v, V::I32(0)) {
                        "false".into()
                    } else {
                        "true".into()
                    }
                }
                Some(Obj::Host {
                    desc,
                    state: HostState::Slot(v),
                    ..
                }) if matches!(
                    desc.as_str(),
                    "Ljava/lang/Byte;"
                        | "Ljava/lang/Short;"
                        | "Ljava/lang/Integer;"
                        | "Ljava/lang/Long;"
                        | "Ljava/lang/Float;"
                        | "Ljava/lang/Double;"
                ) =>
                {
                    fmt_v(*v)
                }
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => format!(
                    "{{{}}}",
                    m.iter()
                        .map(|(k, v)| {
                            let ks = sv(vm, *k).unwrap_or_default();
                            format!(
                                "\"{}\":{}",
                                json_escape(&ks),
                                json_dump_d(vm, *v, depth + 1)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                Some(Obj::Host {
                    state: HostState::List(l),
                    ..
                }) => format!(
                    "[{}]",
                    l.iter()
                        .map(|v| json_dump_d(vm, *v, depth + 1))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                _ => "null".into(),
            }
        }
        x => fmt_v(x),
    }
}

fn json_coerce_number(vm: &Vm, v: V, name: &str) -> V {
    let parsed = sv(vm, v);
    let string_num = parsed.as_deref().and_then(|s| s.parse::<f64>().ok());
    if name.ends_with("Int") {
        let out = match v {
            V::I32(i) => i,
            // Long.intValue is a narrowing integer conversion.
            V::I64(i) => i as i32,
            // Floating-point intValue clamps out-of-range values.
            V::F32(f) => f as i32,
            V::F64(f) => f as i32,
            _ => string_num.map(|f| f as i32).unwrap_or(0),
        };
        V::I32(out)
    } else if name.ends_with("Long") {
        let out = match v {
            V::I32(i) => i as i64,
            V::I64(i) => i,
            V::F32(f) => f as i64,
            V::F64(f) => f as i64,
            _ => string_num.map(|f| f as i64).unwrap_or(0),
        };
        V::I64(out)
    } else if name.ends_with("Double") {
        V::F64(string_num.unwrap_or_else(|| f64v(v)))
    } else {
        let truthy = parsed
            .as_deref()
            .map(|s| s.eq_ignore_ascii_case("true"))
            .unwrap_or_else(|| i64v(v) != 0);
        V::I32(truthy as i32)
    }
}

fn json_obj(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => return Ok(None),
    };
    Ok(match name {
        "<init>" => {
            if let Some(src) = args.get(1).and_then(|v| sv(vm, *v)) {
                let b: Vec<char> = src.chars().collect();
                let mut i = 0;
                if let Some(V::Ref(parsed)) = json_value(vm, &b, &mut i, 0) {
                    if let (Some(Obj::Host {
                        state: HostState::Map(src_m),
                        ..
                    }),) = (vm.heap.get(parsed),)
                    {
                        let pairs = src_m.clone();
                        if let Some(m) = map_mut(vm, h) {
                            *m = pairs;
                        }
                    }
                }
            }
            None
        }
        "put" | "accumulate" | "append" => {
            let mut v = args.get(2).copied().unwrap_or(V::Ref(0));
            // org.json stores the primitive overloads as boxed Number /
            // Boolean objects. Apps legitimately inspect them with
            // `instanceof Integer`, so raw dex primitives must not leak
            // into the container representation.
            let boxed = match (sig, v) {
                ("(Ljava/lang/String;I)Lorg/json/JSONObject;", V::I32(i)) => {
                    Some(("Ljava/lang/Integer;", V::I32(i)))
                }
                ("(Ljava/lang/String;J)Lorg/json/JSONObject;", V::I64(i)) => {
                    Some(("Ljava/lang/Long;", V::I64(i)))
                }
                ("(Ljava/lang/String;D)Lorg/json/JSONObject;", V::F64(f)) => {
                    Some(("Ljava/lang/Double;", V::F64(f)))
                }
                ("(Ljava/lang/String;Z)Lorg/json/JSONObject;", V::I32(i)) => {
                    Some(("Ljava/lang/Boolean;", V::I32(i)))
                }
                _ => None,
            };
            if let Some((desc, inner)) = boxed {
                v = host(vm, desc, HostState::Slot(inner));
            }
            map_put(vm, h, args[1], v);
            Some(V::Ref(h))
        }
        "get" | "opt" => match map_get(vm, h, args[1]) {
            Some(V::Ref(0)) => Some(json_null(vm)),
            v => v.or(Some(V::Ref(0))),
        },
        "getJSONObject" | "getJSONArray" | "optJSONObject" | "optJSONArray" => {
            let v = match map_get(vm, h, args[1]) {
                Some(V::Ref(0)) => json_null(vm),
                Some(v) => v,
                None => V::Ref(0),
            };
            let want_arr = name.ends_with("JSONArray");
            let is_null = matches!(v, V::Ref(0)) || matches!(v, V::Ref(vh) if vh == vm.json_null_h);
            let matches_type = matches!(v, V::Ref(vh) if vh != 0 && matches!(
                vm.heap.get(vh),
                Some(Obj::Host { desc, .. })
                    if (want_arr && desc == "Lorg/json/JSONArray;")
                        || (!want_arr && desc == "Lorg/json/JSONObject;")
            ));
            if matches_type {
                Some(v)
            } else if name.starts_with("opt") {
                Some(V::Ref(0))
            } else {
                let key = sv(vm, args[1]).unwrap_or_default();
                let why = if is_null {
                    format!("Value null at {key} is not an object")
                } else {
                    format!("Value at {key} has the wrong type")
                };
                return Err(vm.throw_builtin("Lorg/json/JSONException;", &why));
            }
        }
        "getString" | "optString" | "getName" => {
            let v = map_get(vm, h, args[1]);
            Some(match v {
                Some(x) => {
                    let t = v_to_s(vm, x);
                    jstr(vm, &t)
                }
                None if name == "optString" => jstr(
                    vm,
                    &args.get(2).and_then(|d| sv(vm, *d)).unwrap_or_default(),
                ),
                None => {
                    let key = sv(vm, args[1]).unwrap_or_default();
                    return Err(vm.throw_builtin(
                        "Lorg/json/JSONException;",
                        &format!("No value for {key}"),
                    ));
                }
            })
        }
        "getInt" | "optInt" | "getLong" | "optLong" | "getDouble" | "optDouble" | "getBoolean"
        | "optBoolean" => match map_get(vm, h, args[1]) {
            Some(v) if !matches!(v, V::Ref(0)) => {
                Some(json_coerce_number(vm, json_unbox(vm, v), name))
            }
            _ if name.starts_with('o') => Some(args.get(2).copied().unwrap_or(V::I32(0))),
            _ => {
                let key = sv(vm, args[1]).unwrap_or_default();
                return Err(
                    vm.throw_builtin("Lorg/json/JSONException;", &format!("No value for {key}"))
                );
            }
        },
        "has" | "isNull" => {
            let has = map_get(vm, h, args[1]);
            Some(V::I32(
                (if name == "has" {
                    has.is_some()
                } else {
                    has.map(|v| matches!(v, V::Ref(0))).unwrap_or(true)
                }) as i32,
            ))
        }
        "remove" => Some(map_remove(vm, h, args[1]).unwrap_or(V::Ref(0))),
        "length" => Some(V::I32(map_len(vm, h) as i32)),
        "keys" => {
            let ks: Vec<V> = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.iter().map(|(k, _)| *k).collect(),
                _ => vec![],
            };
            Some(V::Ref(vm.alloc_host(
                "Ljava/util/Iterator;",
                HostState::Iter(std::rc::Rc::new(ks), 0),
            )))
        }
        "names" => {
            let ks: Vec<V> = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.iter().map(|(k, _)| *k).collect(),
                _ => vec![],
            };
            Some(V::Ref(
                vm.alloc_host("Lorg/json/JSONArray;", HostState::List(ks)),
            ))
        }
        "toString" | "toStringInt" => Some(jstr(vm, &json_dump_v(vm, V::Ref(h)))),
        _ => return Ok(None),
    }
    .map(Some))
}

fn json_arr(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => return None,
    };
    match name {
        "<init>" => {
            // JSONArray(String) parses the source; JSONArray(Collection)
            // copies elements. Both land in the object's List state.
            match args.get(1).copied() {
                Some(v) if !matches!(v, V::Ref(0)) => {
                    if let Some(src) = sv(vm, v) {
                        let b: Vec<char> = src.chars().collect();
                        let mut i = 0;
                        if let Some(V::Ref(parsed)) = json_value(vm, &b, &mut i, 0) {
                            let elems = match vm.heap.get(parsed) {
                                Some(Obj::Host {
                                    state: HostState::List(l),
                                    ..
                                }) => l.clone(),
                                _ => vec![],
                            };
                            if let Some(l) = list_mut(vm, h) {
                                *l = elems;
                            }
                        }
                    } else {
                        let rh = match v {
                            V::Ref(r) => r,
                            _ => 0,
                        };
                        let elems = match vm.heap.get(rh) {
                            Some(Obj::Host {
                                state: HostState::List(l),
                                ..
                            }) => l.clone(),
                            _ => vec![],
                        };
                        if let Some(l) = list_mut(vm, h) {
                            *l = elems;
                        }
                    }
                }
                _ => {}
            }
            None
        }
        "put" => {
            if let Some(l) = list_mut(vm, h) {
                l.push(args.get(1).copied().unwrap_or(V::Ref(0)));
            }
            Some(V::Ref(h))
        }
        "get" | "opt" | "getJSONObject" | "getJSONArray" => {
            let i = i32v(args.get(1).copied().unwrap_or(V::I32(0))) as usize;
            Some(
                list_ref(vm, h)
                    .and_then(|l| l.get(i).copied())
                    .unwrap_or(V::Ref(0)),
            )
        }
        "getString" | "optString" => {
            let i = i32v(args[1]) as usize;
            let v = list_ref(vm, h).and_then(|l| l.get(i).copied());
            Some(match v {
                Some(x) => {
                    let t = v_to_s(vm, x);
                    jstr(vm, &t)
                }
                None => jstr(
                    vm,
                    &args.get(2).and_then(|d| sv(vm, *d)).unwrap_or_default(),
                ),
            })
        }
        "getInt" | "optInt" | "getLong" | "optLong" | "getDouble" | "optDouble" | "getBoolean"
        | "optBoolean" => {
            let i = i32v(args[1]) as usize;
            Some(
                list_ref(vm, h)
                    .and_then(|l| l.get(i).copied())
                    .map(|v| json_unbox(vm, v))
                    .unwrap_or_else(|| args.get(2).copied().unwrap_or(V::I32(0))),
            )
        }
        "isNull" => {
            let i = i32v(args.get(1).copied().unwrap_or(V::I32(0))) as usize;
            let missing = list_ref(vm, h)
                .and_then(|l| l.get(i).copied())
                .is_none_or(|v| matches!(v, V::Ref(0)));
            Some(V::I32(missing as i32))
        }
        "length" => Some(V::I32(list_ref(vm, h).map(|l| l.len() as i32).unwrap_or(0))),
        // Dex code treats JSON arrays as java.util.List when a parsed
        // map is consumed generically (`asFloatList(list.get(k))`) —
        // answer the List shape too so interface dispatch resolves.
        "size" => Some(V::I32(list_ref(vm, h).map(|l| l.len() as i32).unwrap_or(0))),
        "isEmpty" => Some(V::I32(
            list_ref(vm, h).map(|l| l.is_empty()).unwrap_or(true) as i32,
        )),
        "remove" => {
            let i = i32v(args[1]) as usize;
            let v = list_mut(vm, h)
                .and_then(|l| (i < l.len()).then(|| l.remove(i)))
                .unwrap_or(V::Ref(0));
            Some(v)
        }
        "toString" => Some(jstr(vm, &json_dump_v(vm, V::Ref(h)))),
        _ => return None,
    }
    .map(Some)
}

// ---------------------------------------------------------------------
// URL codec / URL / Charset / nio / Base64 / misc

fn url_codec(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let t = sv(vm, args[0]).unwrap_or_default();
    let out = if name == "encode" {
        t.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || "-_.*".contains(c) {
                    c.to_string()
                } else if c == ' ' {
                    "+".into()
                } else {
                    let mut b = vec![];
                    c.encode_utf8(&mut b);
                    b.iter().map(|x| format!("%{x:02X}")).collect()
                }
            })
            .collect::<String>()
    } else {
        let mut out = String::new();
        let mut it = t.chars().peekable();
        while let Some(c) = it.next() {
            if c == '%' {
                let h: String = it.by_ref().take(2).collect();
                if let Ok(n) = u8::from_str_radix(&h, 16) {
                    out.push(n as char);
                }
            } else if c == '+' {
                out.push(' ');
            } else {
                out.push(c);
            }
        }
        out
    };
    Some(Some(jstr(vm, &out)))
}

/// Split an absolute URL text into its JDK `URL` components. Missing
/// parts come back empty/`-1`, matching the platform's lenient parse
/// (no validation — `new URL` in the guest accepts anything).
fn url_parts(u: &str) -> (String, String, i32, String, String, String) {
    // scheme — text before "://" or, for opaque URIs, before ':'
    let (scheme, rest) = match u.find("://") {
        Some(i) => (&u[..i], &u[i + 3..]),
        None => match u.find(':') {
            Some(i) if i > 0 => (&u[..i], &u[i + 1..]),
            _ => ("", u),
        },
    };
    // authority ends at the first / ? #
    let aend = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..aend];
    let after = &rest[aend..];
    let (_userinfo, hostport) = match authority.rfind('@') {
        Some(i) => (&authority[..i], &authority[i + 1..]),
        None => ("", authority),
    };
    let (host_s, port) = match hostport.rfind(':') {
        Some(i) if hostport[i + 1..].parse::<i32>().is_ok() => (
            &hostport[..i],
            hostport[i + 1..].parse::<i32>().unwrap_or(-1),
        ),
        _ => (hostport, -1),
    };
    // path / query / ref
    let (no_ref, ref_s) = match after.find('#') {
        Some(i) => (&after[..i], &after[i + 1..]),
        None => (after, ""),
    };
    let (path, query) = match no_ref.find('?') {
        Some(i) => (&no_ref[..i], &no_ref[i + 1..]),
        None => (no_ref, ""),
    };
    (
        scheme.to_string(),
        host_s.to_string(),
        port,
        path.to_string(),
        query.to_string(),
        ref_s.to_string(),
    )
}

fn url_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let t = s(
        vm,
        match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        },
    )
    .unwrap_or_default();
    Ok(match name {
        "<init>" => {
            // URL(String) / URL(URL, String) — keep the spec text so the
            // component getters can parse it. A base URL resolves a
            // relative spec by joining at the last '/' of its path.
            // URI's componentwise constructors (scheme, authority, path,
            // ...) are strings too: rebuild the composite instead of
            // dropping every part but one.
            let componentwise = args.len() >= 3
                && args[1..].iter().all(|v| matches!(v, V::Ref(_) | V::I32(_)))
                && {
                    // (URL, String) is a base+spec pair — the first arg is a
                    // URL host object, not a scheme string.
                    !matches!(args.get(1), Some(V::Ref(h)) if matches!(vm.heap.get(*h), Some(Obj::Host { desc, .. }) if desc == "Ljava/net/URL;"))
                };
            let parts: Vec<String> = if componentwise {
                args[1..]
                    .iter()
                    .map(|v| match v {
                        V::Ref(_) => sv(vm, *v).unwrap_or_default(),
                        V::I32(i) => i.to_string(),
                        _ => String::new(),
                    })
                    .collect()
            } else {
                vec![]
            };
            let (spec, base) = if componentwise {
                let scheme = parts.first().cloned().unwrap_or_default();
                let rest = &parts[1..];
                let has_port_form = rest.len() >= 6;
                let (authority, path, query, fragment) = if has_port_form {
                    // (scheme, userInfo, host, port, path, query, fragment)
                    let userinfo = &rest[0];
                    let host = &rest[1];
                    let port = &rest[2];
                    let auth = if host.is_empty() {
                        String::new()
                    } else if port != "-1" {
                        format!("{host}:{port}")
                    } else {
                        host.clone()
                    };
                    let auth = if !userinfo.is_empty() {
                        format!("{userinfo}@{auth}")
                    } else {
                        auth
                    };
                    (auth, rest[3].clone(), rest[4].clone(), rest[5].clone())
                } else {
                    // (scheme, authority, path[, query[, fragment]])
                    let authority = rest.first().cloned().unwrap_or_default();
                    let path = rest.get(1).cloned().unwrap_or_default();
                    let query = rest.get(2).cloned().unwrap_or_default();
                    let fragment = rest.get(3).cloned().unwrap_or_default();
                    (authority, path, query, fragment)
                };
                let mut u = String::new();
                if !scheme.is_empty() {
                    u.push_str(&scheme);
                    u.push(':');
                }
                if !authority.is_empty() {
                    u.push_str("//");
                    u.push_str(&authority);
                }
                u.push_str(&path);
                if !query.is_empty() {
                    u.push('?');
                    u.push_str(&query);
                }
                if !fragment.is_empty() {
                    u.push('#');
                    u.push_str(&fragment);
                }
                (u, String::new())
            } else if args.len() >= 3 {
                (sv(vm, args[2]).unwrap_or_default(), t.clone())
            } else {
                (
                    sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default(),
                    String::new(),
                )
            };
            let resolved = if spec.contains("://") || spec.starts_with('/') || base.is_empty() {
                spec
            } else {
                let trim = match base.find(['?', '#']) {
                    Some(i) => &base[..i],
                    None => &base[..],
                };
                match trim.rfind('/') {
                    Some(i) => format!("{}{spec}", &trim[..i + 1]),
                    None => spec,
                }
            };
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(*h) {
                    *state = HostState::StrBuf(resolved);
                }
            }
            Some(None)
        }
        "openConnection" => Some(Some(host(
            vm,
            if t.starts_with("http:") || t.starts_with("https:") {
                "Ljava/net/HttpURLConnection;"
            } else {
                "Ljava/net/URLConnection;"
            },
            HostState::StrBuf(t),
        ))),
        "openStream" | "getContent" => Some(Some(url_input_stream(vm, &t))),
        "toURI" => Some(Some(host(vm, "Ljava/net/URI;", HostState::StrBuf(t)))),
        "toURL" => Some(Some(host(vm, "Ljava/net/URL;", HostState::StrBuf(t)))),
        "getProtocol" | "getScheme" => {
            let (scheme, ..) = url_parts(&t);
            Some(Some(jstr(vm, &scheme)))
        }
        "create" => {
            // static URI.create(String)
            let spec = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            Some(Some(host(vm, "Ljava/net/URI;", HostState::StrBuf(spec))))
        }
        "getFragment" => {
            let (_, _, _, _, _, frag) = url_parts(&t);
            Some(Some(jstr(vm, &frag)))
        }
        "getHost" => {
            let (_, host_s, ..) = url_parts(&t);
            Some(Some(jstr(vm, &host_s)))
        }
        "getPort" => {
            let (_, _, port, ..) = url_parts(&t);
            Some(Some(V::I32(port)))
        }
        "getDefaultPort" => {
            let p = match t.split("://").next().unwrap_or("") {
                "https" | "wss" => 443,
                "http" | "ws" | "ftp" => 80,
                _ => -1,
            };
            Some(Some(V::I32(p)))
        }
        "getAuthority" => {
            let authority = if let Some(i) = t.find("://") {
                let rest = &t[i + 3..];
                let e = rest.find(['/', '?', '#']).unwrap_or(rest.len());
                rest[..e].to_string()
            } else {
                String::new()
            };
            Some(Some(jstr(vm, &authority)))
        }
        "getUserInfo" => {
            let ui = if let Some(i) = t.find("://") {
                let rest = &t[i + 3..];
                let e = rest.find(['/', '?', '#']).unwrap_or(rest.len());
                match rest[..e].rfind('@') {
                    Some(j) => rest[..j].to_string(),
                    None => String::new(),
                }
            } else {
                String::new()
            };
            Some(Some(jstr(vm, &ui)))
        }
        "getPath" => {
            let (_, _, _, path, ..) = url_parts(&t);
            Some(Some(jstr(vm, &path)))
        }
        "getQuery" => {
            let (_, _, _, _, query, _) = url_parts(&t);
            Some(Some(jstr(vm, &query)))
        }
        "getRef" => {
            let (_, _, _, _, _, ref_s) = url_parts(&t);
            Some(Some(jstr(vm, &ref_s)))
        }
        "getFile" => {
            let (_, _, _, path, query, _) = url_parts(&t);
            let f = if query.is_empty() {
                path
            } else {
                format!("{path}?{query}")
            };
            Some(Some(jstr(vm, &f)))
        }
        "toExternalForm" | "toString" => Some(Some(jstr(vm, &t))),
        "sameFile" | "equals" => {
            let other = s(
                vm,
                match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                },
            )
            .unwrap_or_default();
            Some(Some(V::I32((t == other) as i32)))
        }
        "hashCode" => {
            Some(Some(V::I32(t.bytes().fold(0i32, |a, b| {
                a.wrapping_mul(31).wrapping_add(b as i32)
            }))))
        }
        _ => None,
    })
}

/// Normalized charset name ("UTF-8", "ISO-8859-1", "US-ASCII").
fn charset_name(vm: &Vm, h: u32) -> String {
    s(vm, h)
        .unwrap_or_else(|| "UTF-8".into())
        .to_uppercase()
        .replace(['-', '_'], "")
}

/// Remaining bytes of a `ByteBuffer`-like host buffer (Slot-backed
/// array at base+position), with the position the bytes start at.
fn bb_bytes(vm: &Vm, h: u32) -> (Vec<u8>, usize) {
    let (back, base, pos, lim, es) = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Slot(V::Ref(b)),
            ..
        }) => {
            let base = i32v(pseudo_get(vm, h, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize;
            let pos = i32v(pseudo_get(vm, h, P_BBUF_POS).unwrap_or(V::I32(0))).max(0) as usize;
            let es = i32v(pseudo_get(vm, h, P_BBUF_ESZ).unwrap_or(V::I32(1))).clamp(1, 8) as usize;
            let lim = pseudo_get(vm, h, P_BBUF_LIM)
                .map(|v| i32v(v).max(0) as usize)
                .unwrap_or(usize::MAX);
            (*b, base, pos, lim, es)
        }
        Some(Obj::Array { .. }) => (h, 0, 0, usize::MAX, 1),
        _ => return (Vec::new(), 0),
    };
    match vm.heap.get(back) {
        Some(Obj::Array { data, .. }) => (
            data.iter()
                .skip(base + pos * es)
                .take(lim.saturating_sub(pos) * es)
                .map(|v| i32v(*v) as u8)
                .collect(),
            pos,
        ),
        _ => (Vec::new(), 0),
    }
}

/// Remaining chars of a `CharBuffer`-like host (Slot-backed `C` array
/// at base+position). Other buffer kinds return None.
fn charbuf_string(vm: &Vm, h: u32) -> Option<String> {
    let (back, base, pos, lim) = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Slot(V::Ref(b)),
            ..
        }) => (
            *b,
            i32v(pseudo_get(vm, h, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize,
            i32v(pseudo_get(vm, h, P_BBUF_POS).unwrap_or(V::I32(0))).max(0) as usize,
            pseudo_get(vm, h, P_BBUF_LIM)
                .map(|v| i32v(v).max(0) as usize)
                .unwrap_or(usize::MAX),
        ),
        Some(Obj::Array { .. }) => (h, 0, 0, usize::MAX),
        _ => return None,
    };
    match vm.heap.get(back) {
        Some(Obj::Array { data, .. }) => {
            let mut units = Vec::new();
            for v in data.iter().skip(base + pos).take(lim.saturating_sub(pos)) {
                let x = i32v(*v) as u32;
                if x <= 0xffff {
                    units.push(x as u16);
                } else if let Some(ch) = char::from_u32(x) {
                    let mut pair = [0u16; 2];
                    units.extend_from_slice(ch.encode_utf16(&mut pair));
                } else {
                    units.push(0xfffd);
                }
            }
            Some(String::from_utf16_lossy(&units))
        }
        _ => None,
    }
}

/// Decode `bytes` under `cs`; when `eoi` is false an incomplete UTF-8
/// tail stays unconsumed — returns (text, consumed_byte_count).
fn cs_decode(cs: &str, bytes: &[u8], eoi: bool) -> (String, usize) {
    if cs.contains("88591") || cs.contains("LATIN1") {
        return (bytes.iter().map(|b| *b as char).collect(), bytes.len());
    }
    if cs.contains("ASCII") {
        return (
            bytes
                .iter()
                .map(|b| if *b < 0x80 { *b as char } else { '\u{FFFD}' })
                .collect(),
            bytes.len(),
        );
    }
    // UTF-8 (default): at end-of-input, lossy; mid-stream, cut an
    // incomplete trailing sequence and leave it for the next chunk.
    match std::str::from_utf8(bytes) {
        Ok(t) => (t.to_string(), bytes.len()),
        Err(e) => {
            let valid = e.valid_up_to();
            if eoi || e.error_len().is_some() {
                (String::from_utf8_lossy(bytes).into_owned(), bytes.len())
            } else {
                (String::from_utf8_lossy(&bytes[..valid]).into_owned(), valid)
            }
        }
    }
}

/// `decode(ByteBuffer)` → CharBuffer of the decoded content, and
/// `decode(in, out, eoi)` — chars appended into `out`'s backing.
fn charset_decode(vm: &mut Vm, args: &[V]) -> V {
    let cs = args
        .first()
        .and_then(|v| match v {
            V::Ref(h) => Some(charset_name(vm, *h)),
            _ => None,
        })
        .unwrap_or_else(|| "UTF8".into());
    let in_h = match args.get(1) {
        Some(&V::Ref(h)) => h,
        _ => return V::Ref(0),
    };
    let (bytes, in_pos) = bb_bytes(vm, in_h);
    let eoi = args.get(3).map(|v| i32v(*v) != 0).unwrap_or(true);
    let (text, consumed) = cs_decode(&cs, &bytes, eoi);
    if let Some(&V::Ref(out_h)) = args.get(2) {
        // (ByteBuffer, CharBuffer, boolean): append chars to `out`.
        let (back, base, pos, cap) = match vm.heap.get(out_h) {
            Some(Obj::Host {
                state: HostState::Slot(V::Ref(b)),
                ..
            }) => {
                let base =
                    i32v(pseudo_get(vm, out_h, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize;
                let pos =
                    i32v(pseudo_get(vm, out_h, P_BBUF_POS).unwrap_or(V::I32(0))).max(0) as usize;
                let lim = pseudo_get(vm, out_h, P_BBUF_LIM)
                    .map(|v| i32v(v).max(0) as usize)
                    .unwrap_or(usize::MAX);
                let cap = match vm.heap.get(*b) {
                    // Limits and positions are buffer-relative. In particular a
                    // sliced buffer has both a nonzero backing base and a
                    // limit relative to the slice; subtracting the base here
                    // would shrink (or empty) the writable window twice.
                    Some(Obj::Array { data, .. }) => lim
                        .saturating_sub(pos)
                        .min(data.len().saturating_sub(base + pos)),
                    _ => 0,
                };
                (*b, base, pos, cap)
            }
            _ => (0, 0, 0, 0),
        };
        // Java CharBuffer storage is UTF-16. Supplementary scalars take
        // two units and must never be split by an output-buffer boundary.
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut wrote = units.len().min(cap);
        if wrote < units.len() && wrote > 0 && (0xD800..0xDC00).contains(&units[wrote - 1]) {
            wrote -= 1;
        }
        if back != 0 {
            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(back) {
                for (i, unit) in units.iter().take(wrote).enumerate() {
                    if let Some(slot) = data.get_mut(base + pos + i) {
                        *slot = V::I32(*unit as i32);
                    }
                }
            }
        }
        pseudo_set(vm, out_h, P_BBUF_POS, V::I32((pos + wrote) as i32));
        // Only the bytes backing wholly written characters are consumed —
        // OVERFLOW leaves the rest for the next decode call.
        let used = if wrote < units.len() {
            let single_byte = cs.contains("88591") || cs.contains("LATIN1") || cs.contains("ASCII");
            let mut used_units = 0usize;
            let mut used_bytes = 0usize;
            for ch in text.chars() {
                let char_units = ch.len_utf16();
                if used_units + char_units > wrote {
                    break;
                }
                used_units += char_units;
                used_bytes += if single_byte { 1 } else { ch.len_utf8() };
            }
            used_bytes
        } else {
            consumed
        };
        pseudo_set(vm, in_h, P_BBUF_POS, V::I32((in_pos + used) as i32));
        let st = if wrote < units.len() {
            "OVERFLOW"
        } else {
            "UNDERFLOW"
        };
        return host(
            vm,
            "Ljava/nio/charset/CoderResult;",
            HostState::StrBuf(st.into()),
        );
    }
    // (ByteBuffer) → CharBuffer
    pseudo_set(vm, in_h, P_BBUF_POS, V::I32((in_pos + consumed) as i32));
    let arr = vm.heap.alloc(Obj::Array {
        elem: "C".into(),
        data: text.chars().map(|c| V::I32(c as i32)).collect(),
    });
    host(vm, "Ljava/nio/CharBuffer;", HostState::Slot(V::Ref(arr)))
}

fn charset_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    if class == "Ljava/nio/charset/CoderResult;" {
        let st = match args.first() {
            Some(&V::Ref(h)) => s(vm, h).unwrap_or_else(|| "UNDERFLOW".into()),
            _ => "UNDERFLOW".into(),
        };
        return match name {
            "isUnderflow" => Some(Some(V::I32((st == "UNDERFLOW") as i32))),
            "isOverflow" => Some(Some(V::I32((st == "OVERFLOW") as i32))),
            "isError" | "isMalformed" | "isUnmappable" => Some(Some(V::I32(0))),
            "length" => Some(Some(V::I32(0))),
            "throwException" | "toString" => {
                if name == "toString" {
                    Some(Some(jstr(vm, &st)))
                } else {
                    Some(None)
                }
            }
            _ => None,
        };
    }
    if class == "Ljava/nio/charset/CodingErrorAction;" {
        return match name {
            "toString" | "name" => Some(Some(jstr(vm, "REPLACE"))),
            _ => None,
        };
    }
    if class == "Ljava/nio/charset/CharsetDecoder;" || class == "Ljava/nio/charset/CharsetEncoder;"
    {
        return match name {
            "onMalformedInput" | "onUnmappableCharacter" | "replaceWith" | "reset" => {
                Some(Some(args[0]))
            }
            "malformedInputAction" | "unmappableCharacterAction" => Some(Some(host(
                vm,
                "Ljava/nio/charset/CodingErrorAction;",
                HostState::StrBuf("REPLACE".into()),
            ))),
            "replacement" => {
                // Encoder's replacement is a byte[] — the JDK default
                // is the single byte '?' — decoder's a String.
                if class == "Ljava/nio/charset/CharsetEncoder;" {
                    Some(Some(arr(vm, "B", vec![V::I32(b'?' as i32)])))
                } else {
                    Some(Some(jstr(vm, "\u{FFFD}")))
                }
            }
            "charset" | "detectedCharset" => Some(Some(host(
                vm,
                "Ljava/nio/charset/Charset;",
                HostState::StrBuf("UTF-8".into()),
            ))),
            "averageCharsPerByte" | "averageBytesPerChar" => Some(Some(V::F32(1.0))),
            "maxCharsPerByte" | "maxBytesPerChar" => Some(Some(V::F32(4.0))),
            "isAutoDetecting" | "isCharsetDetected" => Some(Some(V::I32(0))),
            "decode" | "decodeLoop" => Some(Some(charset_decode(vm, args))),
            "flush" => Some(Some(host(
                vm,
                "Ljava/nio/charset/CoderResult;",
                HostState::StrBuf("UNDERFLOW".into()),
            ))),
            _ => None,
        };
    }
    match name {
        "forName" => {
            let n = sv(vm, args[0]).unwrap_or_else(|| "UTF-8".into());
            Some(Some(host(
                vm,
                "Ljava/nio/charset/Charset;",
                HostState::StrBuf(n),
            )))
        }
        "name" | "displayName" | "toString" => {
            let n = s(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_else(|| "UTF-8".into());
            Some(Some(jstr(vm, &n)))
        }
        "defaultCharset" => Some(Some(host(
            vm,
            "Ljava/nio/charset/Charset;",
            HostState::StrBuf("UTF-8".into()),
        ))),
        "newDecoder" | "newEncoder" => {
            // Carry the receiver's charset name so ISO-8859-1 et al.
            // decode/encode under their own mapping, not UTF-8.
            let n = match args[0] {
                V::Ref(h) => s(vm, h).unwrap_or_else(|| "UTF-8".into()),
                _ => "UTF-8".into(),
            };
            let desc = if name == "newDecoder" {
                "Ljava/nio/charset/CharsetDecoder;"
            } else {
                "Ljava/nio/charset/CharsetEncoder;"
            };
            Some(Some(host(vm, desc, HostState::StrBuf(n))))
        }
        "decode" => Some(Some(charset_decode(vm, args))),
        "encode" => {
            // `encode(CharBuffer|CharSequence)` → ByteBuffer in `cs`.
            let cs = match args[0] {
                V::Ref(h) => charset_name(vm, h),
                _ => "UTF8".into(),
            };
            // `s()` covers String/CharSequence and CharBuffer content.
            let text = match args.get(1) {
                Some(&V::Ref(h)) => s(vm, h).unwrap_or_default(),
                _ => String::new(),
            };
            // `byte[]` elements are signed — bytes ≥0x80 store as
            // negative ints like every other byte writer here.
            let data: Vec<V> = if cs.contains("88591") || cs.contains("LATIN1") {
                text.chars()
                    .map(|c| {
                        V::I32(if (c as u32) < 0x100 {
                            (c as u8) as i8 as i32
                        } else {
                            b'?' as i32
                        })
                    })
                    .collect()
            } else if cs.contains("ASCII") {
                text.chars()
                    .map(|c| {
                        V::I32(if (c as u32) < 0x80 {
                            (c as u8) as i8 as i32
                        } else {
                            b'?' as i32
                        })
                    })
                    .collect()
            } else {
                text.as_bytes()
                    .iter()
                    .map(|b| V::I32(*b as i8 as i32))
                    .collect()
            };
            let arr = vm.heap.alloc(Obj::Array {
                elem: "B".into(),
                data,
            });
            Some(Some(host(
                vm,
                "Ljava/nio/ByteBuffer;",
                HostState::Slot(V::Ref(arr)),
            )))
        }
        "aliases" | "availableCharsets" | "isSupported" | "contains" | "canEncode" => {
            if name == "isSupported" || name == "canEncode" || name == "contains" {
                Some(Some(V::I32(1)))
            } else if name == "availableCharsets" {
                Some(Some(host(vm, "Ljava/util/Map;", HostState::Map(vec![]))))
            } else {
                Some(Some(host(vm, "Ljava/util/Set;", HostState::List(vec![]))))
            }
        }
        _ => None,
    }
}

#[allow(unsafe_code)]
fn raw_mem_write(addr: usize, off: usize, cap: usize, bytes: &[u8]) {
    if addr == 0 || off >= cap {
        return;
    }
    let n = bytes.len().min(cap - off);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), (addr + off) as *mut u8, n);
    }
}

#[allow(unsafe_code)]
fn raw_mem_read(addr: usize, off: usize, cap: usize, n: usize) -> Option<Vec<u8>> {
    if addr == 0 || off >= cap {
        return None;
    }
    let n = n.min(cap - off);
    let mut out = vec![0u8; n];
    unsafe {
        std::ptr::copy_nonoverlapping((addr + off) as *const u8, out.as_mut_ptr(), n);
    }
    Some(out)
}

fn nio_raw_addr(vm: &Vm, this: u32) -> Option<(usize, usize)> {
    let addr = pseudo_get(vm, this, P_DATA).map(|v| i64v(v).max(0) as usize)?;
    let cap = pseudo_get(vm, this, P_FLAGS)
        .map(|v| i64v(v).max(0) as usize)
        .unwrap_or(0);
    (addr != 0 && cap != 0).then_some((addr, cap))
}

/// Write bytes at a byte offset in a ByteBuffer-like object, whether
/// it is array-backed or JNI direct memory.
fn nio_write_bytes(vm: &mut Vm, this: u32, pos: usize, bytes: &[u8]) {
    let base = i32v(pseudo_get(vm, this, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize;
    let at = base + pos;
    let backing = match vm.heap.get(this) {
        Some(Obj::Host {
            state: HostState::Slot(V::Ref(b)),
            ..
        }) if matches!(vm.heap.get(*b), Some(Obj::Array { .. })) => Some(*b),
        _ => None,
    };
    if let Some(bh) = backing {
        if crate::dbg_flag("OVELO_NIODBG") {
            let hex: String = bytes.iter().take(24).map(|b| format!("{b:02x}")).collect();
            eprintln!("[niowrite] backing h{bh} at={at} len={} {hex}", bytes.len());
        }
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(bh) {
            for (i, x) in bytes.iter().enumerate() {
                if let Some(slot) = data.get_mut(at + i) {
                    *slot = V::I32(*x as i8 as i32);
                }
            }
        }
        return;
    }
    if let Some((addr, cap)) = nio_raw_addr(vm, this) {
        raw_mem_write(addr, at, cap, bytes);
    }
}

fn nio_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    // Backing byte[] handle for a `wrap`/`allocate` buffer.
    let backing = |vm: &Vm| -> Option<u32> {
        match vm.heap.get(this) {
            Some(Obj::Host {
                state: HostState::Slot(V::Ref(b)),
                ..
            }) if matches!(vm.heap.get(*b), Some(Obj::Array { .. })) => Some(*b),
            _ => None,
        }
    };
    let bpos =
        |vm: &Vm| i32v(pseudo_get(vm, this, P_BBUF_POS).unwrap_or(V::I32(0))).max(0) as usize;
    let little = |vm: &Vm| i32v(pseudo_get(vm, this, P_BBUF_ORD).unwrap_or(V::I32(0))) != 0;
    // Typed views (`asIntBuffer`…) keep the same byte backing but
    // address it in elements of `esz` bytes.
    let esz =
        |vm: &Vm| i32v(pseudo_get(vm, this, P_BBUF_ESZ).unwrap_or(V::I32(1))).clamp(1, 8) as usize;
    // A typed view's content starts at the parent's byte position when
    // it was created — `read_at`/`put` index `base + pos`.
    let base =
        |vm: &Vm| i32v(pseudo_get(vm, this, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize;
    // Capacity in element units — a view (slice/duplicate) carries
    // its own bound in P_BBUF_CAP; otherwise it spans to the backing
    // array's end minus the byte offset.
    let blim_capacity = |vm: &Vm| -> usize {
        if let Some(c) = pseudo_get(vm, this, P_BBUF_CAP) {
            return i32v(c).max(0) as usize;
        }
        backing(vm)
            .and_then(|b| match vm.heap.get(b) {
                Some(Obj::Array { data, .. }) => Some(data.len()),
                _ => None,
            })
            .or_else(|| pseudo_get(vm, this, P_FLAGS).map(|v| i64v(v).max(0) as usize))
            .unwrap_or(0)
            .saturating_sub(base(vm))
            / esz(vm)
    };
    // Limit in element units — absent means capacity.
    let blim = |vm: &Vm| -> usize {
        match pseudo_get(vm, this, P_BBUF_LIM) {
            Some(v) => i32v(v).max(0) as usize,
            None => blim_capacity(vm),
        }
    };
    // Read `n` bytes at `pos`; None when out of bounds. `pos` is a byte
    // offset; the limit bounds it (elements → bytes via `esz`).
    let read_at = |vm: &Vm, pos: usize, n: usize| -> Option<Vec<u8>> {
        let pos = base(vm) + pos;
        let lim_bytes = base(vm) + blim(vm) * esz(vm);
        if pos + n > lim_bytes {
            return None;
        }
        if let Some(b) = backing(vm) {
            return match vm.heap.get(b) {
                Some(Obj::Array { data, .. }) => {
                    if pos + n > data.len() {
                        None
                    } else {
                        Some(data[pos..pos + n].iter().map(|v| i32v(*v) as u8).collect())
                    }
                }
                _ => None,
            };
        }
        let (addr, cap) = nio_raw_addr(vm, this)?;
        let out = raw_mem_read(addr, pos, cap, n)?;
        Some(out)
    };
    match name {
        "load" if class.contains("MappedByteBuffer") => Some(Some(args[0])),
        "toString" if class.contains("CharBuffer") => {
            // CharBuffer.toString() yields the remaining chars, not an
            // object identity — `Charset.decode(b).toString()` needs it.
            Some(Some(jstr(
                vm,
                &charbuf_string(vm, this).unwrap_or_default(),
            )))
        }
        "allocate" | "allocateDirect" => {
            // `FloatBuffer.allocate(n)` allocates n ELEMENTS — the
            // backing byte array is n * esz bytes.
            let (desc, w) = match class {
                c if c.contains("IntBuffer") => ("Ljava/nio/IntBuffer;", 4),
                c if c.contains("FloatBuffer") => ("Ljava/nio/FloatBuffer;", 4),
                c if c.contains("LongBuffer") => ("Ljava/nio/LongBuffer;", 8),
                c if c.contains("DoubleBuffer") => ("Ljava/nio/DoubleBuffer;", 8),
                c if c.contains("ShortBuffer") => ("Ljava/nio/ShortBuffer;", 2),
                c if c.contains("CharBuffer") => ("Ljava/nio/CharBuffer;", 2),
                _ => ("Ljava/nio/ByteBuffer;", 1),
            };
            let n = i32v(
                *args
                    .get(if args.len() > 1 { 1 } else { 0 })
                    .unwrap_or(&V::I32(0)),
            );
            let buf = vm.heap.alloc(Obj::Array {
                elem: "B".into(),
                data: vec![V::I32(0); (n.max(0) as usize) * w],
            });
            let v = host(vm, desc, HostState::Slot(V::Ref(buf)));
            if let (V::Ref(h), true) = (v, w > 1) {
                pseudo_set(vm, h, P_BBUF_ESZ, V::I32(w as i32));
            }
            Some(Some(v))
        }
        "asIntBuffer" | "asFloatBuffer" | "asLongBuffer" | "asDoubleBuffer" | "asShortBuffer"
        | "asCharBuffer" => {
            // Typed view over the same byte backing; positions/capacity
            // are element-indexed via P_BBUF_ESZ.
            let (desc, w) = match name {
                "asIntBuffer" => ("Ljava/nio/IntBuffer;", 4),
                "asFloatBuffer" => ("Ljava/nio/FloatBuffer;", 4),
                "asLongBuffer" => ("Ljava/nio/LongBuffer;", 8),
                "asDoubleBuffer" => ("Ljava/nio/DoubleBuffer;", 8),
                "asShortBuffer" => ("Ljava/nio/ShortBuffer;", 2),
                _ => ("Ljava/nio/CharBuffer;", 2),
            };
            let base0 = base(vm) + bpos(vm) * esz(vm);
            let raw = pseudo_get(vm, this, P_DATA).map(|v| i64v(v).max(0) as usize);
            let v = if let Some(addr) = raw.filter(|a| *a != 0) {
                // JNI NewDirectByteBuffer memory has no Java backing
                // array. Views share the same raw allocation, shifted
                // by the parent's current byte position.
                let v = host(vm, desc, HostState::Empty);
                if let V::Ref(h) = v {
                    pseudo_set(vm, h, P_DATA, V::I64((addr + base0) as i64));
                    if let Some(c) = pseudo_get(vm, this, P_FLAGS) {
                        pseudo_set(vm, h, P_FLAGS, c);
                    }
                }
                v
            } else {
                let b = backing(vm).map(V::Ref).unwrap_or(V::I32(0));
                host(vm, desc, HostState::Slot(b))
            };
            if let V::Ref(h) = v {
                pseudo_set(vm, h, P_BBUF_ESZ, V::I32(w));
                if raw.is_none() && base0 != 0 {
                    pseudo_set(vm, h, P_BBUF_BASE, V::I32(base0 as i32));
                }
                if let Some(o) = pseudo_get(vm, this, P_BBUF_ORD) {
                    pseudo_set(vm, h, P_BBUF_ORD, o);
                }
            }
            Some(Some(v))
        }
        "wrap" => {
            // wrap(byte[]) / wrap(byte[], off, len) — keep the array so
            // `array()` returns the same handle writes went into.
            // P_BBUF_RAW marks the content as foreign-supplied bytes
            // (native order until `order()` says otherwise); `slice`/
            // `duplicate` return this handle so the mark carries over.
            let b = args.first().copied().unwrap_or(V::Ref(0));
            let v = host(vm, "Ljava/nio/ByteBuffer;", HostState::Slot(b));
            if let V::Ref(h) = v {
                pseudo_set(vm, h, P_BBUF_RAW, V::I32(1));
                if args.len() > 2 {
                    pseudo_set(vm, h, P_BBUF_POS, V::I32(i32v(args[1])));
                    // wrap(arr, off, len): limit = off + len.
                    pseudo_set(
                        vm,
                        h,
                        P_BBUF_LIM,
                        V::I32(i32v(args[1]) + i32v(args.get(2).copied().unwrap_or(V::I32(0)))),
                    );
                }
            }
            Some(Some(v))
        }
        "order" if args.len() == 1 => {
            // No-arg order() must return the canonical static ByteOrder
            // object: media3 compares the result with LITTLE_ENDIAN by
            // reference identity.
            let little = i32v(pseudo_get(vm, this, P_BBUF_ORD).unwrap_or(V::I32(0))) != 0;
            let cell = if little {
                vm.byteorder_h.get()
            } else {
                vm.byteorder_big_h.get()
            };
            let v = if cell != 0 && vm.heap.get(cell).is_some() {
                V::Ref(cell)
            } else {
                let v = host(
                    vm,
                    "Ljava/nio/ByteOrder;",
                    HostState::Slot(V::I32(little as i32)),
                );
                if let V::Ref(h) = v {
                    if little {
                        vm.byteorder_h.set(h);
                    } else {
                        vm.byteorder_big_h.set(h);
                    }
                }
                v
            };
            Some(Some(v))
        }
        "order" => {
            if crate::dbg_flag("OVELO_ORDDBG") {
                eprintln!(
                    "[orddbg] order arg={:?} heap={:?}",
                    args.get(1),
                    match args.get(1) {
                        Some(&V::Ref(h)) => vm
                            .heap
                            .get(h)
                            .map(|o| format!("{:?}", o))
                            .unwrap_or("?".into()),
                        _ => "not-ref".to_string(),
                    }
                );
            }
            let ord = match args.get(1) {
                Some(&V::Ref(bo)) => match vm.heap.get(bo) {
                    Some(Obj::Host {
                        state: HostState::Slot(v),
                        ..
                    }) => *v,
                    // `nativeOrder()` (little on our targets) and any
                    // unknown ByteOrder object — ARM64 is little-endian.
                    _ => V::I32(1),
                },
                _ => V::I32(0),
            };
            pseudo_set(vm, this, P_BBUF_ORD, ord);
            Some(Some(args[0]))
        }
        "array" => Some(Some(match vm.heap.get(this) {
            Some(Obj::Host {
                state: HostState::Slot(v),
                ..
            }) => *v,
            _ => V::Ref(0),
        })),
        "hasArray" => Some(Some(V::I32(1))),
        "hasRemaining" => Some(Some(V::I32((blim(vm) > bpos(vm)) as i32))),
        // Every buffer we mint is array-backed but behaves direct —
        // guests pool-vs-copy on this (Korge picks a shared pool when
        // a buffer reports non-direct, splitting read/write sites).
        "isDirect" => Some(Some(V::I32(1))),
        "isReadOnly" => Some(Some(V::I32(class.contains("MappedByteBuffer") as i32))),
        "arrayOffset" => Some(Some(V::I32(0))),
        "capacity" => {
            let n = backing(vm)
                .and_then(|b| match vm.heap.get(b) {
                    Some(Obj::Array { data, .. }) => Some(data.len()),
                    _ => None,
                })
                .unwrap_or(0)
                .saturating_sub(base(vm))
                / esz(vm);
            Some(Some(V::I32(n as i32)))
        }
        "limit" => {
            if args.len() > 1 {
                pseudo_set(vm, this, P_BBUF_LIM, args[1]);
                Some(Some(args[0]))
            } else {
                Some(Some(V::I32(blim(vm) as i32)))
            }
        }
        "remaining" => Some(Some(V::I32(blim(vm).saturating_sub(bpos(vm)) as i32))),
        "position" => {
            if args.len() > 1 {
                if crate::dbg_flag("OVELO_NIODBG") {
                    eprintln!("[nio] position#{this} {} -> {}", bpos(vm), i32v(args[1]));
                }
                pseudo_set(vm, this, P_BBUF_POS, args[1]);
                Some(Some(args[0]))
            } else {
                Some(Some(V::I32(bpos(vm) as i32)))
            }
        }
        "flip" => {
            // limit = position, position = 0 — the written region
            // becomes the readable one.
            let pos = bpos(vm) as i32;
            if crate::dbg_flag("OVELO_NIODBG") {
                eprintln!("[nio] flip#{this} pos={pos} lim={}", blim(vm));
            }
            pseudo_set(vm, this, P_BBUF_LIM, V::I32(pos));
            pseudo_set(vm, this, P_BBUF_POS, V::I32(0));
            Some(Some(args[0]))
        }
        "clear" => {
            // position = 0, limit = capacity.
            pseudo_set(vm, this, P_BBUF_POS, V::I32(0));
            pseudo_set(vm, this, P_BBUF_LIM, V::I32(blim_capacity(vm) as i32));
            Some(Some(args[0]))
        }
        "rewind" => {
            pseudo_set(vm, this, P_BBUF_POS, V::I32(0));
            Some(Some(args[0]))
        }
        "reset" => {
            // position = mark (0 when none was taken).
            let m = i32v(pseudo_get(vm, this, P_BBUF_MARK).unwrap_or(V::I32(0)));
            pseudo_set(vm, this, P_BBUF_POS, V::I32(m.max(0)));
            Some(Some(args[0]))
        }
        "nativeOrder" => {
            let h = vm.byteorder_h.get();
            let v = if h != 0 && vm.heap.get(h).is_some() {
                V::Ref(h)
            } else {
                let v = host(vm, "Ljava/nio/ByteOrder;", HostState::Slot(V::I32(1)));
                if let V::Ref(hh) = v {
                    vm.byteorder_h.set(hh);
                }
                v
            };
            Some(Some(v))
        }
        "mark" => {
            pseudo_set(vm, this, P_BBUF_MARK, V::I32(bpos(vm) as i32));
            Some(Some(args[0]))
        }
        "compact" => {
            // Move the unread region [pos, limit) to the front, then
            // position = remaining, limit = capacity — the caller reads
            // into the tail and `flip`s back to read mode.
            let es = esz(vm);
            let (pos, lim) = (bpos(vm), blim(vm));
            let cap = blim_capacity(vm);
            if crate::dbg_flag("OVELO_NIODBG") {
                eprintln!("[nio] compact#{this} pos={pos} lim={lim} cap={cap}");
            }
            if let Some(bh) = backing(vm).filter(|_| lim > pos) {
                let bb = base(vm);
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(bh) {
                    for i in 0..(lim - pos) * es {
                        let src = data.get(bb + pos * es + i).copied().unwrap_or(V::I32(0));
                        if let Some(slot) = data.get_mut(bb + i) {
                            *slot = src;
                        }
                    }
                }
            }
            pseudo_set(vm, this, P_BBUF_POS, V::I32((lim - pos) as i32));
            pseudo_set(vm, this, P_BBUF_LIM, V::I32(cap as i32));
            Some(Some(args[0]))
        }
        "slice" | "duplicate" | "asReadOnlyBuffer" => {
            // A view buffer is a NEW object sharing the same backing:
            // its own position/limit must not alias the parent's.
            // `slice` re-bases to the parent's current position;
            // `duplicate`/`asReadOnlyBuffer` copy position/limit as-is.
            // (ByteBuffer order matters little — our element model
            // reads via esz/ord flags, which carry over.)
            let desc = match vm.heap.get(this) {
                Some(Obj::Host { desc, .. }) => desc.clone(),
                _ => "Ljava/nio/ByteBuffer;".to_string(),
            };
            let (pos, lim, parent_cap) = (bpos(vm), blim(vm), blim_capacity(vm));
            let es = esz(vm);
            let base_new = if name == "slice" {
                base(vm) + pos * es
            } else {
                base(vm)
            };
            let b = backing(vm).map(V::Ref).unwrap_or(V::I32(0));
            let v = host(vm, &desc, HostState::Slot(b));
            if let V::Ref(h) = v {
                if base_new != 0 {
                    pseudo_set(vm, h, P_BBUF_BASE, V::I32(base_new as i32));
                }
                if es != 1 {
                    pseudo_set(vm, h, P_BBUF_ESZ, V::I32(es as i32));
                }
                if let Some(o) = pseudo_get(vm, this, P_BBUF_ORD) {
                    pseudo_set(vm, h, P_BBUF_ORD, o);
                }
                if pseudo_get(vm, this, P_BBUF_RAW).is_some() {
                    pseudo_set(vm, h, P_BBUF_RAW, V::I32(1));
                }
                if name == "slice" {
                    // slice: position 0, limit AND capacity = the
                    // parent's remaining — a clear() must not reopen
                    // the parent's tail beyond the sliced window.
                    let rem = lim.saturating_sub(pos);
                    pseudo_set(vm, h, P_BBUF_POS, V::I32(0));
                    pseudo_set(vm, h, P_BBUF_LIM, V::I32(rem as i32));
                    pseudo_set(vm, h, P_BBUF_CAP, V::I32(rem as i32));
                } else {
                    // duplicate: same position/limit, same window.
                    pseudo_set(vm, h, P_BBUF_POS, V::I32(pos as i32));
                    pseudo_set(
                        vm,
                        h,
                        P_BBUF_LIM,
                        V::I32(if lim == parent_cap { parent_cap } else { lim } as i32),
                    );
                    if pseudo_get(vm, this, P_BBUF_CAP).is_some() {
                        pseudo_set(vm, h, P_BBUF_CAP, V::I32(parent_cap as i32));
                    }
                }
            }
            Some(Some(v))
        }
        "putInt" | "putLong" | "putShort" | "putDouble" | "putFloat" | "putChar" | "putByte"
        | "put" => {
            let (pos0, es) = (bpos(vm), esz(vm));
            // One V -> `es` bytes, endian-adjusted like `put`'s reverse.
            let elem_bytes = |vm: &Vm, v: V| -> Vec<u8> {
                let mut b = match (v, es) {
                    (V::F32(f), 4) => f.to_be_bytes().to_vec(),
                    (V::F64(d), 8) => d.to_be_bytes().to_vec(),
                    (V::I64(l), 8) => l.to_be_bytes().to_vec(),
                    (_, 4) => i32v(v).to_be_bytes().to_vec(),
                    (_, 2) => (i32v(v) as u16).to_be_bytes().to_vec(),
                    _ => vec![i32v(v) as u8],
                };
                if little(vm) {
                    b.reverse();
                }
                b
            };
            let put = |vm: &mut Vm, pos: usize, bytes: &[u8]| {
                let mut b = bytes.to_vec();
                if little(vm) {
                    b.reverse();
                }
                nio_write_bytes(vm, this, pos, &b);
            };
            match name {
                "put" => {
                    if args.len() > 2 && matches!(args[1], V::I32(_) | V::I64(_)) {
                        // put(index, byte) — absolute index inside
                        // this view's window, so re-base like read_at
                        // does (a slice's index 0 is backing[base]).
                        let pos = i32v(args[1]).max(0) as usize * es;
                        // elem_bytes is already endian-adjusted — the
                        // `put` closure would reverse it again.
                        let x = elem_bytes(vm, args[2]);
                        nio_write_bytes(vm, this, pos, &x);
                    } else if args.len() > 2 {
                        // put(byte[], off, len)
                        let (src, off, len) = (
                            args[1],
                            i32v(args[2]).max(0) as usize,
                            i32v(args[3]).max(0) as usize,
                        );
                        let bytes: Vec<u8> = match src {
                            V::Ref(sh) => match vm.heap.get(sh) {
                                Some(Obj::Array { data, .. }) => data
                                    .iter()
                                    .skip(off)
                                    .take(len)
                                    .flat_map(|v| elem_bytes(vm, *v))
                                    .collect(),
                                _ => Vec::new(),
                            },
                            _ => Vec::new(),
                        };
                        if crate::dbg_flag("OVELO_ORDDBG") {
                            eprintln!(
                                "[orddbg] bulk-put class={class} es={es} little={} ord={:?} nbytes={}",
                                little(vm),
                                pseudo_get(vm, this, P_BBUF_ORD),
                                bytes.len()
                            );
                        }
                        nio_write_bytes(vm, this, pos0 * es, &bytes);
                        pseudo_set(vm, this, P_BBUF_POS, V::I32((pos0 + len) as i32));
                    } else {
                        // put(byte[]) / put(srcBuffer) / put(byte).
                        let bytes: Vec<u8> = match args.get(1).copied() {
                            Some(V::Ref(sh)) => match vm.heap.get(sh) {
                                Some(Obj::Array { data, .. }) => {
                                    data.iter().flat_map(|v| elem_bytes(vm, *v)).collect()
                                }
                                _ => {
                                    // Another ByteBuffer: drain its
                                    // remaining bytes and move its cursor.
                                    let src_backing = match vm.heap.get(sh) {
                                        Some(Obj::Host {
                                            state: HostState::Slot(V::Ref(b)),
                                            ..
                                        }) if matches!(
                                            vm.heap.get(*b),
                                            Some(Obj::Array { .. })
                                        ) =>
                                        {
                                            Some(*b)
                                        }
                                        _ => None,
                                    };
                                    let mut v = Vec::new();
                                    if let Some(sb) = src_backing {
                                        let ses = i32v(
                                            pseudo_get(vm, sh, P_BBUF_ESZ).unwrap_or(V::I32(1)),
                                        )
                                        .clamp(1, 8)
                                            as usize;
                                        let sp = i32v(
                                            pseudo_get(vm, sh, P_BBUF_POS).unwrap_or(V::I32(0)),
                                        )
                                        .max(0)
                                            as usize
                                            * ses;
                                        let sb_off = i32v(
                                            pseudo_get(vm, sh, P_BBUF_BASE).unwrap_or(V::I32(0)),
                                        )
                                        .max(0)
                                            as usize;
                                        if let Some(Obj::Array { data, .. }) = vm.heap.get(sb) {
                                            v = data
                                                .iter()
                                                .skip(sb_off + sp)
                                                .map(|x| i32v(*x) as u8)
                                                .collect();
                                        }
                                        let n = v.len();
                                        pseudo_set(
                                            vm,
                                            sh,
                                            P_BBUF_POS,
                                            V::I32((sp / ses + n / ses) as i32),
                                        );
                                    }
                                    v
                                }
                            },
                            v => elem_bytes(vm, v.unwrap_or(V::I32(0))),
                        };
                        let len = bytes.len();
                        nio_write_bytes(vm, this, pos0 * es, &bytes);
                        pseudo_set(vm, this, P_BBUF_POS, V::I32((pos0 + len / es) as i32));
                    }
                }
                _ => {
                    let v = args.get(1).copied().unwrap_or(V::I32(0));
                    let bytes: Vec<u8> = match name {
                        "putInt" => i32v(v).to_be_bytes().to_vec(),
                        "putLong" => i64v(v).to_be_bytes().to_vec(),
                        "putDouble" => f64v(v).to_be_bytes().to_vec(),
                        "putFloat" => (f64v(v) as f32).to_be_bytes().to_vec(),
                        "putShort" | "putChar" => (i32v(v) as u16).to_be_bytes().to_vec(),
                        _ => vec![i32v(v) as u8],
                    };
                    // Index form putInt(i, v) etc.: 3 args.
                    let (pos, adv) = if args.len() > 2 {
                        (i32v(args[1]).max(0) as usize * es, 0)
                    } else {
                        (pos0 * es, bytes.len() / es)
                    };
                    let v2 = if args.len() > 2 { args[2] } else { v };
                    let bytes = if args.len() > 2 {
                        match name {
                            "putInt" => i32v(v2).to_be_bytes().to_vec(),
                            "putLong" => i64v(v2).to_be_bytes().to_vec(),
                            "putDouble" => f64v(v2).to_be_bytes().to_vec(),
                            "putFloat" => (f64v(v2) as f32).to_be_bytes().to_vec(),
                            "putShort" | "putChar" => (i32v(v2) as u16).to_be_bytes().to_vec(),
                            _ => vec![i32v(v2) as u8],
                        }
                    } else {
                        bytes
                    };
                    put(vm, pos, &bytes);
                    if adv > 0 {
                        pseudo_set(vm, this, P_BBUF_POS, V::I32((pos0 + adv) as i32));
                    }
                }
            }
            Some(Some(args[0]))
        }
        "get" | "getInt" | "getLong" | "getShort" | "getDouble" | "getFloat" | "getChar"
        | "getByte" => {
            let size = match name {
                "getInt" | "getFloat" => 4,
                "getLong" | "getDouble" => 8,
                "getShort" | "getChar" => 2,
                _ => 1,
            };
            let es = esz(vm);
            let pos = if args.len() > 1 && matches!(args[1], V::I32(_) | V::I64(_)) {
                i32v(args[1]).max(0) as usize * es
            } else {
                bpos(vm) * es
            };
            if name == "get" && args.len() > 1 && matches!(args[1], V::Ref(_)) {
                // get(dst[], off, len) — bulk read; `len` is in
                // elements for typed views.
                let (dst, off) = (
                    args[1],
                    args.get(2).map(|v| i32v(*v).max(0) as usize).unwrap_or(0),
                );
                // get(dst[]) has no explicit length: it fills the
                // destination array. Treating the missing third argument
                // as infinite made every direct-buffer bulk read fail
                // its bounds check, leaving the destination zeroed.
                let dst_len = match dst {
                    V::Ref(dh) => match vm.heap.get(dh) {
                        Some(Obj::Array { data, .. }) => data.len(),
                        _ => 0,
                    },
                    _ => 0,
                };
                let len = args
                    .get(3)
                    .map(|v| i32v(*v).max(0) as usize)
                    .unwrap_or_else(|| dst_len.saturating_sub(off));
                let is_float = matches!(
                    vm.heap.get(this),
                    Some(Obj::Host { desc, .. }) if desc.contains("Float")
                );
                if let Some(bytes) = read_at(vm, pos, len.min(usize::MAX / 8).saturating_mul(es)) {
                    let n = bytes.len();
                    let le = little(vm);
                    if let V::Ref(dh) = dst {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dh) {
                            for (i, slot) in data.iter_mut().enumerate().skip(off).take(len) {
                                let at = (i - off) * es;
                                let mut e = vec![0u8; es];
                                if let Some(src) = bytes.get(at..at + es) {
                                    e.copy_from_slice(src);
                                }
                                if le {
                                    e.reverse();
                                }
                                *slot = match (es, is_float) {
                                    (8, true) => V::F64(f64::from_be_bytes(
                                        e[..8].try_into().unwrap_or([0; 8]),
                                    )),
                                    (8, false) => V::I64(i64::from_be_bytes(
                                        e[..8].try_into().unwrap_or([0; 8]),
                                    )),
                                    (4, true) => V::F32(f32::from_be_bytes(
                                        e[..4].try_into().unwrap_or([0; 4]),
                                    )),
                                    (4, false) => V::I32(i32::from_be_bytes(
                                        e[..4].try_into().unwrap_or([0; 4]),
                                    )),
                                    (2, _) => V::I32(i16::from_be_bytes(
                                        e[..2].try_into().unwrap_or([0; 2]),
                                    ) as i32),
                                    _ => V::I32(e[0] as i8 as i32),
                                };
                            }
                        }
                    }
                    pseudo_set(vm, this, P_BBUF_POS, V::I32((pos / es + n / es) as i32));
                }
                return Some(Some(args[0]));
            }
            // A `get()`/`get(index)` on a typed view reads one element.
            let size = if es > 1 && (name == "get" || name == "getByte") {
                es
            } else {
                size
            };
            let is_float = matches!(
                vm.heap.get(this),
                Some(Obj::Host { desc, .. }) if desc.contains("Float")
            );
            let mut bytes = read_at(vm, pos, size).unwrap_or_else(|| vec![0; size]);
            if little(vm) {
                bytes.reverse();
            }
            if args.len() == 1 {
                pseudo_set(vm, this, P_BBUF_POS, V::I32((pos / es + size / es) as i32));
            }
            let v = match name {
                "get" if es > 1 => match (es, is_float) {
                    (8, true) => {
                        V::F64(f64::from_be_bytes(bytes[..8].try_into().unwrap_or([0; 8])))
                    }
                    (8, false) => {
                        V::I64(i64::from_be_bytes(bytes[..8].try_into().unwrap_or([0; 8])))
                    }
                    (4, true) => {
                        V::F32(f32::from_be_bytes(bytes[..4].try_into().unwrap_or([0; 4])))
                    }
                    (4, false) => {
                        V::I32(i32::from_be_bytes(bytes[..4].try_into().unwrap_or([0; 4])))
                    }
                    (2, _) => {
                        V::I32(i16::from_be_bytes(bytes[..2].try_into().unwrap_or([0; 2])) as i32)
                    }
                    _ => V::I32(bytes[0] as i8 as i32),
                },
                "getInt" => V::I32(i32::from_be_bytes(bytes[..4].try_into().unwrap_or([0; 4]))),
                "getLong" => V::I64(i64::from_be_bytes(bytes[..8].try_into().unwrap_or([0; 8]))),
                "getDouble" => V::F64(f64::from_be_bytes(bytes[..8].try_into().unwrap_or([0; 8]))),
                "getFloat" => V::F32(f32::from_be_bytes(bytes[..4].try_into().unwrap_or([0; 4]))),
                "getShort" => {
                    V::I32(i16::from_be_bytes(bytes[..2].try_into().unwrap_or([0; 2])) as i32)
                }
                "getChar" => {
                    V::I32(u16::from_be_bytes(bytes[..2].try_into().unwrap_or([0; 2])) as i32)
                }
                _ => V::I32(bytes[0] as i8 as i32),
            };
            Some(Some(v))
        }
        _ => None,
    }
}

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().fold(0u32, |a, b| (a << 8) | *b as u32) << (8 * (3 - chunk.len()));
        let pad = 3 - chunk.len();
        for i in 0..4 {
            if i < 4 - pad {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn b64_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => 64,
        }
    };
    let mut out = vec![];
    let mut buf = 0u32;
    let mut nbits = 0;
    for c in s.bytes() {
        let v = val(c);
        if v == 64 {
            continue;
        }
        buf = (buf << 6) | v;
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            out.push((buf >> nbits) as u8);
        }
    }
    out
}

fn base64_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "getEncoder" | "getUrlEncoder" | "getMimeEncoder" | "getDecoder" | "getUrlDecoder"
        | "getMimeDecoder" => {
            let d = if name.contains("Decoder") {
                "Ljava/util/Base64$Decoder;"
            } else {
                "Ljava/util/Base64$Encoder;"
            };
            Some(Some(host(vm, d, HostState::Empty)))
        }
        "encode" | "encodeToString" | "encodeToByteArray" => {
            let data = match args[0] {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.iter().map(|v| i32v(*v) as u8).collect(),
                    Some(Obj::Str(t)) => t.bytes().collect(),
                    Some(Obj::Host {
                        state: HostState::StrBuf(t),
                        ..
                    }) => t.bytes().collect(),
                    _ => vec![],
                },
                _ => vec![],
            };
            let enc = b64_encode(&data);
            if name == "encodeToByteArray" || name == "encode" {
                let vs: Vec<V> = enc.bytes().map(|b| V::I32(b as i32)).collect();
                Some(Some(arr(vm, "B", vs)))
            } else {
                Some(Some(jstr(vm, &enc)))
            }
        }
        "decode" => {
            let t = match args[0] {
                V::Ref(h) => s(vm, h).unwrap_or_default(),
                _ => String::new(),
            };
            let dec = b64_decode(&t);
            let vs: Vec<V> = dec.iter().map(|b| V::I32(*b as i8 as i32)).collect();
            Some(Some(arr(vm, "B", vs)))
        }
        "wrap" => Some(args.first().copied()),
        _ => None,
    }
}

const PK_LOCALE_TAG: u32 = 0xFFFD_FF80;

pub(crate) fn locale_tag(vm: &Vm, h: u32) -> String {
    if let Some(v) = pseudo_get(vm, h, PK_LOCALE_TAG) {
        if let Some(t) = sv(vm, v) {
            return t;
        }
    }
    s(vm, h).unwrap_or_else(|| "en-US".into())
}

fn locale_piece(tag: &str, want_script: bool) -> String {
    let parts: Vec<&str> = tag.split(['-', '_']).filter(|p| !p.is_empty()).collect();
    if want_script {
        return parts
            .iter()
            .skip(1)
            .find(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()))
            .map(|p| p.to_string())
            .unwrap_or_default();
    }
    parts
        .first()
        .map(|p| p.to_ascii_lowercase())
        .unwrap_or_default()
}

fn locale_construct(vm: &mut Vm, args: &[V]) -> Option<V> {
    let V::Ref(h) = args.first().copied()? else {
        return None;
    };
    let mut parts = Vec::new();
    for v in &args[1..] {
        if let Some(t) = sv(vm, *v) {
            if !t.is_empty() {
                parts.push(t);
            }
        }
    }
    let tag = if parts.is_empty() {
        "en-US".into()
    } else {
        parts.join("-")
    };
    let tv = jstr(vm, &tag);
    pseudo_set(vm, h, PK_LOCALE_TAG, tv);
    None
}

fn misc_fmt(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    if class == "Ljava/util/Locale;" {
        return match name {
            "<init>" => return Some(locale_construct(vm, args)),
            "getDefault" | "getDefault0" | "ROOT" => Some(host(
                vm,
                "Ljava/util/Locale;",
                HostState::StrBuf("en-US".into()),
            )),
            "forLanguageTag" => {
                let tag = args
                    .first()
                    .and_then(|v| sv(vm, *v))
                    .unwrap_or_else(|| "en-US".into());
                let h = host(vm, "Ljava/util/Locale;", HostState::StrBuf(tag.clone()));
                if let V::Ref(hh) = h {
                    let tv = jstr(vm, &tag);
                    pseudo_set(vm, hh, PK_LOCALE_TAG, tv);
                }
                Some(h)
            }
            "getLanguage" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                Some(jstr(vm, &locale_piece(&locale_tag(vm, h), false)))
            }
            "getScript" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                Some(jstr(vm, &locale_piece(&locale_tag(vm, h), true)))
            }
            "getCountry" | "getVariant" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let tag = locale_tag(vm, h);
                let parts: Vec<&str> = tag
                    .split(['-', '_'])
                    .filter(|p| !p.is_empty())
                    .skip(1)
                    .filter(|p| !(p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic())))
                    .collect();
                let part = if name == "getCountry" {
                    parts.first().copied().unwrap_or("")
                } else {
                    parts.get(1).copied().unwrap_or("")
                };
                Some(jstr(vm, part))
            }
            "equals" => {
                let a = match args[0] {
                    V::Ref(h) => locale_tag(vm, h),
                    _ => String::new(),
                };
                let b = match args.get(1) {
                    Some(V::Ref(h)) if *h != 0 => locale_tag(vm, *h),
                    _ => String::new(),
                };
                Some(V::I32((a == b) as i32))
            }
            "hashCode" => {
                let a = match args[0] {
                    V::Ref(h) => locale_tag(vm, h),
                    _ => String::new(),
                };
                Some(V::I32(a.bytes().fold(0i32, |h, b| {
                    h.wrapping_mul(31).wrapping_add(b as i32)
                })))
            }
            "toString" | "toLanguageTag" | "getDisplayName" | "getDisplayLanguage"
            | "getDisplayCountry" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let t = locale_tag(vm, h);
                Some(jstr(vm, &t))
            }
            "getAvailableLocales" | "getISOCountries" | "getISOLanguages" => {
                Some(arr(vm, STRING, vec![]))
            }
            _ => return None,
        }
        .map(Some);
    }
    if class == "Ljava/util/Formatter;" {
        return match name {
            "format" => {
                let fmt = sv(vm, args[1]).unwrap_or_default();
                let flat: Vec<V> = args[2..].to_vec();
                let out = simple_format(vm, &fmt, &flat);
                if let V::Ref(h) = args[0] {
                    if let Some(Obj::Host {
                        state: HostState::StrBuf(b),
                        ..
                    }) = vm.heap.get_mut(h)
                    {
                        b.push_str(&out);
                    }
                }
                Some(args[0])
            }
            "toString" | "out" => {
                let t = s(
                    vm,
                    match args[0] {
                        V::Ref(h) => h,
                        _ => 0,
                    },
                )
                .unwrap_or_default();
                Some(jstr(vm, &t))
            }
            "flush" | "close" | "locale" => Some(args[0]),
            _ => return None,
        }
        .map(Some);
    }
    if class == "Ljava/util/Scanner;" {
        return match name {
            "next" | "nextLine" => Some(V::Ref(0)),
            "hasNext" | "hasNextLine" | "hasNextInt" | "hasNextLong" | "hasNextDouble"
            | "hasNextBoolean" => Some(V::I32(0)),
            "nextInt" | "nextLong" | "nextDouble" | "nextFloat" | "nextShort" | "nextByte" => {
                Some(V::I64(0))
            }
            "useDelimiter" | "useLocale" | "useRadix" | "reset" | "close" | "skip"
            | "findInLine" | "findWithinHorizon" => {
                if matches!(name, "skip" | "findInLine" | "findWithinHorizon") {
                    Some(V::Ref(0))
                } else {
                    Some(args[0])
                }
            }
            "delimiter" | "locale" | "radix" | "match" | "ioException" => Some(V::Ref(0)),
            "tokens" => Some(host(vm, "Ljava/util/stream/Stream;", HostState::Empty)),
            "remove" => None,
            _ => return None,
        }
        .map(Some);
    }
    if class == "Ljava/text/Normalizer;" {
        return match name {
            // NFC/NFD identity is wrong for real combining sequences,
            // but OkHttp's host canonicalization only needs the ASCII
            // fast path — return the input unchanged.
            "normalize" => Some(args[0]),
            "isNormalized" => Some(V::I32(1)),
            _ => return None,
        }
        .map(Some);
    }
    if class == "Ljava/text/MessageFormat;" {
        return match name {
            "format" => {
                let pat = sv(vm, args[0]).unwrap_or_default();
                let mut out = pat;
                for (i, v) in args[1..].iter().enumerate() {
                    let t = v_to_s(vm, *v);
                    out = out.replace(&format!("{{{i}}}"), &t);
                }
                Some(jstr(vm, &out))
            }
            _ => return None,
        }
        .map(Some);
    }
    let _ = (class, name, args);
    None
}

fn sync_baos_fields(vm: &mut Vm, this: u32) {
    let bytes = match vm.heap.get(this) {
        Some(Obj::Host {
            state: HostState::Bytes(d, _),
            ..
        }) => d.clone(),
        _ => return,
    };
    let need = bytes.len();
    let cur = match pseudo_get(vm, this, P_DATA) {
        Some(V::Ref(h)) => match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => Some((h, data.len())),
            _ => None,
        },
        _ => None,
    };
    let buf = match cur {
        Some((h, cap)) if cap >= need => h,
        _ => {
            let cap = need.max(32);
            let h = arr(vm, "B", vec![V::I32(0); cap]);
            if let V::Ref(h) = h {
                h
            } else {
                return;
            }
        }
    };
    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(buf) {
        for (i, b) in bytes.iter().enumerate() {
            if i < data.len() {
                data[i] = V::I32(*b as i8 as i32);
            }
        }
    }
    pseudo_set(vm, this, P_DATA, V::Ref(buf));
    let runtime_desc = class_of(vm, V::Ref(this));
    for owner in ["Ljava/io/ByteArrayOutputStream;", runtime_desc.as_str()] {
        field_set(vm, this, owner, "buf", V::Ref(buf));
        field_set(vm, this, owner, "count", V::I32(need as i32));
    }
}

fn replace_host_state(vm: &mut Vm, this: V, class: &str, state: HostState) {
    let V::Ref(this) = this else { return };
    let (ci, d, fs) = match vm.heap.get(this) {
        Some(Obj::Host {
            class_idx,
            desc,
            fields,
            ..
        }) => (*class_idx, desc.clone(), fields.clone()),
        Some(Obj::Instance { class_idx, fields }) => {
            (*class_idx, class.to_string(), fields.clone())
        }
        _ => (u64::MAX, class.to_string(), Default::default()),
    };
    if let Some(o) = vm.heap.get_mut(this) {
        *o = Obj::Host {
            class_idx: ci,
            desc: d,
            fields: fs,
            state,
        };
    }
}

fn digest_new(algorithm: &str) -> Option<DigestState> {
    let alg = algorithm.to_ascii_uppercase().replace('-', "");
    match alg.as_str() {
        "SHA1" => Some(DigestState::Sha1(sha1::Sha1::new())),
        "MD5" => Some(DigestState::Md5(md5::Md5::new())),
        "SHA224" => None,
        "SHA256" => Some(DigestState::Sha256(sha2::Sha256::new())),
        "SHA384" => Some(DigestState::Sha384(sha2::Sha384::new())),
        "SHA512" => Some(DigestState::Sha512(sha2::Sha512::new())),
        _ => None,
    }
}

fn digest_like(state: &DigestState) -> DigestState {
    match state {
        DigestState::Md5(_) => DigestState::Md5(md5::Md5::new()),
        DigestState::Sha1(_) => DigestState::Sha1(sha1::Sha1::new()),
        DigestState::Sha256(_) => DigestState::Sha256(sha2::Sha256::new()),
        DigestState::Sha384(_) => DigestState::Sha384(sha2::Sha384::new()),
        DigestState::Sha512(_) => DigestState::Sha512(sha2::Sha512::new()),
    }
}

fn digest_algorithm(state: &DigestState) -> (&'static str, i32) {
    match state {
        DigestState::Md5(_) => ("MD5", 16),
        DigestState::Sha1(_) => ("SHA-1", 20),
        DigestState::Sha256(_) => ("SHA-256", 32),
        DigestState::Sha384(_) => ("SHA-384", 48),
        DigestState::Sha512(_) => ("SHA-512", 64),
    }
}

fn digest_update(state: &mut DigestState, bytes: &[u8]) {
    match state {
        DigestState::Md5(d) => d.update(bytes),
        DigestState::Sha1(d) => d.update(bytes),
        DigestState::Sha256(d) => d.update(bytes),
        DigestState::Sha384(d) => d.update(bytes),
        DigestState::Sha512(d) => d.update(bytes),
    }
}

fn digest_finish(state: &mut DigestState) -> Vec<u8> {
    match state {
        DigestState::Md5(d) => d.finalize_reset().to_vec(),
        DigestState::Sha1(d) => d.finalize_reset().to_vec(),
        DigestState::Sha256(d) => d.finalize_reset().to_vec(),
        DigestState::Sha384(d) => d.finalize_reset().to_vec(),
        DigestState::Sha512(d) => d.finalize_reset().to_vec(),
    }
}

fn array_len(vm: &Vm, array: V) -> usize {
    let V::Ref(h) = array else {
        return 0;
    };
    match vm.heap.get(h) {
        Some(Obj::Array { data, .. }) => data.len(),
        _ => 0,
    }
}

fn array_bytes(vm: &Vm, array: V, offset: usize, len: Option<usize>) -> Vec<u8> {
    let V::Ref(h) = array else {
        return Vec::new();
    };
    let Some(Obj::Array { data, .. }) = vm.heap.get(h) else {
        return Vec::new();
    };
    let start = offset.min(data.len());
    let end = len
        .map(|len| start.saturating_add(len).min(data.len()))
        .unwrap_or(data.len());
    data[start..end].iter().map(|v| i32v(*v) as u8).collect()
}

/// AndroidKeyStore surface used by EncryptedSharedPreferences/Tink:
/// KeyGenParameterSpec is a plain value carrier; keys are generated
/// host-side with real random bytes so software crypto (Tink's pure
/// java AES-SIV etc.) works end to end. Entries live in the KeyStore
/// host object's HostState::Map keyed by alias string refs.
fn keystore_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    _sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    use crate::jdk::{
        pseudo_get, pseudo_set, P_KS_ALGORITHM, P_KS_ALIAS, P_KS_BLOCKMODES, P_KS_KEYSIZE,
        P_KS_PADDINGS, P_KS_PURPOSES,
    };
    let this = args.first().copied().unwrap_or(V::Ref(0));
    Ok(Some(match (class, name) {
        ("Landroid/security/keystore/KeyGenParameterSpec$Builder;", "<init>") => {
            if let V::Ref(h) = this {
                pseudo_set(vm, h, P_KS_ALIAS, args.get(1).copied().unwrap_or(V::Ref(0)));
                pseudo_set(
                    vm,
                    h,
                    P_KS_PURPOSES,
                    args.get(2).copied().unwrap_or(V::I32(0)),
                );
                pseudo_set(vm, h, P_KS_KEYSIZE, V::I32(-1));
            }
            None
        }
        ("Landroid/security/keystore/KeyGenParameterSpec$Builder;", "build") => {
            let spec = host(
                vm,
                "Landroid/security/keystore/KeyGenParameterSpec;",
                HostState::Empty,
            );
            if let (V::Ref(b), V::Ref(s)) = (this, spec) {
                for k in [
                    P_KS_ALIAS,
                    P_KS_PURPOSES,
                    P_KS_KEYSIZE,
                    P_KS_BLOCKMODES,
                    P_KS_PADDINGS,
                ] {
                    if let Some(v) = pseudo_get(vm, b, k) {
                        pseudo_set(vm, s, k, v);
                    }
                }
                Some(V::Ref(s))
            } else {
                Some(V::Ref(0))
            }
        }
        ("Landroid/security/keystore/KeyGenParameterSpec$Builder;", _) => {
            // setKeySize/setBlockModes/setEncryptionPaddings/
            // setUserAuthenticationRequired/… all return the builder.
            if let V::Ref(h) = this {
                let slot = match name {
                    "setKeySize" => Some(P_KS_KEYSIZE),
                    "setBlockModes" => Some(P_KS_BLOCKMODES),
                    "setEncryptionPaddings" => Some(P_KS_PADDINGS),
                    _ => None,
                };
                if let Some(k) = slot {
                    pseudo_set(vm, h, k, args.get(1).copied().unwrap_or(V::Ref(0)));
                }
            }
            Some(this)
        }
        ("Landroid/security/keystore/KeyGenParameterSpec;", "getKeySize") => {
            let n = if let V::Ref(h) = this {
                pseudo_get(vm, h, P_KS_KEYSIZE).map(i32v).unwrap_or(-1)
            } else {
                -1
            };
            Some(V::I32(n))
        }
        ("Landroid/security/keystore/KeyGenParameterSpec;", "getKeystoreAlias") => {
            if let V::Ref(h) = this {
                pseudo_get(vm, h, P_KS_ALIAS)
            } else {
                None
            }
            .or(Some(V::Ref(0)))
        }
        ("Landroid/security/keystore/KeyGenParameterSpec;", "getPurposes") => {
            let n = if let V::Ref(h) = this {
                pseudo_get(vm, h, P_KS_PURPOSES).map(i32v).unwrap_or(0)
            } else {
                0
            };
            Some(V::I32(n))
        }
        ("Landroid/security/keystore/KeyGenParameterSpec;", "getBlockModes") => {
            if let V::Ref(h) = this {
                pseudo_get(vm, h, P_KS_BLOCKMODES)
            } else {
                None
            }
            .or(Some(V::Ref(0)))
        }
        ("Landroid/security/keystore/KeyGenParameterSpec;", "getEncryptionPaddings") => {
            if let V::Ref(h) = this {
                pseudo_get(vm, h, P_KS_PADDINGS)
            } else {
                None
            }
            .or(Some(V::Ref(0)))
        }
        ("Landroid/security/keystore/KeyGenParameterSpec;", _) => Some(V::I32(0)),
        ("Ljava/security/KeyStore;", "getInstance") => {
            let ty = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            let key = format!("keystore:{ty}");
            let h = if let Some(&h) = vm.fw_singletons.get(&key) {
                h
            } else {
                let made = host(vm, "Ljava/security/KeyStore;", HostState::Map(Vec::new()));
                if let V::Ref(h) = made {
                    vm.fw_singletons.insert(key, h);
                    h
                } else {
                    0
                }
            };
            Some(V::Ref(h))
        }
        ("Ljava/security/KeyStore;", "load") => None,
        ("Ljava/security/KeyStore;", "deleteEntry") => {
            let alias = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let drop: Vec<V> = keystore_entries(vm, this)
                .iter()
                .filter(|(k, _)| sv(vm, *k).as_deref() == Some(alias.as_str()))
                .map(|(k, _)| *k)
                .collect();
            if let Some(Obj::Host {
                state: HostState::Map(entries),
                ..
            }) = obj_mut(vm, this)
            {
                entries.retain(|(k, _)| !drop.contains(k));
            }
            None
        }
        ("Ljava/security/KeyStore;", "containsAlias") => {
            let alias = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let found = keystore_entries(vm, this)
                .iter()
                .any(|(k, _)| sv(vm, *k).as_deref() == Some(alias.as_str()));
            Some(V::I32(found as i32))
        }
        ("Ljava/security/KeyStore;", "getKey") | ("Ljava/security/KeyStore;", "getEntry") => {
            let alias = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let mut key = keystore_entries(vm, this)
                .iter()
                .find(|(k, _)| sv(vm, *k).as_deref() == Some(alias.as_str()))
                .map(|(_, v)| *v);
            // Persisted keys survive process restarts exactly like the
            // hardware-backed store — hydrate them into memory on first use.
            if key.is_none() && !alias.is_empty() {
                if let Some(bytes) = keystore_read_bytes(vm, &alias) {
                    let loaded = host(
                        vm,
                        "Ljavax/crypto/spec/SecretKeySpec;",
                        HostState::Key {
                            algorithm: "AES".to_string(),
                            bytes,
                        },
                    );
                    let av = jstr(vm, &alias);
                    if let Some(Obj::Host {
                        state: HostState::Map(entries),
                        ..
                    }) = obj_mut(vm, this)
                    {
                        entries.retain(|(k, _)| *k != av);
                        entries.push((av, loaded));
                    }
                    key = Some(loaded);
                }
            }
            match (name, key) {
                (_, None) => Some(V::Ref(0)),
                ("getKey", Some(v)) => Some(v),
                (_, Some(v)) => {
                    let entry = host(
                        vm,
                        "Ljava/security/KeyStore$SecretKeyEntry;",
                        HostState::Empty,
                    );
                    if let V::Ref(eh) = entry {
                        pseudo_set(
                            vm,
                            eh,
                            P_KS_ALIAS,
                            args.get(1).copied().unwrap_or(V::Ref(0)),
                        );
                        pseudo_set(vm, eh, P_KS_PURPOSES, v);
                    }
                    Some(entry)
                }
            }
        }
        ("Ljava/security/KeyStore$SecretKeyEntry;", "getSecretKey") => if let V::Ref(h) = this {
            pseudo_get(vm, h, P_KS_PURPOSES)
        } else {
            None
        }
        .or(Some(V::Ref(0))),
        ("Ljava/security/KeyStore;", "setKeyEntry") | ("Ljava/security/KeyStore;", "setEntry") => {
            let alias = args.get(1).copied().unwrap_or(V::Ref(0));
            let key = args.get(2).copied().unwrap_or(V::Ref(0));
            if let Some(Obj::Host {
                state: HostState::Map(entries),
                ..
            }) = obj_mut(vm, this)
            {
                entries.retain(|(k, _)| *k != alias);
                entries.push((alias, key));
            }
            None
        }
        ("Ljava/security/KeyStore;", _) => None,
        ("Ljavax/crypto/KeyGenerator;", "getInstance") => {
            let kg = host(vm, "Ljavax/crypto/KeyGenerator;", HostState::Empty);
            if let V::Ref(h) = kg {
                pseudo_set(
                    vm,
                    h,
                    P_KS_ALGORITHM,
                    args.first().copied().unwrap_or(V::Ref(0)),
                );
                pseudo_set(vm, h, P_KS_KEYSIZE, V::I32(256));
            }
            Some(kg)
        }
        ("Ljavax/crypto/KeyGenerator;", "init") => {
            // init(KeyGenParameterSpec) — harvest key size and alias.
            if let (V::Ref(h), Some(&V::Ref(spec))) = (this, args.get(1)) {
                if let Some(ks) = pseudo_get(vm, spec, P_KS_KEYSIZE) {
                    if i32v(ks) > 0 {
                        pseudo_set(vm, h, P_KS_KEYSIZE, ks);
                    }
                }
                if let Some(alias) = pseudo_get(vm, spec, P_KS_ALIAS) {
                    pseudo_set(vm, h, P_KS_ALIAS, alias);
                }
            }
            None
        }
        ("Ljavax/crypto/KeyGenerator;", "generateKey") => {
            let bits = if let V::Ref(h) = this {
                pseudo_get(vm, h, P_KS_KEYSIZE).map(i32v).unwrap_or(256)
            } else {
                256
            };
            if bits <= 0 {
                return Err(
                    vm.throw_builtin("Ljava/lang/IllegalArgumentException;", "invalid key size")
                );
            }
            // AndroidKeyStore aliased keys are generated once — a repeat
            // (or concurrent) generateKey for an existing alias must not
            // silently rotate the key, or ciphertexts made under the
            // first key become permanently unreadable (non-deterministic
            // AEADBadTag in androidx security crypto). Reuse any existing
            // in-memory or persisted key for the alias.
            if let V::Ref(h) = this {
                if let Some(alias) = pseudo_get(vm, h, P_KS_ALIAS) {
                    if let Some(astr) = sv(vm, alias) {
                        let mut existing = None;
                        if let Some(&ks) = vm.fw_singletons.get("keystore:AndroidKeyStore") {
                            if let Some(Obj::Host {
                                state: HostState::Map(entries),
                                ..
                            }) = vm.heap.get(ks)
                            {
                                existing =
                                    entries.iter().find(|(k, _)| *k == alias).map(|(_, v)| *v);
                            }
                        }
                        if existing.is_none() {
                            if let Some(bytes) = keystore_read_bytes(vm, &astr) {
                                existing = Some(host(
                                    vm,
                                    "Ljavax/crypto/spec/SecretKeySpec;",
                                    HostState::Key {
                                        algorithm: "AES".to_string(),
                                        bytes,
                                    },
                                ));
                            }
                        }
                        if let Some(key) = existing {
                            return Ok(Some(Some(key)));
                        }
                    }
                }
            }
            let len = (bits as usize) / 8;
            let mut bytes = vec![0u8; len];
            use std::io::Read;
            let mut ok = false;
            if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
                ok = f.read_exact(&mut bytes).is_ok();
            }
            if !ok {
                return Err(vm.throw_builtin(
                    "Ljava/security/NoSuchAlgorithmException;",
                    "no host randomness",
                ));
            }
            let algorithm = if let V::Ref(h) = this {
                pseudo_get(vm, h, P_KS_ALGORITHM)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_else(|| "AES".to_string())
            } else {
                "AES".to_string()
            };
            let key = host(
                vm,
                "Ljavax/crypto/spec/SecretKeySpec;",
                HostState::Key { algorithm, bytes },
            );
            // Register into the shared AndroidKeyStore under the alias.
            if let V::Ref(h) = this {
                if let Some(alias) = pseudo_get(vm, h, P_KS_ALIAS) {
                    if let Some(&ks) = vm.fw_singletons.get("keystore:AndroidKeyStore") {
                        let entries = keystore_entries(vm, V::Ref(ks));
                        let _ = entries;
                        if let Some(Obj::Host {
                            state: HostState::Map(entries),
                            ..
                        }) = obj_mut(vm, V::Ref(ks))
                        {
                            entries.retain(|(k, _)| *k != alias);
                            entries.push((alias, key));
                        }
                        // Real AndroidKeyStore keys live in hardware and
                        // survive reinstalls of the process — persist to
                        // the per-app store or every keyset encrypted
                        // under them becomes unreadable next launch.
                        if let Some(a) = sv(vm, alias) {
                            keystore_write(vm, &a, &key);
                        }
                    }
                }
            }
            Some(key)
        }
        _ => return Ok(None),
    }))
}

fn keystore_write(vm: &Vm, alias: &str, key: &V) {
    let bytes = match key {
        V::Ref(h) => match vm.heap.get(*h) {
            Some(Obj::Host {
                state: HostState::Key { bytes, .. },
                ..
            }) => bytes.clone(),
            _ => return,
        },
        _ => return,
    };
    if bytes.is_empty() {
        return;
    }
    let path = crate::jdk::io::fspath(vm, &format!("/data/local/ovelo/keystore/{alias}.bin"));
    if let Some(parent) = std::path::Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, bytes);
}

/// Raw persisted key bytes for an alias — loaded lazily into the
/// in-memory keystore so decrypt-after-restart finds the same key.
pub(crate) fn keystore_read_bytes(vm: &Vm, alias: &str) -> Option<Vec<u8>> {
    let path = crate::jdk::io::fspath(vm, &format!("/data/local/ovelo/keystore/{alias}.bin"));
    std::fs::read(path).ok().filter(|b| !b.is_empty())
}

fn keystore_entries(vm: &Vm, store: V) -> Vec<(V, V)> {
    if let V::Ref(h) = store {
        if let Some(Obj::Host {
            state: HostState::Map(entries),
            ..
        }) = vm.heap.get(h)
        {
            return entries.clone();
        }
    }
    Vec::new()
}

fn obj_mut(vm: &mut Vm, v: V) -> Option<&mut Obj> {
    if let V::Ref(h) = v {
        vm.heap.get_mut(h)
    } else {
        None
    }
}

fn key_spec_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "<init>" => {
            let (bytes, algorithm) = if args.len() >= 5 {
                let array = args.get(1).copied().unwrap_or(V::Ref(0));
                let offset = i32v(args[2]);
                let len = i32v(args[3]);
                let array_len = array_len(vm, array);
                let start = offset.max(0) as usize;
                if offset < 0
                    || len < 0
                    || start > array_len
                    || len as usize > array_len.saturating_sub(start)
                {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        "key range outside array",
                    ));
                }
                (
                    array_bytes(vm, array, start, Some(len as usize)),
                    args.get(4).and_then(|v| sv(vm, *v)).unwrap_or_default(),
                )
            } else {
                (
                    array_bytes(vm, args.get(1).copied().unwrap_or(V::Ref(0)), 0, None),
                    args.get(2).and_then(|v| sv(vm, *v)).unwrap_or_default(),
                )
            };
            replace_host_state(
                vm,
                args[0],
                "Ljavax/crypto/spec/SecretKeySpec;",
                HostState::Key { algorithm, bytes },
            );
            None
        }
        "getEncoded" => {
            let bytes = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Key { bytes, .. },
                        ..
                    }) => bytes.clone(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            Some(byte_arr(vm, &bytes))
        }
        "getAlgorithm" => {
            let algorithm = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Key { algorithm, .. },
                        ..
                    }) => algorithm.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            Some(jstr(vm, &algorithm))
        }
        _ => return Ok(None),
    }))
}

fn mac_algorithm(algorithm: &str) -> Option<String> {
    let normalized = algorithm.to_ascii_uppercase().replace(['-', '_'], "");
    matches!(
        normalized.as_str(),
        "HMACSHA1" | "HMACSHA256" | "HMACSHA384" | "HMACSHA512" | "AESCMAC"
    )
    .then_some(normalized)
}

fn mac_output_len(algorithm: &str) -> usize {
    match algorithm {
        "AESCMAC" => 16,
        "HMACMD5" => 16,
        "HMACSHA1" => 20,
        "HMACSHA256" => 32,
        "HMACSHA384" => 48,
        "HMACSHA512" => 64,
        _ => 0,
    }
}

#[allow(deprecated)]
fn mac_compute(algorithm: &str, key: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    macro_rules! compute {
        ($digest:ty) => {{
            let mut mac = hmac::Hmac::<$digest>::new_from_slice(key).ok()?;
            mac.update(data);
            Some(mac.finalize().into_bytes().to_vec())
        }};
    }
    match algorithm {
        // RFC 4493 AES-CMAC — tink's AesSiv deterministic AEAD derives
        // its S2V stream from it; no provider ships it as a bare cipher,
        // so implement the subkey derivation and CBC-MAC chain directly.
        "AESCMAC" => {
            use aes::cipher::{BlockEncrypt, KeyInit as _};
            fn aes_ecb_block(key: &[u8], input: &[u8; 16]) -> Option<[u8; 16]> {
                let mut out = [0u8; 16];
                macro_rules! go {
                    ($aes:ty) => {{
                        let cipher = <$aes>::new_from_slice(key).ok()?;
                        let mut b = *aes::cipher::generic_array::GenericArray::from_slice(input);
                        cipher.encrypt_block(&mut b);
                        out.copy_from_slice(&b);
                    }};
                }
                if key.len() == 16 {
                    go!(aes::Aes128)
                } else {
                    go!(aes::Aes256)
                }
                Some(out)
            }
            fn dbl(block: &[u8; 16]) -> [u8; 16] {
                let mut out = [0u8; 16];
                let carry = block[0] >> 7;
                for i in 0..16 {
                    let next_carry = if i + 1 < 16 { block[i + 1] >> 7 } else { 0 };
                    out[i] = (block[i] << 1) | next_carry;
                }
                if carry == 1 {
                    out[15] ^= 0x87;
                }
                out
            }
            let l = aes_ecb_block(key, &[0u8; 16])?;
            let k1 = dbl(&l);
            let k2 = dbl(&k1);
            let n = data.len().div_ceil(16).max(1);
            let complete_last = data.len().is_multiple_of(16) && !data.is_empty();
            let mut state = [0u8; 16];
            for blk in 0..n {
                let last = blk + 1 == n;
                let mut block = [0u8; 16];
                if last {
                    if complete_last {
                        let start = data.len() - 16;
                        for i in 0..16 {
                            block[i] = data[start + i] ^ k1[i];
                        }
                    } else {
                        let start = blk * 16;
                        let rem = data.len() - start;
                        block[..rem].copy_from_slice(&data[start..]);
                        block[rem] = 0x80;
                        for i in 0..16 {
                            block[i] ^= k2[i];
                        }
                    }
                } else {
                    let start = blk * 16;
                    block.copy_from_slice(&data[start..start + 16]);
                }
                for i in 0..16 {
                    block[i] ^= state[i];
                }
                state = aes_ecb_block(key, &block)?;
            }
            Some(state.to_vec())
        }
        "HMACMD5" => compute!(md5::Md5),
        "HMACSHA1" => compute!(sha1::Sha1),
        "HMACSHA256" => compute!(sha2::Sha256),
        "HMACSHA384" => compute!(sha2::Sha384),
        "HMACSHA512" => compute!(sha2::Sha512),
        _ => None,
    }
}

fn consume_mac_input(vm: &mut Vm, args: &[V], consumed: usize) {
    if args.len() != 2 {
        return;
    }
    let Some(V::Ref(h)) = args.get(1).copied() else {
        return;
    };
    let is_buffer = matches!(
        vm.heap.get(h),
        Some(Obj::Host {
            state: HostState::Slot(V::Ref(_)),
            ..
        })
    );
    if is_buffer {
        let (_, pos) = bb_bytes(vm, h);
        pseudo_set(vm, h, P_BBUF_POS, V::I32((pos + consumed) as i32));
    }
}

fn mac_input_bytes(vm: &Vm, args: &[V]) -> Vec<u8> {
    match args.len() {
        2 => match args.get(1).copied().unwrap_or(V::I32(0)) {
            v @ V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Slot(V::Ref(_)),
                    ..
                }) => bb_bytes(vm, h).0,
                _ => array_bytes(vm, v, 0, None),
            },
            v => vec![i32v(v) as u8],
        },
        4 => array_bytes(
            vm,
            args.get(1).copied().unwrap_or(V::Ref(0)),
            i32v(args[2]).max(0) as usize,
            Some(i32v(args[3]).max(0) as usize),
        ),
        _ => Vec::new(),
    }
}

fn mac_initialized(vm: &Vm, args: &[V]) -> bool {
    match args.first() {
        Some(V::Ref(h)) => match vm.heap.get(*h) {
            Some(Obj::Host {
                state: HostState::Mac { key, .. },
                ..
            }) => !key.is_empty(),
            _ => false,
        },
        _ => false,
    }
}

/// PBKDF2 key derivation: PBEKeySpec carries password/salt/
/// iteration-count/key-length, SecretKeyFactory.generateSecret runs
/// the HMAC rounds. Password-based encryption (myexpenses and most
/// encrypted-backup flows) depends on this end to end.
fn pbkdf_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    use crate::jdk::{pseudo_get, pseudo_set};
    const P_PW: u64 = u32::MAX as u64 - 300;
    const P_SALT: u64 = u32::MAX as u64 - 301;
    const P_ITER: u64 = u32::MAX as u64 - 302;
    const P_KEYLEN: u64 = u32::MAX as u64 - 303;
    let this = args.first().copied().unwrap_or(V::Ref(0));
    if class == "Ljavax/crypto/spec/PBEKeySpec;" {
        return Ok(Some(match name {
            "<init>" => {
                // (char[] pw, byte[] salt, int iter, int keyLen) — the
                // shorter forms default iter/keyLen or omit them.
                if let V::Ref(h) = this {
                    let pw = args.get(1).copied().unwrap_or(V::Ref(0));
                    pseudo_set(vm, h, P_PW, pw);
                    if let Some(&salt) = args.get(2) {
                        pseudo_set(vm, h, P_SALT, salt);
                    }
                    if let Some(&it) = args.get(3) {
                        pseudo_set(vm, h, P_ITER, it);
                    }
                    if let Some(&kl) = args.get(4) {
                        pseudo_set(vm, h, P_KEYLEN, kl);
                    }
                }
                None
            }
            "getPassword" => if let V::Ref(h) = this {
                pseudo_get(vm, h, P_PW)
            } else {
                None
            }
            .or(Some(V::Ref(0))),
            "getSalt" => if let V::Ref(h) = this {
                pseudo_get(vm, h, P_SALT)
            } else {
                None
            }
            .or(Some(V::Ref(0))),
            "getIterationCount" => {
                let n = if let V::Ref(h) = this {
                    pseudo_get(vm, h, P_ITER).map(i32v).unwrap_or(0)
                } else {
                    0
                };
                Some(V::I32(n))
            }
            "getKeyLength" => {
                let n = if let V::Ref(h) = this {
                    pseudo_get(vm, h, P_KEYLEN).map(i32v).unwrap_or(0)
                } else {
                    0
                };
                Some(V::I32(n))
            }
            _ => Some(V::I32(0)),
        }));
    }
    Ok(Some(match name {
        "getInstance" => {
            let f = host(vm, "Ljavax/crypto/SecretKeyFactory;", HostState::Empty);
            if let V::Ref(h) = f {
                pseudo_set(
                    vm,
                    h,
                    crate::jdk::P_DATA,
                    args.first().copied().unwrap_or(V::Ref(0)),
                );
            }
            Some(f)
        }
        "generateSecret" => {
            let spec = args.get(1).copied().unwrap_or(V::Ref(0));
            let (pw, salt, iter, keylen) = match spec {
                V::Ref(h) => (
                    pseudo_get(vm, h, P_PW)
                        .map(|v| char_array_text(vm, v))
                        .unwrap_or_default(),
                    pseudo_get(vm, h, P_SALT)
                        .map(|v| array_bytes(vm, v, 0, None))
                        .unwrap_or_default(),
                    pseudo_get(vm, h, P_ITER).map(i32v).unwrap_or(0).max(1) as u32,
                    pseudo_get(vm, h, P_KEYLEN).map(i32v).unwrap_or(0).max(8) as usize / 8,
                ),
                _ => (String::new(), Vec::new(), 1, 32),
            };
            let algorithm = match this {
                V::Ref(h) => pseudo_get(vm, h, crate::jdk::P_DATA)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let out_len = keylen.max(1);
            let mut dk = vec![0u8; out_len];
            let ok = if algorithm.contains("SHA256") || algorithm.contains("SHA-256") {
                pbkdf2_sha256(pw.as_bytes(), &salt, iter, &mut dk)
            } else if algorithm.contains("SHA512") || algorithm.contains("SHA-512") {
                pbkdf2_sha512(pw.as_bytes(), &salt, iter, &mut dk)
            } else {
                pbkdf2_sha1(pw.as_bytes(), &salt, iter, &mut dk)
            };
            if !ok {
                return Err(vm.throw_builtin(
                    "Ljava/security/spec/InvalidKeySpecException;",
                    "PBKDF2 derivation failed",
                ));
            }
            let key = host(
                vm,
                "Ljavax/crypto/spec/SecretKeySpec;",
                HostState::Key {
                    algorithm: algorithm.clone(),
                    bytes: dk,
                },
            );
            Some(key)
        }
        _ => Some(V::I32(0)),
    }))
}

/// RFC 2898 PBKDF2: iterate blocks, HMAC(pw, salt||INT32_BE(i)) chained.
macro_rules! pbkdf2_impl {
    ($name:ident, $hash:ty) => {
        fn $name(pw: &[u8], salt: &[u8], iter: u32, out: &mut [u8]) -> bool {
            use hmac::{Hmac, Mac};
            type Hm = Hmac<$hash>;
            let mut block = 1u32;
            let mut written = 0usize;
            while written < out.len() {
                let mut mac = match <Hm as Mac>::new_from_slice(pw) {
                    Ok(m) => m,
                    Err(_) => return false,
                };
                mac.update(salt);
                mac.update(&block.to_be_bytes());
                let mut u: Vec<u8> = mac.finalize().into_bytes().to_vec();
                let mut t = u.clone();
                for _ in 1..iter {
                    let mut mac = match <Hm as Mac>::new_from_slice(pw) {
                        Ok(m) => m,
                        Err(_) => return false,
                    };
                    mac.update(&u);
                    u = mac.finalize().into_bytes().to_vec();
                    for (tb, ub) in t.iter_mut().zip(u.iter()) {
                        *tb ^= *ub;
                    }
                }
                let take = (out.len() - written).min(t.len());
                out[written..written + take].copy_from_slice(&t[..take]);
                written += take;
                block += 1;
            }
            true
        }
    };
}
pbkdf2_impl!(pbkdf2_sha256, sha2::Sha256);
pbkdf2_impl!(pbkdf2_sha512, sha2::Sha512);
pbkdf2_impl!(pbkdf2_sha1, sha1::Sha1);

/// Read a char[] into its text — PBE passwords are char arrays.
fn char_array_text(vm: &Vm, v: V) -> String {
    if let V::Ref(h) = v {
        if let Some(Obj::Array { data, .. }) = vm.heap.get(h) {
            return data
                .iter()
                .filter_map(|c| match c {
                    V::I32(x) => char::from_u32(*x as u32),
                    _ => None,
                })
                .collect();
        }
    }
    sv(vm, v).unwrap_or_default()
}

/// javax.crypto.Cipher for AES/GCM/NoPadding — Tink's
/// AndroidKeystoreAesGcm encrypts keyset material with it, so every
/// EncryptedSharedPreferences client depends on real AES-GCM here.
/// Nonce handling follows the JCA: encrypt-inits without parameters
/// generate a random 12-byte IV exposed through getIV, decrypt-inits
/// take it from the GCMParameterSpec/IvParameterSpec.
#[allow(deprecated)]
fn cipher_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::{Aes256Gcm, Nonce};
    let this = args.first().copied().unwrap_or(V::Ref(0));
    if class == "Ljavax/crypto/spec/GCMParameterSpec;"
        || class == "Ljavax/crypto/spec/IvParameterSpec;"
    {
        return Ok(Some(match name {
            "<init>" => {
                // (tagLenBits, iv) or (iv[, off, len]) — keep the raw iv.
                let iv_index = if class == "Ljavax/crypto/spec/GCMParameterSpec;" {
                    2
                } else {
                    1
                };
                // The (tagLen, iv, off, len) form slices the nonce out
                // of a larger buffer — Tink passes the whole ciphertext
                // with the iv prefix length.
                let bytes = if args.len() >= iv_index + 3 {
                    let off =
                        i32v(args.get(iv_index + 1).copied().unwrap_or(V::I32(0))).max(0) as usize;
                    let len =
                        i32v(args.get(iv_index + 2).copied().unwrap_or(V::I32(0))).max(0) as usize;
                    args.get(iv_index)
                        .copied()
                        .map(|v| array_bytes(vm, v, off, Some(len)))
                        .unwrap_or_default()
                } else {
                    args.get(iv_index)
                        .copied()
                        .map(|v| array_bytes(vm, v, 0, None))
                        .unwrap_or_default()
                };
                if let V::Ref(h) = this {
                    let arr = byte_arr(vm, &bytes);
                    crate::jdk::pseudo_set(vm, h, crate::jdk::P_DATA, arr);
                }
                None
            }
            "getIV" => if let V::Ref(h) = this {
                crate::jdk::pseudo_get(vm, h, crate::jdk::P_DATA)
            } else {
                None
            }
            .or(Some(V::Ref(0))),
            "getTLen" => Some(V::I32(128)),
            _ => Some(V::I32(0)),
        }));
    }
    Ok(Some(match name {
        "getInstance" => {
            let transformation = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            let up = transformation.to_ascii_uppercase();
            let supported = up.starts_with("AES/GCM")
                || up.starts_with("AES/CBC")
                || up.starts_with("AES/CTR")
                || up.starts_with("AES/ECB");
            if !supported {
                return Err(vm.throw_builtin(
                    "Ljava/security/NoSuchAlgorithmException;",
                    "only AES GCM/CBC/CTR/ECB are implemented",
                ));
            }
            Some(host(
                vm,
                "Ljavax/crypto/Cipher;",
                HostState::Cipher {
                    transformation,
                    encrypt: true,
                    key: Vec::new(),
                    iv: Vec::new(),
                    aad: Vec::new(),
                    data: Vec::new(),
                },
            ))
        }
        "init" => {
            let encrypt = i32v(args.get(1).copied().unwrap_or(V::I32(1))) == 1;
            let key = match args.get(2).copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Key { bytes, .. },
                        ..
                    }) => bytes.clone(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            if key.len() != 32 && key.len() != 16 {
                return Err(vm.throw_builtin(
                    "Ljava/security/InvalidKeyException;",
                    &format!("need an AES key, got {} bytes", key.len()),
                ));
            }
            // IV from an explicit parameter spec, or freshly random for
            // encryption (mirrors AndroidKeyStore's generated nonces).
            let mut iv = match args.get(3).copied() {
                Some(V::Ref(h)) => match crate::jdk::pseudo_get(vm, h, crate::jdk::P_DATA) {
                    Some(v) => array_bytes(vm, v, 0, None),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            let gcm_init = match this {
                V::Ref(h) => matches!(
                    vm.heap.get(h),
                    Some(Obj::Host {
                        state: HostState::Cipher { transformation, .. },
                        ..
                    }) if transformation.to_ascii_uppercase().starts_with("AES/GCM")
                ),
                _ => true,
            };
            let iv_len = if gcm_init { 12 } else { 16 };
            if iv.len() != iv_len {
                if !encrypt {
                    return Err(vm.throw_builtin(
                        "Ljava/security/InvalidAlgorithmParameterException;",
                        "GCM decrypt needs a 12-byte IV",
                    ));
                }
                iv = vec![0u8; iv_len];
                use std::io::Read;
                if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
                    let _ = f.read_exact(&mut iv);
                }
            }
            if let V::Ref(h) = this {
                if let Some(Obj::Host {
                    state:
                        HostState::Cipher {
                            transformation: _,
                            encrypt: e,
                            key: k,
                            iv: v,
                            aad,
                            data,
                        },
                    ..
                }) = vm.heap.get_mut(h)
                {
                    *e = encrypt;
                    *k = key;
                    *v = iv;
                    aad.clear();
                    data.clear();
                }
            }
            None
        }
        "getIV" => {
            let iv = match this {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Cipher { iv, .. },
                        ..
                    }) => iv.clone(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            Some(byte_arr(vm, &iv))
        }
        "getOutputSize" => {
            // Tink's AesGcmJce validates doFinal's written count against
            // getOutputSize(plaintext.len) — it must include the tag.
            let input = args.get(1).map(|v| i32v(*v).max(0) as usize).unwrap_or(0);
            let size = if let V::Ref(h) = this {
                match vm.heap.get(h) {
                    Some(Obj::Host {
                        state:
                            HostState::Cipher {
                                transformation,
                                encrypt,
                                ..
                            },
                        ..
                    }) => {
                        let up = transformation.to_ascii_uppercase();
                        if up.starts_with("AES/GCM") {
                            if *encrypt {
                                input + 16
                            } else {
                                input.saturating_sub(16)
                            }
                        } else if up.contains("NOPADDING") {
                            input
                        } else {
                            // Padded block modes round up to the next block.
                            input + 16 - (input % 16)
                        }
                    }
                    _ => input,
                }
            } else {
                input
            };
            Some(V::I32(size as i32))
        }
        "updateAAD" | "updateAad" => {
            let bytes = array_bytes(vm, args.get(1).copied().unwrap_or(V::Ref(0)), 0, None);
            if let V::Ref(h) = this {
                if let Some(Obj::Host {
                    state: HostState::Cipher { aad, .. },
                    ..
                }) = vm.heap.get_mut(h)
                {
                    aad.extend_from_slice(&bytes);
                }
            }
            None
        }
        "update" => {
            // GCM buffers everything; java returns no output from update.
            let bytes = match args.len() {
                2..=6 => array_bytes(
                    vm,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                    if args.len() >= 4 {
                        i32v(args[2]).max(0) as usize
                    } else {
                        0
                    },
                    if args.len() >= 4 {
                        Some(i32v(args[3]).max(0) as usize)
                    } else {
                        None
                    },
                ),
                _ => Vec::new(),
            };
            // Output-array forms (`update(in,off,len,out[,outOff])`) must
            // process complete blocks immediately. Tink's PrfAesCmac relies
            // on this for AES-ECB single-block writes and verifies the
            // written count, throwing "Cipher didn't write full block".
            if std::env::var("OVELO_CIPHERDBG").is_ok() {
                eprintln!(
                    "[cipherdbg] update arity={} inlen={}",
                    args.len(),
                    bytes.len()
                );
            }
            if args.len() >= 5 {
                let mut written = 0usize;
                let ecb = if let V::Ref(h) = this {
                    matches!(
                        vm.heap.get(h),
                        Some(Obj::Host {
                            state: HostState::Cipher { transformation, .. },
                            ..
                        }) if transformation.to_ascii_uppercase().starts_with("AES/ECB")
                    )
                } else {
                    false
                };
                if ecb && bytes.len() % 16 == 0 {
                    if let V::Ref(h) = this {
                        let state = match vm.heap.get(h) {
                            Some(Obj::Host {
                                state: HostState::Cipher { encrypt, key, .. },
                                ..
                            }) => Some((*encrypt, key.clone())),
                            _ => None,
                        };
                        if let Some((encrypt, key)) = state {
                            use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit as _};
                            let mut outb = bytes.clone();
                            let ok = (|| -> Option<()> {
                                macro_rules! ecb_upd {
                                    ($aes:ty) => {{
                                        let cipher = <$aes>::new_from_slice(&key).ok()?;
                                        for block in outb.chunks_exact_mut(16) {
                                            let mut b = *aes::cipher::generic_array::GenericArray::from_slice(block);
                                            if encrypt {
                                                cipher.encrypt_block(&mut b);
                                            } else {
                                                cipher.decrypt_block(&mut b);
                                            }
                                            block.copy_from_slice(&b);
                                        }
                                        Some(())
                                    }};
                                }
                                if key.len() == 16 {
                                    ecb_upd!(aes::Aes128)
                                } else {
                                    ecb_upd!(aes::Aes256)
                                }
                            })();
                            if ok.is_some() {
                                let out_arr = args.get(4).copied().unwrap_or(V::Ref(0));
                                let out_off = if args.len() >= 6 {
                                    i32v(args[5]).max(0) as usize
                                } else {
                                    0
                                };
                                if let V::Ref(oh) = out_arr {
                                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(oh) {
                                        for (i, byte) in outb.iter().enumerate() {
                                            if out_off + i < data.len() {
                                                data[out_off + i] = V::I32(*byte as i8 as i32);
                                            }
                                        }
                                        written = outb.len();
                                    }
                                }
                            }
                        }
                    }
                } else {
                    // Streaming modes buffer; doFinal emits everything.
                    if let V::Ref(h) = this {
                        if let Some(Obj::Host {
                            state: HostState::Cipher { data, .. },
                            ..
                        }) = vm.heap.get_mut(h)
                        {
                            data.extend_from_slice(&bytes);
                        }
                    }
                }
                return Ok(Some(Some(V::I32(written as i32))));
            }
            if let V::Ref(h) = this {
                if let Some(Obj::Host {
                    state: HostState::Cipher { data, .. },
                    ..
                }) = vm.heap.get_mut(h)
                {
                    data.extend_from_slice(&bytes);
                }
            }
            if args.len() == 2 {
                Some(V::Ref(0))
            } else {
                Some(V::I32(0))
            }
        }
        "doFinal" => {
            if args.len() >= 2 {
                let bytes = match args.len() {
                    2 => array_bytes(vm, args.get(1).copied().unwrap_or(V::Ref(0)), 0, None),
                    4..=6 => array_bytes(
                        vm,
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                        i32v(args[2]).max(0) as usize,
                        Some(i32v(args[3]).max(0) as usize),
                    ),
                    _ => Vec::new(),
                };
                if let V::Ref(h) = this {
                    if let Some(Obj::Host {
                        state: HostState::Cipher { data, .. },
                        ..
                    }) = vm.heap.get_mut(h)
                    {
                        data.extend_from_slice(&bytes);
                    }
                }
            }
            if std::env::var("OVELO_CIPHERDBG").is_ok() {
                eprintln!("[cipherdbg] doFinal arity={}", args.len());
            }
            let state = match this {
                V::Ref(h) => match vm.heap.get_mut(h) {
                    Some(Obj::Host {
                        state:
                            HostState::Cipher {
                                transformation,
                                encrypt,
                                key,
                                iv,
                                aad,
                                data,
                            },
                        ..
                    }) => {
                        let state = (
                            transformation.clone(),
                            *encrypt,
                            key.clone(),
                            iv.clone(),
                            aad.clone(),
                            data.clone(),
                        );
                        data.clear();
                        state
                    }
                    _ => (
                        String::new(),
                        true,
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                    ),
                },
                _ => (
                    String::new(),
                    true,
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                ),
            };
            let (transformation, encrypt, key, iv, aad, data) = state;
            let datalen = data.len();
            let up = transformation.to_ascii_uppercase();
            if key.len() != 32 && key.len() != 16 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalStateException;",
                    "Cipher not initialized",
                ));
            }
            let out: Result<Vec<u8>, aes_gcm::aead::Error> = if up.starts_with("AES/ECB") {
                // Raw AES-ECB block encryption — tink's AES-CMAC (and thus
                // AesSiv deterministic AEAD) is built on single-block ECB.
                // No IV; data must be a multiple of the 16-byte block.
                use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit as _};
                if key.len() != 32 {
                    // CMAC uses AES-256 in tink but AES-128 is valid ECB
                    // too — the aes crate keys per width; support both.
                }
                let mut outb = data.clone();
                if outb.len() % 16 != 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalBlockSizeException;",
                        "ECB input must be a multiple of 16 bytes",
                    ));
                }
                let res = (|| -> Result<(), aes_gcm::aead::Error> {
                    macro_rules! ecb_go {
                        ($aes:ty) => {{
                            let cipher =
                                <$aes>::new_from_slice(&key).map_err(|_| aes_gcm::aead::Error)?;
                            for block in outb.chunks_exact_mut(16) {
                                let mut b =
                                    *aes::cipher::generic_array::GenericArray::from_slice(block);
                                if encrypt {
                                    cipher.encrypt_block(&mut b);
                                } else {
                                    cipher.decrypt_block(&mut b);
                                }
                                block.copy_from_slice(&b);
                            }
                            Ok(())
                        }};
                    }
                    if key.len() == 16 {
                        ecb_go!(aes::Aes128)
                    } else {
                        ecb_go!(aes::Aes256)
                    }
                })();
                res.map(|()| outb)
            } else if up.starts_with("AES/GCM") {
                if iv.len() != 12 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalStateException;",
                        "Cipher not initialized",
                    ));
                }
                let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| {
                    vm.throw_builtin("Ljava/security/InvalidKeyException;", "bad key")
                })?;
                #[allow(deprecated)]
                let nonce = Nonce::from_slice(&iv);
                let payload = Payload {
                    msg: &data,
                    aad: &aad,
                };
                if encrypt {
                    cipher.encrypt(nonce, payload)
                } else {
                    cipher.decrypt(nonce, payload)
                }
            } else if iv.len() != 16 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalStateException;",
                    "Cipher not initialized",
                ));
            } else if up.starts_with("AES/CBC") {
                use cbc::cipher::block_padding::NoPadding;
                use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
                let mut buf = data.clone();
                if encrypt {
                    let bs = 16;
                    let pad = !up.contains("NOPADDING");
                    if pad {
                        let n = bs - (buf.len() % bs);
                        buf.extend(std::iter::repeat_n(n as u8, n));
                    }
                    if buf.len() % bs != 0 {
                        return Err(vm.throw_builtin(
                            "Ljavax/crypto/IllegalBlockSizeException;",
                            "input not block aligned",
                        ));
                    }
                    #[allow(deprecated)]
                    let r = if key.len() == 32 {
                        cbc::Encryptor::<aes_gcm::aes::Aes256>::new(
                            cbc::cipher::generic_array::GenericArray::from_slice(&key),
                            cbc::cipher::generic_array::GenericArray::from_slice(&iv),
                        )
                        .encrypt_padded_mut::<NoPadding>(&mut buf, 0)
                        .map(|_| ())
                        .map(|()| buf.clone())
                    } else {
                        cbc::Encryptor::<aes_gcm::aes::Aes128>::new(
                            cbc::cipher::generic_array::GenericArray::from_slice(&key),
                            cbc::cipher::generic_array::GenericArray::from_slice(&iv),
                        )
                        .encrypt_padded_mut::<NoPadding>(&mut buf, 0)
                        .map(|_| ())
                        .map(|()| buf.clone())
                    };
                    r.map_err(|_| aes_gcm::aead::Error)
                } else {
                    if buf.len() % 16 != 0 {
                        return Err(vm.throw_builtin(
                            "Ljavax/crypto/IllegalBlockSizeException;",
                            "input not block aligned",
                        ));
                    }
                    #[allow(deprecated)]
                    let r = if key.len() == 32 {
                        cbc::Decryptor::<aes_gcm::aes::Aes256>::new(
                            cbc::cipher::generic_array::GenericArray::from_slice(&key),
                            cbc::cipher::generic_array::GenericArray::from_slice(&iv),
                        )
                        .decrypt_padded_mut::<NoPadding>(&mut buf)
                        .map(|o| o.to_vec())
                    } else {
                        cbc::Decryptor::<aes_gcm::aes::Aes128>::new(
                            cbc::cipher::generic_array::GenericArray::from_slice(&key),
                            cbc::cipher::generic_array::GenericArray::from_slice(&iv),
                        )
                        .decrypt_padded_mut::<NoPadding>(&mut buf)
                        .map(|o| o.to_vec())
                    };
                    match r {
                        Ok(mut plain) => {
                            if !up.contains("NOPADDING") {
                                if let Some(&n) = plain.last() {
                                    let n = n as usize;
                                    if (1..=16).contains(&n) && plain.len() >= n {
                                        plain.truncate(plain.len() - n);
                                    }
                                }
                            }
                            Ok(plain)
                        }
                        Err(_) => Err(aes_gcm::aead::Error),
                    }
                }
            } else {
                // AES/CTR — stream cipher, no padding or block alignment.
                use ctr::cipher::{KeyIvInit, StreamCipher};
                let mut buf = data.clone();
                #[allow(deprecated)]
                if key.len() == 32 {
                    let mut c = ctr::Ctr128BE::<aes_gcm::aes::Aes256>::new(
                        ctr::cipher::generic_array::GenericArray::from_slice(&key),
                        ctr::cipher::generic_array::GenericArray::from_slice(&iv),
                    );
                    c.apply_keystream(&mut buf);
                } else {
                    let mut c = ctr::Ctr128BE::<aes_gcm::aes::Aes128>::new(
                        ctr::cipher::generic_array::GenericArray::from_slice(&key),
                        ctr::cipher::generic_array::GenericArray::from_slice(&iv),
                    );
                    c.apply_keystream(&mut buf);
                }
                Ok(buf)
            };
            match out {
                Ok(bytes) => {
                    if std::env::var("OVELO_CIPHERDBG").is_ok() {
                        eprintln!(
                            "[cipherdbg] doFinal out arity={} trans={} enc={} inlen={} outlen={}",
                            args.len(),
                            up,
                            encrypt,
                            datalen,
                            bytes.len()
                        );
                    }
                    if args.len() >= 5 {
                        // doFinal(in, inOff, inLen, out[, outOff]) — Tink
                        // validates the returned bytesWritten against
                        // input+tag, so the copy must be exact.
                        let offset = if args.len() >= 6 {
                            i32v(args[5]).max(0) as usize
                        } else {
                            0
                        };
                        if let V::Ref(array_h) = args[4] {
                            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(array_h) {
                                for (i, byte) in bytes.iter().enumerate() {
                                    if let Some(slot) = data.get_mut(offset + i) {
                                        *slot = V::I32(*byte as i8 as i32);
                                    }
                                }
                            }
                        }
                        Some(V::I32(bytes.len() as i32))
                    } else {
                        Some(byte_arr(vm, &bytes))
                    }
                }
                Err(_) => {
                    return Err(
                        vm.throw_builtin("Ljavax/crypto/AEADBadTagException;", "GCM tag mismatch")
                    );
                }
            }
        }
        "getAlgorithm" => Some(jstr(vm, "AES/GCM/NoPadding")),
        _ => Some(V::I32(0)),
    }))
}

fn mac_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "getInstance" => {
            let algorithm = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            let Some(algorithm) = mac_algorithm(&algorithm) else {
                return Err(vm.throw_builtin(
                    "Ljava/security/NoSuchAlgorithmException;",
                    "unsupported Mac algorithm",
                ));
            };
            Some(host(
                vm,
                "Ljavax/crypto/Mac;",
                HostState::Mac {
                    algorithm,
                    key: Vec::new(),
                    data: Vec::new(),
                },
            ))
        }
        "init" => {
            let key = match args.get(1).copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Key { bytes, .. },
                        ..
                    }) => bytes.clone(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            if key.is_empty() {
                return Err(vm.throw_builtin("Ljava/security/InvalidKeyException;", "empty key"));
            }
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host {
                    state: HostState::Mac { key: k, data, .. },
                    ..
                }) = vm.heap.get_mut(*h)
                {
                    *k = key;
                    data.clear();
                }
            }
            None
        }
        "update" => {
            if !mac_initialized(vm, args) {
                return Err(
                    vm.throw_builtin("Ljava/lang/IllegalStateException;", "Mac not initialized")
                );
            }
            let bytes = mac_input_bytes(vm, args);
            consume_mac_input(vm, args, bytes.len());
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host {
                    state: HostState::Mac { data, .. },
                    ..
                }) = vm.heap.get_mut(*h)
                {
                    data.extend_from_slice(&bytes);
                }
            }
            None
        }
        "doFinal" => {
            if !mac_initialized(vm, args) {
                return Err(
                    vm.throw_builtin("Ljava/lang/IllegalStateException;", "Mac not initialized")
                );
            }
            let output_target = args.len() == 3;
            if output_target {
                let required = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host {
                            state: HostState::Mac { algorithm, .. },
                            ..
                        }) => mac_output_len(algorithm),
                        _ => 0,
                    },
                    _ => 0,
                };
                let offset = i32v(args[2]);
                let capacity = array_len(vm, args[1]);
                if offset < 0
                    || offset as usize > capacity
                    || required > capacity.saturating_sub(offset as usize)
                {
                    return Err(vm.throw_builtin(
                        "Ljavax/crypto/ShortBufferException;",
                        "output buffer too small",
                    ));
                }
            }
            if args.len() == 2 {
                let bytes = mac_input_bytes(vm, args);
                consume_mac_input(vm, args, bytes.len());
                if let Some(V::Ref(h)) = args.first() {
                    if let Some(Obj::Host {
                        state: HostState::Mac { data, .. },
                        ..
                    }) = vm.heap.get_mut(*h)
                    {
                        data.extend_from_slice(&bytes);
                    }
                }
            }
            let state = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get_mut(*h) {
                    Some(Obj::Host {
                        state:
                            HostState::Mac {
                                algorithm,
                                key,
                                data,
                            },
                        ..
                    }) => {
                        let state = (algorithm.clone(), key.clone(), data.clone());
                        data.clear();
                        state
                    }
                    _ => (String::new(), Vec::new(), Vec::new()),
                },
                _ => (String::new(), Vec::new(), Vec::new()),
            };
            if state.1.is_empty() {
                return Err(
                    vm.throw_builtin("Ljava/lang/IllegalStateException;", "Mac not initialized")
                );
            }
            let out = mac_compute(&state.0, &state.1, &state.2).unwrap_or_default();
            if output_target {
                let offset = i32v(args[2]).max(0) as usize;
                if let V::Ref(array_h) = args[1] {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(array_h) {
                        for (i, byte) in out.iter().enumerate() {
                            if let Some(slot) = data.get_mut(offset + i) {
                                *slot = V::I32(*byte as i8 as i32);
                            }
                        }
                    }
                }
                None
            } else {
                Some(byte_arr(vm, &out))
            }
        }
        "reset" => {
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host {
                    state: HostState::Mac { data, .. },
                    ..
                }) = vm.heap.get_mut(*h)
                {
                    data.clear();
                }
            }
            None
        }
        "getAlgorithm" => {
            let algorithm = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Mac { algorithm, .. },
                        ..
                    }) => algorithm.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            Some(jstr(vm, &algorithm))
        }
        "getMacLength" => {
            let len = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Mac { algorithm, .. },
                        ..
                    }) => mac_output_len(algorithm),
                    _ => 0,
                },
                _ => 0,
            };
            Some(V::I32(len as i32))
        }
        _ => return Ok(None),
    }))
}

fn digest_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if name == "digest" && args.len() == 4 {
        let needed = match args.first() {
            Some(V::Ref(h)) => match vm.heap.get(*h) {
                Some(Obj::Host {
                    state: HostState::Digest(state),
                    ..
                }) => digest_algorithm(state).1,
                _ => 0,
            },
            _ => 0,
        };
        if i32v(args[3]) < needed {
            return Err(vm.throw_builtin(
                "Ljava/security/DigestException;",
                "insufficient space in digest output buffer",
            ));
        }
    }
    Ok(digest_call_impl(vm, name, args))
}

fn digest_call_impl(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "getInstance" => {
            let algorithm = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            let state = digest_new(&algorithm)?;
            Some(Some(host(
                vm,
                "Ljava/security/MessageDigest;",
                HostState::Digest(Box::new(state)),
            )))
        }
        "isEqual" => {
            let a = array_bytes(vm, args.first().copied().unwrap_or(V::Ref(0)), 0, None);
            let b = array_bytes(vm, args.get(1).copied().unwrap_or(V::Ref(0)), 0, None);
            Some(Some(V::I32((a == b) as i32)))
        }
        "update" => {
            let mut buffer_pos = None;
            let bytes = match args.len() {
                2 => match args.get(1).copied().unwrap_or(V::I32(0)) {
                    v @ V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Slot(V::Ref(_)),
                            ..
                        }) => {
                            let (bytes, _pos) = bb_bytes(vm, h);
                            if let Some(lim) = pseudo_get(vm, h, P_BBUF_LIM) {
                                buffer_pos = Some((h, i32v(lim)));
                            }
                            bytes
                        }
                        _ => array_bytes(vm, v, 0, None),
                    },
                    v => vec![i32v(v) as u8],
                },
                4 => array_bytes(
                    vm,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                    i32v(args[2]).max(0) as usize,
                    Some(i32v(args[3]).max(0) as usize),
                ),
                _ => Vec::new(),
            };
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host {
                    state: HostState::Digest(state),
                    ..
                }) = vm.heap.get_mut(*h)
                {
                    digest_update(state, &bytes);
                }
            }
            if let Some((h, pos)) = buffer_pos {
                pseudo_set(vm, h, P_BBUF_POS, V::I32(pos));
            }
            Some(None)
        }
        "digest" => {
            if args.len() == 2 {
                let bytes = array_bytes(vm, args[1], 0, None);
                if let Some(V::Ref(h)) = args.first() {
                    if let Some(Obj::Host {
                        state: HostState::Digest(state),
                        ..
                    }) = vm.heap.get_mut(*h)
                    {
                        digest_update(state, &bytes);
                    }
                }
            }
            let out = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get_mut(*h) {
                    Some(Obj::Host {
                        state: HostState::Digest(state),
                        ..
                    }) => digest_finish(state),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            if args.len() == 4 {
                let offset = i32v(args[2]).max(0) as usize;
                let len = i32v(args[3]).max(0) as usize;
                let mut written = 0usize;
                if let V::Ref(array_h) = args[1] {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(array_h) {
                        for (i, byte) in out.iter().take(len).enumerate() {
                            if let Some(slot) = data.get_mut(offset + i) {
                                *slot = V::I32(*byte as i8 as i32);
                                written += 1;
                            }
                        }
                    }
                }
                return Some(Some(V::I32(written as i32)));
            }
            Some(Some(byte_arr(vm, &out)))
        }
        "reset" => {
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host {
                    state: HostState::Digest(state),
                    ..
                }) = vm.heap.get_mut(*h)
                {
                    **state = digest_like(state);
                }
            }
            Some(None)
        }
        "getAlgorithm" => {
            let algorithm = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Digest(state),
                        ..
                    }) => digest_algorithm(state).0,
                    _ => "",
                },
                _ => "",
            };
            Some(Some(jstr(vm, algorithm)))
        }
        "getDigestLength" => {
            let len = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Digest(state),
                        ..
                    }) => digest_algorithm(state).1,
                    _ => 0,
                },
                _ => 0,
            };
            Some(Some(V::I32(len)))
        }
        "toString" => {
            let algorithm = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Digest(state),
                        ..
                    }) => digest_algorithm(state).0,
                    _ => "",
                },
                _ => "",
            };
            Some(Some(jstr(vm, &format!("MessageDigest<{algorithm}>"))))
        }
        _ => None,
    }
}

fn byte_arr(vm: &mut Vm, bytes: &[u8]) -> V {
    arr(
        vm,
        "B",
        bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect(),
    )
}

/// Recursively snapshot the bytes behind a small input-stream chain.
/// ZipInputStream is normally constructed around resource/asset byte
/// streams; eagerly buffering those streams is sufficient for the APK
/// resource zips this runtime targets.
fn byte_stream_snapshot(vm: &Vm, v: V, depth: usize) -> Option<(std::rc::Rc<Vec<u8>>, usize)> {
    if depth > 8 {
        return None;
    }
    let V::Ref(h) = v else { return None };
    if let Some(Obj::Host {
        state: HostState::Bytes(bytes, pos),
        ..
    }) = vm.heap.get(h)
    {
        return Some((bytes.clone(), *pos));
    }
    let inner = pseudo_get(vm, h, P_DATA)
        .or_else(|| {
            [
                "Ljava/io/FilterInputStream;",
                "Ljava/io/BufferedInputStream;",
                "Ljava/io/InputStream;",
            ]
            .iter()
            .find_map(|owner| field_get(vm, h, owner, "in"))
        })
        .and_then(|v| match v {
            V::Ref(inner) if inner != 0 && inner != h => Some(V::Ref(inner)),
            _ => None,
        })?;
    byte_stream_snapshot(vm, inner, depth + 1)
}

fn zip_stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let this = args.first().copied().unwrap_or(V::Ref(0));
    match name {
        "<init>" => {
            let source = args.get(1).copied().unwrap_or(V::Ref(0));
            let (bytes, _) = byte_stream_snapshot(vm, source, 0)
                .unwrap_or_else(|| (std::rc::Rc::new(Vec::new()), 0));
            let data = bytes.as_ref().clone();
            let mut entries = ovelo_apk::zip::parse_central_directory(
                &data,
                &ovelo_apk::zip::ZipLimits::default(),
            )
            .map(|(_, entries)| entries)
            .unwrap_or_default();
            // ZipInputStream exposes local-file order; central-directory
            // order normally agrees, but the format does not require it.
            entries.sort_by_key(|entry| entry.local_header_offset);
            replace_host_state(
                vm,
                this,
                "Ljava/util/zip/ZipInputStream;",
                HostState::ZipStream {
                    bytes: std::rc::Rc::new(data),
                    entries: std::rc::Rc::new(entries),
                    next: 0,
                    current: None,
                    pos: 0,
                },
            );
            Some(None)
        }
        "getNextEntry" => {
            enum Next {
                End,
                Entry {
                    bytes: std::rc::Rc<Vec<u8>>,
                    entry: ovelo_apk::zip::CentralEntry,
                },
            }
            let action = match this {
                V::Ref(h) => match vm.heap.get_mut(h) {
                    Some(Obj::Host {
                        state:
                            HostState::ZipStream {
                                bytes,
                                entries,
                                next,
                                current,
                                pos,
                            },
                        ..
                    }) => {
                        if *next >= entries.len() {
                            Next::End
                        } else {
                            let entry = entries[*next].clone();
                            *next += 1;
                            let data = ovelo_apk::zip::read_entry(bytes, &entry)
                                .ok()
                                .unwrap_or_default();
                            let current_bytes = std::rc::Rc::new(data);
                            *current = Some(current_bytes.clone());
                            *pos = 0;
                            Next::Entry {
                                bytes: bytes.clone(),
                                entry,
                            }
                        }
                    }
                    _ => Next::End,
                },
                _ => Next::End,
            };
            match action {
                Next::End => Some(Some(V::Ref(0))),
                Next::Entry { bytes, entry, .. } => Some(Some(host(
                    vm,
                    "Ljava/util/zip/ZipEntry;",
                    HostState::ZipEntry {
                        bytes,
                        entry,
                        cert_der: None,
                    },
                ))),
            }
        }
        "closeEntry" => {
            if let V::Ref(h) = this {
                if let Some(Obj::Host {
                    state: HostState::ZipStream { current, pos, .. },
                    ..
                }) = vm.heap.get_mut(h)
                {
                    *current = None;
                    *pos = 0;
                }
            }
            Some(None)
        }
        "available" => {
            let n = match this {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::ZipStream { current, pos, .. },
                        ..
                    }) => current.as_ref().is_some_and(|bytes| *pos < bytes.len()) as i32,
                    _ => 0,
                },
                _ => 0,
            };
            Some(Some(V::I32(n)))
        }
        "close" => {
            if let V::Ref(h) = this {
                if let Some(Obj::Host {
                    state:
                        HostState::ZipStream {
                            current,
                            pos,
                            next,
                            entries,
                            ..
                        },
                    ..
                }) = vm.heap.get_mut(h)
                {
                    *current = None;
                    *pos = 0;
                    *next = entries.len();
                }
            }
            Some(None)
        }
        "read" => {
            enum ReadOut {
                One(i32),
                Chunk(Vec<u8>),
                End,
            }
            let want = if args.len() > 3 {
                i64v(args[3]).max(0) as usize
            } else {
                match args.get(1) {
                    Some(V::Ref(ah)) => match vm.heap.get(*ah) {
                        Some(Obj::Array { data, .. }) => data.len(),
                        _ => 0,
                    },
                    _ => 0,
                }
            };
            let out = match this {
                V::Ref(h) => match vm.heap.get_mut(h) {
                    Some(Obj::Host {
                        state: HostState::ZipStream { current, pos, .. },
                        ..
                    }) => {
                        let Some(bytes) = current.clone() else {
                            return Some(Some(V::I32(-1)));
                        };
                        if *pos >= bytes.len() {
                            ReadOut::End
                        } else if args.len() == 1 {
                            let b = bytes[*pos] as i32;
                            *pos += 1;
                            ReadOut::One(b)
                        } else {
                            let n = want.min(bytes.len() - *pos);
                            let chunk = bytes[*pos..*pos + n].to_vec();
                            *pos += n;
                            ReadOut::Chunk(chunk)
                        }
                    }
                    _ => ReadOut::End,
                },
                _ => ReadOut::End,
            };
            match out {
                ReadOut::One(b) => Some(Some(V::I32(b))),
                ReadOut::End => Some(Some(V::I32(-1))),
                ReadOut::Chunk(chunk) => {
                    let off = if args.len() > 3 {
                        i64v(args[2]).max(0) as usize
                    } else {
                        0
                    };
                    if let Some(V::Ref(dst)) = args.get(1) {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(*dst) {
                            for (i, b) in chunk.iter().enumerate() {
                                if let Some(slot) = data.get_mut(off + i) {
                                    *slot = V::I32(*b as i8 as i32);
                                }
                            }
                        }
                    }
                    Some(Some(V::I32(chunk.len() as i32)))
                }
            }
        }
        _ => None,
    }
}

fn zip_file_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    if name == "<init>" {
        let arg = args.get(1).copied().unwrap_or(V::Ref(0));
        let bytes = stream_arg_path(vm, arg)
            .and_then(|p| std::fs::read(fspath(vm, &p)).ok())
            .unwrap_or_default();
        let entries =
            ovelo_apk::zip::parse_central_directory(&bytes, &ovelo_apk::zip::ZipLimits::default())
                .map(|(_, entries)| entries)
                .unwrap_or_default();
        let cert_der = if class == "Ljava/util/jar/JarFile;" {
            ovelo_apk::sig::verify_v1(&bytes).ok().and_then(|infos| {
                infos
                    .first()
                    .map(|info| std::rc::Rc::new(info.cert_der.clone()))
            })
        } else {
            None
        };
        replace_host_state(
            vm,
            args[0],
            class,
            HostState::ZipArchive {
                bytes: std::rc::Rc::new(bytes),
                entries: std::rc::Rc::new(entries),
                cert_der,
            },
        );
        return Some(None);
    }
    let archive = match args.first() {
        Some(V::Ref(h)) => match vm.heap.get(*h) {
            Some(Obj::Host {
                state:
                    HostState::ZipArchive {
                        bytes,
                        entries,
                        cert_der,
                    },
                ..
            }) => Some((bytes.clone(), entries.clone(), cert_der.clone())),
            _ => None,
        },
        _ => None,
    };
    let Some((bytes, entries, cert_der)) = archive else {
        return Some(Some(stub_ret(vm, "")));
    };
    match name {
        "close" => Some(None),
        "size" => Some(Some(V::I32(entries.len() as i32))),
        "getEntry" | "getJarEntry" => {
            let wanted = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let entry = entries.iter().find(|e| e.name == wanted).cloned();
            let Some(entry) = entry else {
                return Some(Some(V::Ref(0)));
            };
            let desc = if class == "Ljava/util/jar/JarFile;" {
                "Ljava/util/jar/JarEntry;"
            } else {
                "Ljava/util/zip/ZipEntry;"
            };
            Some(Some(host(
                vm,
                desc,
                HostState::ZipEntry {
                    bytes,
                    entry,
                    cert_der,
                },
            )))
        }
        "getInputStream" => Some(Some(zip_input_stream(
            vm,
            args.get(1).copied().unwrap_or(V::Ref(0)),
        ))),
        "entries" => {
            let desc = if class == "Ljava/util/jar/JarFile;" {
                "Ljava/util/jar/JarEntry;"
            } else {
                "Ljava/util/zip/ZipEntry;"
            };
            let items = entries
                .iter()
                .cloned()
                .map(|entry| {
                    host(
                        vm,
                        desc,
                        HostState::ZipEntry {
                            bytes: bytes.clone(),
                            entry,
                            cert_der: cert_der.clone(),
                        },
                    )
                })
                .collect();
            Some(Some(host(
                vm,
                "Ljava/util/Enumeration;",
                HostState::Iter(std::rc::Rc::new(items), 0),
            )))
        }
        "getManifest" => Some(Some(host(vm, "Ljava/util/jar/Manifest;", HostState::Empty))),
        _ => Some(Some(stub_ret(vm, ""))),
    }
}

fn signer_arr(vm: &mut Vm, cert_der: Option<std::rc::Rc<Vec<u8>>>) -> V {
    let Some(der) = cert_der else {
        return arr(vm, "Ljava/security/CodeSigner;", vec![]);
    };
    let cert = host(
        vm,
        "Ljava/security/cert/X509Certificate;",
        HostState::Bytes(der, 0),
    );
    let path = host(
        vm,
        "Ljava/security/cert/CertPath;",
        HostState::List(vec![cert]),
    );
    let signer = host(
        vm,
        "Ljava/security/CodeSigner;",
        HostState::List(vec![path]),
    );
    arr(vm, "Ljava/security/CodeSigner;", vec![signer])
}

fn zip_entry_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let entry = match args.first() {
        Some(V::Ref(h)) => match vm.heap.get(*h) {
            Some(Obj::Host {
                state:
                    HostState::ZipEntry {
                        bytes,
                        entry,
                        cert_der,
                    },
                ..
            }) => Some((bytes.clone(), entry.clone(), cert_der.clone())),
            _ => None,
        },
        _ => None,
    };
    let Some((bytes, entry, cert_der)) = entry else {
        return Some(Some(stub_ret(vm, "")));
    };
    match name {
        "getName" => Some(Some(jstr(vm, &entry.name))),
        "getSize" => Some(Some(V::I64(entry.uncompressed_size as i64))),
        "getCompressedSize" => Some(Some(V::I64(entry.compressed_size as i64))),
        "getCrc" => Some(Some(V::I64(entry.crc32 as i64))),
        "getMethod" => Some(Some(V::I32(entry.method as i32))),
        "isDirectory" => Some(Some(V::I32(entry.name.ends_with('/') as i32))),
        // The archive signature has already been verified by ovelo-apk;
        // expose an empty attribute map so callers can inspect digest names
        // without treating signed entries as unsigned.
        "getAttributes" => Some(Some(host(
            vm,
            "Ljava/util/HashMap;",
            HostState::Map(vec![]),
        ))),
        "getCodeSigners" => Some(Some(signer_arr(vm, cert_der))),
        "getCertificates" => {
            let cert = cert_der.map(|der| {
                host(
                    vm,
                    "Ljava/security/cert/X509Certificate;",
                    HostState::Bytes(der, 0),
                )
            });
            Some(Some(arr(
                vm,
                "Ljava/security/cert/Certificate;",
                cert.into_iter().collect(),
            )))
        }
        _ => {
            let _ = bytes;
            Some(Some(stub_ret(vm, "")))
        }
    }
}

fn zip_input_stream(vm: &mut Vm, entry_obj: V) -> V {
    let entry = match entry_obj {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::ZipEntry { bytes, entry, .. },
                ..
            }) => Some((bytes.clone(), entry.clone())),
            _ => None,
        },
        _ => None,
    };
    let bytes = entry
        .and_then(|(bytes, entry)| ovelo_apk::zip::read_entry(&bytes, &entry).ok())
        .unwrap_or_default();
    host(
        vm,
        "Ljava/io/ByteArrayInputStream;",
        HostState::Bytes(std::rc::Rc::new(bytes), 0),
    )
}

fn cert_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    match (class, name) {
        ("Ljava/security/CodeSigner;", "getSignerCertPath") => match args.first() {
            Some(V::Ref(h)) => match vm.heap.get(*h) {
                Some(Obj::Host {
                    state: HostState::List(items),
                    ..
                }) => Some(Some(items.first().copied().unwrap_or(V::Ref(0)))),
                _ => Some(Some(V::Ref(0))),
            },
            _ => Some(Some(V::Ref(0))),
        },
        ("Ljava/security/cert/CertPath;", "getCertificates") => match args.first() {
            Some(V::Ref(h)) => match vm.heap.get(*h) {
                Some(Obj::Host {
                    state: HostState::List(items),
                    ..
                }) => Some(Some(host(
                    vm,
                    "Ljava/util/ArrayList;",
                    HostState::List(items.clone()),
                ))),
                _ => Some(Some(host(
                    vm,
                    "Ljava/util/ArrayList;",
                    HostState::List(vec![]),
                ))),
            },
            _ => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(vec![]),
            ))),
        },
        (_, "getSubjectAlternativeNames") => {
            let der = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Bytes(bytes, _),
                        ..
                    }) => Some(bytes.clone()),
                    _ => None,
                },
                _ => None,
            };
            let mut entries = vec![];
            if let Some(der) = der {
                if let Ok((_, cert)) = x509_parser::certificate::X509Certificate::from_der(&der) {
                    if let Ok(Some(san)) = cert.subject_alternative_name() {
                        for name in &san.value.general_names {
                            let (kind, value) = match name {
                                x509_parser::extensions::GeneralName::DNSName(dns) => {
                                    (2, (*dns).to_string())
                                }
                                x509_parser::extensions::GeneralName::IPAddress(ip) => {
                                    let text = match ip.len() {
                                        4 => format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]),
                                        16 => {
                                            let mut parts = [0u16; 8];
                                            for (i, part) in parts.iter_mut().enumerate() {
                                                *part =
                                                    u16::from_be_bytes([ip[i * 2], ip[i * 2 + 1]]);
                                            }
                                            parts
                                                .iter()
                                                .map(|p| format!("{p:x}"))
                                                .collect::<Vec<_>>()
                                                .join(":")
                                        }
                                        _ => String::new(),
                                    };
                                    (7, text)
                                }
                                _ => continue,
                            };
                            let value = jstr(vm, &value);
                            let kind = super::boxed_integer(vm, kind);
                            let entry = host(
                                vm,
                                "Ljava/util/ArrayList;",
                                HostState::List(vec![kind, value]),
                            );
                            entries.push(entry);
                        }
                    }
                }
            }
            Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(entries),
            )))
        }
        (_, "getSubjectDN") | (_, "getIssuerDN") => {
            let der = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Bytes(bytes, _),
                        ..
                    }) => Some(bytes.clone()),
                    _ => None,
                },
                _ => None,
            };
            let text = der
                .and_then(|der| {
                    x509_parser::certificate::X509Certificate::from_der(&der)
                        .ok()
                        .map(|(_, cert)| {
                            if name == "getSubjectDN" {
                                cert.subject().to_string()
                            } else {
                                cert.issuer().to_string()
                            }
                        })
                })
                .unwrap_or_default();
            Some(Some(host(
                vm,
                "Ljava/security/Principal;",
                HostState::StrBuf(text),
            )))
        }
        (_, "getName") if class == "Ljava/security/Principal;" => {
            let text = args
                .first()
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            Some(Some(jstr(vm, &text)))
        }
        (_, "getPublicKey") => {
            let der = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Bytes(bytes, _),
                        ..
                    }) => Some(bytes.clone()),
                    _ => None,
                },
                _ => None,
            };
            let key = der
                .and_then(|der| {
                    x509_parser::certificate::X509Certificate::from_der(&der)
                        .ok()
                        .map(|(_, cert)| cert.public_key().raw.to_vec())
                })
                .unwrap_or_default();
            Some(Some(host(
                vm,
                "Ljava/security/PublicKey;",
                HostState::Bytes(std::rc::Rc::new(key), 0),
            )))
        }
        (_, "getAlgorithm") => {
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host {
                    state: HostState::Key { algorithm, .. },
                    ..
                }) = vm.heap.get(*h)
                {
                    let algorithm = algorithm.clone();
                    return Some(Some(jstr(vm, &algorithm)));
                }
            }
            let algorithm = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Bytes(bytes, _),
                        ..
                    }) => x509_parser::certificate::X509Certificate::from_der(bytes)
                        .ok()
                        .map(|(_, cert)| match cert.public_key().parsed() {
                            Ok(x509_parser::public_key::PublicKey::RSA(_)) => "RSA",
                            Ok(x509_parser::public_key::PublicKey::EC(_)) => "EC",
                            Ok(x509_parser::public_key::PublicKey::DSA(_)) => "DSA",
                            _ => "unknown",
                        })
                        .unwrap_or("unknown"),
                    _ => "unknown",
                },
                _ => "unknown",
            };
            Some(Some(jstr(vm, algorithm)))
        }
        (_, "getFormat") => Some(Some(jstr(vm, "X.509"))),
        (_, "getEncoded") => {
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host {
                    state: HostState::Key { bytes, .. },
                    ..
                }) = vm.heap.get(*h)
                {
                    let bytes = bytes.clone();
                    return Some(Some(byte_arr(vm, &bytes)));
                }
            }
            let bytes = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Bytes(bytes, pos),
                        ..
                    }) => bytes[*pos..].to_vec(),
                    _ => vec![],
                },
                _ => vec![],
            };
            Some(Some(byte_arr(vm, &bytes)))
        }
        (_, "getType") => Some(Some(jstr(vm, "X.509"))),
        _ => Some(Some(stub_ret(vm, ""))),
    }
}

fn xml_stream_ctor(vm: &mut Vm, args: &[V]) -> ovelo_error::Result<Option<V>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let arg = args.get(1).copied().unwrap_or(V::Ref(0));
    let Some(path) = stream_arg_path(vm, arg) else {
        return Ok(None);
    };
    let Ok(bytes) = std::fs::read(fspath(vm, &path)) else {
        return Ok(None);
    };
    let chars: Vec<u16> = String::from_utf8_lossy(&bytes).encode_utf16().collect();
    let state = HostState::Chars(std::rc::Rc::new(chars), 0, 0);
    let instance = match vm.heap.get(this) {
        Some(Obj::Instance { class_idx, fields }) => Some((*class_idx, fields.clone())),
        _ => None,
    };
    if let Some((class_idx, fields)) = instance {
        if let Some(o) = vm.heap.get_mut(this) {
            *o = Obj::Host {
                class_idx,
                desc: "Lorg/apache/commons/io/input/XmlStreamReader;".to_string(),
                fields,
                state,
            };
        }
    } else if let Some(Obj::Host { state: st, .. }) = vm.heap.get_mut(this) {
        *st = state;
    }
    Ok(None)
}

fn xml_stream_read(vm: &mut Vm, args: &[V]) -> ovelo_error::Result<Option<V>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let buf = match args.get(1) {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
    let want = args
        .get(3)
        .map(|v| i64v(*v).max(0) as usize)
        .unwrap_or(usize::MAX);
    let chunk = match vm.heap.get_mut(this) {
        Some(Obj::Host {
            state: HostState::Chars(data, pos, _),
            ..
        }) => {
            if *pos >= data.len() {
                return Ok(Some(V::I32(-1)));
            }
            let n = want.min(data.len() - *pos);
            let chunk: Vec<u16> = data[*pos..*pos + n].to_vec();
            *pos += n;
            chunk
        }
        _ => return Ok(Some(V::I32(-1))),
    };
    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(buf) {
        for (i, c) in chunk.iter().enumerate() {
            if let Some(slot) = data.get_mut(off + i) {
                *slot = V::I32(*c as i32);
            }
        }
    }
    Ok(Some(V::I32(chunk.len() as i32)))
}

pub(crate) fn install(vm: &mut Vm) {
    let class = "Lorg/apache/commons/io/input/XmlStreamReader;";
    let _ = vm.register_host(
        class,
        "<init>",
        "(Ljava/io/File;)V",
        std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
            xml_stream_ctor(vm, a)
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        class,
        "read",
        "([CII)I",
        std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
            xml_stream_read(vm, a)
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        class,
        "close",
        "()V",
        std::rc::Rc::new(std::cell::RefCell::new(|_: &mut Vm, _: &[V]| Ok(None)))
            as crate::HostCall,
    );

    // jsoup's StringBuilder pool depends on several layers of ThreadLocal,
    // SoftReference and lambda plumbing. Keep the observable contract — an
    // empty builder from borrowBuilder and its string from releaseBuilder —
    // independent of that fragile plumbing.
    let jsoup = "Lorg/jsoup/internal/StringUtil;";
    let _ = vm.register_host(
        jsoup,
        "borrowBuilder",
        "()Ljava/lang/StringBuilder;",
        std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, _: &[V]| {
            Ok(Some(host(
                vm,
                "Ljava/lang/StringBuilder;",
                HostState::StrBuf(String::new()),
            )))
        })) as crate::HostCall,
    );
    let _ = vm.register_host(
        jsoup,
        "releaseBuilder",
        "(Ljava/lang/StringBuilder;)Ljava/lang/String;",
        std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
            let text = match a.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => match vm.heap.get_mut(h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(s),
                        ..
                    }) => {
                        let out = s.clone();
                        s.clear();
                        out
                    }
                    _ => vm
                        .call_virtual(h, "toString", &[])
                        .ok()
                        .flatten()
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_default(),
                },
                _ => String::new(),
            };
            Ok(Some(jstr(vm, &text)))
        })) as crate::HostCall,
    );
}

/// The guest path a stream ctor argument points at: `File` (Path host),
/// `String`, or `Uri`/`file:` string. None for other objects.
pub(crate) fn stream_arg_path(vm: &Vm, v: V) -> Option<String> {
    let V::Ref(h) = v else { return None };
    let raw = match vm.heap.get(h) {
        Some(Obj::Str(s)) => s.clone(),
        Some(Obj::Host {
            state: HostState::Path(s) | HostState::StrBuf(s) | HostState::Regex(s),
            ..
        }) => s.clone(),
        _ => return None,
    };
    Some(raw.strip_prefix("file://").unwrap_or(&raw).to_string())
}

// ---------------------------------------------------------------------
// java.net sockets. These are host-backed blocking sockets; TLS uses the
// same rustls stack as the higher-level HTTP interception.

const P_INET_HOST: u32 = u32::MAX - 919;
const P_INET_PORT: u32 = u32::MAX - 920;
const P_SOCKET_TLS: u32 = u32::MAX - 921;
const P_SOCKET_PEER: u32 = u32::MAX - 922;
const P_SESSION_PEER_CERTS: u32 = u32::MAX - 923;
const P_SESSION_PROTOCOL: u32 = u32::MAX - 924;
const P_SESSION_CIPHER: u32 = u32::MAX - 925;

fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    crc
}

fn crc32_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return None;
    };
    match name {
        "<init>" => {
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                *state = HostState::Slot(V::I32(-1));
            }
            Some(None)
        }
        "update" => {
            let mut crc = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::Slot(V::I32(c)),
                    ..
                }) => *c as u32,
                _ => u32::MAX,
            };
            match args.get(1).copied() {
                Some(V::Ref(h)) => {
                    let bytes = inflater_bytes(vm, V::Ref(h));
                    let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                    let len = args
                        .get(3)
                        .map(|v| i64v(*v).max(0) as usize)
                        .unwrap_or(bytes.len().saturating_sub(off));
                    crc = crc32_update(
                        crc,
                        &bytes[off.min(bytes.len())..(off + len).min(bytes.len())],
                    );
                }
                Some(v) => crc = crc32_update(crc, &[i64v(v) as u8]),
                None => {}
            }
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                *state = HostState::Slot(V::I32(crc as i32));
            }
            Some(None)
        }
        "getValue" => {
            let crc = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::Slot(V::I32(c)),
                    ..
                }) => *c as u32,
                _ => u32::MAX,
            } ^ u32::MAX;
            Some(Some(V::I64(crc as i64)))
        }
        "reset" => {
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                *state = HostState::Slot(V::I32(-1));
            }
            Some(None)
        }
        _ => None,
    }
}

fn inflater_bytes(vm: &Vm, v: V) -> Vec<u8> {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => data.iter().map(|v| i64v(*v) as u8).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn inflater_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    Ok(match name {
        "<init>" => {
            let nowrap = args.get(1).map(|v| i32v(*v) != 0).unwrap_or(false);
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                *state = HostState::Inflater(Box::new(InflaterState {
                    engine: flate2::Decompress::new(!nowrap),
                    input: Vec::new(),
                    pos: 0,
                    zlib_header: !nowrap,
                    finished: false,
                }));
            }
            Some(None)
        }
        "setInput" => {
            let bytes = inflater_bytes(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
            let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
            let len = args
                .get(3)
                .map(|v| i64v(*v).max(0) as usize)
                .unwrap_or(bytes.len().saturating_sub(off));
            if let Some(Obj::Host {
                state: HostState::Inflater(st),
                ..
            }) = vm.heap.get_mut(this)
            {
                st.input = bytes.into_iter().skip(off).take(len).collect();
                st.pos = 0;
            }
            Some(None)
        }
        "inflate" => {
            let dst = args.get(1).copied().unwrap_or(V::Ref(0));
            let cap = match dst {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.len(),
                    _ => 0,
                },
                _ => 0,
            };
            let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
            let want = args
                .get(3)
                .map(|v| i64v(*v).max(0) as usize)
                .unwrap_or(cap.saturating_sub(off))
                .min(cap.saturating_sub(off));
            let mut produced = 0usize;
            let mut out = vec![0u8; want];
            let mut err = None;
            if let Some(Obj::Host {
                state: HostState::Inflater(st),
                ..
            }) = vm.heap.get_mut(this)
            {
                if st.finished || want == 0 {
                    produced = 0;
                } else {
                    let input = st.input.clone();
                    let before_in = st.engine.total_in();
                    let before_out = st.engine.total_out();
                    match st.engine.decompress(
                        &input[st.pos.min(input.len())..],
                        &mut out,
                        flate2::FlushDecompress::None,
                    ) {
                        Ok(status) => {
                            let consumed = (st.engine.total_in() - before_in) as usize;
                            produced = (st.engine.total_out() - before_out) as usize;
                            st.pos = (st.pos + consumed).min(st.input.len());
                            if matches!(status, flate2::Status::StreamEnd) {
                                st.finished = true;
                            }
                        }
                        Err(e) => err = Some(e.to_string()),
                    }
                }
            }
            if let Some(e) = err {
                return Err(vm.throw_builtin("Ljava/util/zip/DataFormatException;", &e));
            }
            if let (V::Ref(dh), true) = (dst, produced != 0) {
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dh) {
                    for (i, b) in out.iter().take(produced).enumerate() {
                        if off + i < data.len() {
                            data[off + i] = V::I32(*b as i8 as i32);
                        }
                    }
                }
            }
            Some(Some(V::I32(produced as i32)))
        }
        "needsInput" => {
            let r = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::Inflater(st),
                    ..
                }) => st.pos >= st.input.len(),
                _ => true,
            };
            Some(Some(V::I32(r as i32)))
        }
        "finished" => {
            let r = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::Inflater(st),
                    ..
                }) => st.finished,
                _ => true,
            };
            Some(Some(V::I32(r as i32)))
        }
        "getRemaining" => {
            let r = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::Inflater(st),
                    ..
                }) => st.input.len().saturating_sub(st.pos),
                _ => 0,
            };
            Some(Some(V::I32(r as i32)))
        }
        "reset" => {
            if let Some(Obj::Host {
                state: HostState::Inflater(st),
                ..
            }) = vm.heap.get_mut(this)
            {
                st.engine.reset(st.zlib_header);
                st.input.clear();
                st.pos = 0;
                st.finished = false;
            }
            Some(None)
        }
        "end" => {
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                if matches!(state, HostState::Inflater(_)) {
                    *state = HostState::Empty;
                }
            }
            Some(None)
        }
        "needsDictionary" => Some(Some(V::I32(0))),
        "getBytesRead" | "getBytesWritten" => {
            let r = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::Inflater(st),
                    ..
                }) => {
                    if name == "getBytesRead" {
                        st.engine.total_in()
                    } else {
                        st.engine.total_out()
                    }
                }
                _ => 0,
            };
            Some(Some(V::I64(r as i64)))
        }
        "getAdler" => Some(Some(V::I64(0))),
        _ => return Ok(None),
    })
}

fn socket_shared() -> HostState {
    HostState::Socket(std::rc::Rc::new(std::cell::RefCell::new(
        SocketState::default(),
    )))
}

fn inet_host_port(vm: &Vm, v: V) -> Option<(String, u16)> {
    let V::Ref(h) = v else { return None };
    if h == 0 {
        return None;
    }
    let host = pseudo_get(vm, h, P_INET_HOST)
        .and_then(|v| sv(vm, v))
        .or_else(|| s(vm, h))
        .unwrap_or_default();
    let port = pseudo_get(vm, h, P_INET_PORT).map(i32v).unwrap_or(0);
    if host.is_empty() || port <= 0 || port > u16::MAX as i32 {
        None
    } else {
        Some((host, port as u16))
    }
}

fn inet_address_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "getByName" | "getByAddress" => {
            let host_name_s = args
                .first()
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_else(|| "localhost".into());
            Some(Some(host(
                vm,
                "Ljava/net/InetAddress;",
                HostState::StrBuf(host_name_s),
            )))
        }
        "getAllByName" => {
            let host_name_s = args
                .first()
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_else(|| "localhost".into());
            let one = host(vm, "Ljava/net/InetAddress;", HostState::StrBuf(host_name_s));
            Some(Some(arr(vm, "Ljava/net/InetAddress;", vec![one])))
        }
        "getHostName" | "getHostAddress" | "toString" => {
            let h = args.first().copied().unwrap_or(V::Ref(0));
            let host = match h {
                V::Ref(h) => s(vm, h).unwrap_or_else(|| "localhost".into()),
                _ => "localhost".into(),
            };
            Some(Some(jstr(vm, &host)))
        }
        "isLoopbackAddress" | "isAnyLocalAddress" | "isMulticastAddress" => Some(Some(V::I32(0))),
        _ => None,
    }
}

fn inet_socket_address_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "<init>" => {
            if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                let mut host_name = String::new();
                let mut port = 0;
                for a in &args[1..] {
                    match *a {
                        V::I32(p) if p > 0 && p <= u16::MAX as i32 => port = p,
                        V::Ref(h) if h != 0 => {
                            if let Some(t) = sv(vm, V::Ref(h)).or_else(|| s(vm, h)) {
                                host_name = t;
                            }
                        }
                        _ => {}
                    }
                }
                let host_v = jstr(vm, &host_name);
                pseudo_set(vm, this, P_INET_HOST, host_v);
                pseudo_set(vm, this, P_INET_PORT, V::I32(port));
            }
            Some(None)
        }
        "getHostString" | "getHostName" => {
            let host = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => pseudo_get(vm, h, P_INET_HOST)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_else(|| "0.0.0.0".into()),
                _ => "0.0.0.0".into(),
            };
            Some(Some(jstr(vm, &host)))
        }
        "getPort" => Some(Some(match args.first().copied().unwrap_or(V::Ref(0)) {
            V::Ref(h) => pseudo_get(vm, h, P_INET_PORT).unwrap_or(V::I32(0)),
            _ => V::I32(0),
        })),
        "getAddress" => {
            let host_name_s = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => pseudo_get(vm, h, P_INET_HOST)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_else(|| "localhost".into()),
                _ => "localhost".into(),
            };
            Some(Some(host(
                vm,
                "Ljava/net/InetAddress;",
                HostState::StrBuf(host_name_s),
            )))
        }
        "isUnresolved" => Some(Some(V::I32(0))),
        "toString" => {
            let (host, port) = args
                .first()
                .copied()
                .and_then(|v| inet_host_port(vm, v))
                .unwrap_or_else(|| ("0.0.0.0".into(), 0));
            Some(Some(jstr(vm, &format!("{host}:{port}"))))
        }
        _ => None,
    }
}

fn tls_config() -> std::sync::Arc<rustls::ClientConfig> {
    static CONFIG: std::sync::OnceLock<std::sync::Arc<rustls::ClientConfig>> =
        std::sync::OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let root_store = rustls::RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            };
            std::sync::Arc::new(
                rustls::ClientConfig::builder()
                    .with_root_certificates(root_store)
                    .with_no_client_auth(),
            )
        })
        .clone()
}

enum SocketConnectError {
    Timeout(String),
    Connect(String),
}

fn connect_socket_state(
    shared: &std::rc::Rc<std::cell::RefCell<SocketState>>,
    host_name: &str,
    port: u16,
    tls: bool,
    timeout_ms: u64,
) -> Result<(), SocketConnectError> {
    let addrs = match std::net::ToSocketAddrs::to_socket_addrs(&(host_name, port)) {
        Ok(a) => a,
        Err(e) => return Err(SocketConnectError::Connect(e.to_string())),
    };
    let mut sock = None;
    let mut last = String::new();
    let mut timed_out = false;
    let start = std::time::Instant::now();
    for addr in addrs {
        let remaining = if timeout_ms != 0 {
            let elapsed = start.elapsed().as_millis() as u64;
            if elapsed >= timeout_ms {
                timed_out = true;
                break;
            }
            timeout_ms - elapsed
        } else {
            0
        };
        let attempt = if timeout_ms != 0 {
            std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(remaining))
        } else {
            std::net::TcpStream::connect(addr)
        };
        match attempt {
            Ok(s) => {
                sock = Some(s);
                break;
            }
            Err(e) => {
                timed_out = matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                );
                last = e.to_string();
            }
        }
    }
    let Some(sock) = sock else {
        return Err(if timed_out {
            SocketConnectError::Timeout(format!("connect timed out: {last}"))
        } else {
            SocketConnectError::Connect(format!("connect failed: {last}"))
        });
    };
    let _ = sock.set_nodelay(true);
    if tls {
        shared.borrow_mut().is_tls = true;
        shared.borrow_mut().closed = false;
        return connect_tls_stream(shared, sock, host_name);
    }
    let mut st = shared.borrow_mut();
    st.is_tls = false;
    st.closed = false;
    st.plain = Some(sock);
    Ok(())
}

fn connect_tls_stream(
    shared: &std::rc::Rc<std::cell::RefCell<SocketState>>,
    mut sock: std::net::TcpStream,
    host_name: &str,
) -> Result<(), SocketConnectError> {
    let timeout = shared.borrow().read_timeout_ms;
    let timeout = if timeout == 0 {
        None
    } else {
        Some(std::time::Duration::from_millis(timeout))
    };
    let _ = sock.set_read_timeout(timeout);
    let _ = sock.set_write_timeout(timeout);
    let server_name = match rustls::pki_types::ServerName::try_from(host_name.to_string()) {
        Ok(n) => n,
        Err(e) => return Err(SocketConnectError::Connect(e.to_string())),
    };
    let mut conn = match rustls::ClientConnection::new(tls_config(), server_name) {
        Ok(c) => c,
        Err(e) => return Err(SocketConnectError::Connect(e.to_string())),
    };
    while conn.is_handshaking() {
        if let Err(e) = conn.complete_io(&mut sock) {
            return Err(SocketConnectError::Connect(e.to_string()));
        }
    }
    let mut st = shared.borrow_mut();
    st.tls = Some(rustls::StreamOwned::new(conn, sock));
    Ok(())
}

fn socket_connect_error(vm: &mut Vm, e: SocketConnectError) -> crate::E {
    match e {
        SocketConnectError::Timeout(m) => vm.throw_builtin("Ljava/net/SocketTimeoutException;", &m),
        SocketConnectError::Connect(m) => vm.throw_builtin("Ljava/net/ConnectException;", &m),
    }
}

fn internet_or_throw(vm: &mut Vm) -> Result<(), crate::E> {
    if vm
        .granted_permissions
        .contains("android.permission.INTERNET")
    {
        Ok(())
    } else {
        Err(vm.throw_builtin(
            "Ljava/lang/SecurityException;",
            "Internet permission denied",
        ))
    }
}

fn new_socket(vm: &mut Vm, tls: bool, desc: &str) -> V {
    let v = host(vm, desc, socket_shared());
    if let V::Ref(h) = v {
        pseudo_set(vm, h, P_SOCKET_TLS, V::I32(tls as i32));
    }
    v
}

fn server_socket_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => {
            let this = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => h,
                _ => 0,
            };
            if this != 0 && args.len() > 1 {
                internet_or_throw(vm)?;
                let port = args
                    .get(1)
                    .map(|v| i32v(*v))
                    .filter(|p| *p >= 0 && *p <= u16::MAX as i32)
                    .unwrap_or(0) as u16;
                let host_name = args
                    .get(3)
                    .copied()
                    .and_then(|v| match v {
                        V::Ref(h) if h != 0 => sv(vm, v).or_else(|| s(vm, h)),
                        _ => None,
                    })
                    .filter(|h| !h.is_empty())
                    .unwrap_or_else(|| "0.0.0.0".into());
                match std::net::TcpListener::bind((host_name.as_str(), port)) {
                    Ok(listener) => {
                        let _ = listener.set_nonblocking(true);
                        if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                            *state = HostState::Listener(listener);
                        }
                    }
                    Err(e) => {
                        return Err(vm.throw_builtin(
                            "Ljava/net/BindException;",
                            &format!("bind {host_name}:{port}: {e}"),
                        ));
                    }
                }
            }
            Some(None)
        }
        "accept" => {
            let this = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => h,
                _ => 0,
            };
            loop {
                let accepted = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::Listener(listener),
                        ..
                    }) => listener.accept(),
                    _ => {
                        return Err(vm.throw_builtin(
                            "Ljava/net/SocketException;",
                            "server socket is closed",
                        ));
                    }
                };
                match accepted {
                    Ok((stream, addr)) => {
                        let _ = stream.set_nonblocking(false);
                        let state = socket_shared();
                        if let HostState::Socket(shared) = &state {
                            let mut st = shared.borrow_mut();
                            st.closed = false;
                            st.plain = Some(stream);
                        }
                        let sock = host(vm, "Ljava/net/Socket;", state);
                        if let V::Ref(sh) = sock {
                            let peer = jstr(vm, &addr.to_string());
                            pseudo_set(vm, sh, P_SOCKET_PEER, peer);
                        }
                        return Ok(Some(Some(sock)));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        let due = (now_ms().saturating_add(20)).max(0) as u64;
                        if crate::jdk::suspend_worker_until(vm, due) {
                            continue;
                        }
                        return Err(vm.throw_builtin(
                            "Ljava/net/SocketTimeoutException;",
                            "accept timed out",
                        ));
                    }
                    Err(e) => {
                        return Err(vm.throw_builtin(
                            "Ljava/io/IOException;",
                            &format!("accept failed: {e}"),
                        ));
                    }
                }
            }
        }
        "close" => {
            if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                    *state = HostState::Empty;
                }
            }
            Some(None)
        }
        "isClosed" => {
            let closed = !matches!(
                args.first().copied().unwrap_or(V::Ref(0)),
                V::Ref(h)
                    if matches!(
                        vm.heap.get(h),
                        Some(Obj::Host {
                            state: HostState::Listener(_),
                            ..
                        })
                    )
            );
            Some(Some(V::I32(closed as i32)))
        }
        "isBound" => {
            let bound = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => matches!(
                    vm.heap.get(h),
                    Some(Obj::Host {
                        state: HostState::Listener(_),
                        ..
                    })
                ),
                _ => false,
            };
            Some(Some(V::I32(bound as i32)))
        }
        "getInetAddress" => {
            let host_name_s = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Listener(listener),
                        ..
                    }) => listener
                        .local_addr()
                        .map(|a| a.ip().to_string())
                        .unwrap_or_else(|_| "0.0.0.0".into()),
                    _ => "0.0.0.0".into(),
                },
                _ => "0.0.0.0".into(),
            };
            Some(Some(host(
                vm,
                "Ljava/net/InetAddress;",
                HostState::StrBuf(host_name_s),
            )))
        }
        "getLocalPort" => {
            let port = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Listener(listener),
                        ..
                    }) => listener.local_addr().map(|a| a.port() as i32).unwrap_or(-1),
                    _ => -1,
                },
                _ => -1,
            };
            Some(Some(V::I32(port)))
        }
        "setSoTimeout" | "setReuseAddress" | "setReceiveBufferSize" => Some(None),
        _ => None,
    })
}

fn socket_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => {
            if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                    *state = socket_shared();
                }
                pseudo_set(
                    vm,
                    this,
                    P_SOCKET_TLS,
                    V::I32((class == "Ljavax/net/ssl/SSLSocket;") as i32),
                );
                // Socket(host, port) constructors connect eagerly.
                let port = args
                    .iter()
                    .filter_map(|a| match a {
                        V::I32(p) if *p > 0 && *p <= u16::MAX as i32 => Some(*p as u16),
                        _ => None,
                    })
                    .next();
                let host_name = args[1..].iter().find_map(|a| match a {
                    V::Ref(h) if *h != 0 => sv(vm, V::Ref(*h)).or_else(|| s(vm, *h)),
                    _ => None,
                });
                if let (Some(host_name), Some(port)) = (host_name, port) {
                    internet_or_throw(vm)?;
                    if let Some(Obj::Host {
                        state: HostState::Socket(shared),
                        ..
                    }) = vm.heap.get(this)
                    {
                        let tls = class == "Ljavax/net/ssl/SSLSocket;";
                        if let Err(e) = connect_socket_state(shared, &host_name, port, tls, 0) {
                            return Err(socket_connect_error(vm, e));
                        }
                        let peer = jstr(vm, &format!("{host_name}:{port}"));
                        pseudo_set(vm, this, P_SOCKET_PEER, peer);
                    }
                }
            }
            Some(None)
        }
        "connect" => {
            let this = args.first().copied().unwrap_or(V::Ref(0));
            let addr = args.get(1).copied().unwrap_or(V::Ref(0));
            let timeout = args.get(2).map(|v| i64v(*v).max(0) as u64).unwrap_or(0);
            if let (V::Ref(this), Some((host_name, port))) = (this, inet_host_port(vm, addr)) {
                internet_or_throw(vm)?;
                let tls = pseudo_get(vm, this, P_SOCKET_TLS).map(i32v) == Some(1);
                match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::Socket(shared),
                        ..
                    }) => {
                        if let Err(e) = connect_socket_state(shared, &host_name, port, tls, timeout)
                        {
                            return Err(socket_connect_error(vm, e));
                        }
                        let peer = jstr(vm, &format!("{host_name}:{port}"));
                        pseudo_set(vm, this, P_SOCKET_PEER, peer);
                    }
                    _ => {
                        return Err(vm.throw_builtin(
                            "Ljava/net/SocketException;",
                            "socket is not initialized",
                        ));
                    }
                }
            }
            Some(None)
        }
        "getInputStream" | "getOutputStream" => {
            let this = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => h,
                _ => 0,
            };
            let state = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::Socket(shared),
                    ..
                }) => HostState::Socket(shared.clone()),
                _ => socket_shared(),
            };
            let desc = if name == "getInputStream" {
                "Ljava/io/SocketInputStream;"
            } else {
                "Ljava/io/SocketOutputStream;"
            };
            Some(Some(host(vm, desc, state)))
        }
        "close" => {
            if let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) {
                if let Some(Obj::Host {
                    state: HostState::Socket(shared),
                    ..
                }) = vm.heap.get(h)
                {
                    shared.borrow_mut().shutdown();
                }
            }
            Some(None)
        }
        "isClosed" => {
            let closed = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Socket(shared),
                        ..
                    }) => shared.borrow().closed,
                    _ => false,
                },
                _ => false,
            };
            Some(Some(V::I32(closed as i32)))
        }
        "isConnected" => {
            let connected = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Socket(shared),
                        ..
                    }) => {
                        let st = shared.borrow();
                        !st.closed && (st.tls.is_some() || st.plain.is_some())
                    }
                    _ => false,
                },
                _ => false,
            };
            Some(Some(V::I32(connected as i32)))
        }
        "setSoTimeout" => {
            if let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) {
                if let Some(Obj::Host {
                    state: HostState::Socket(shared),
                    ..
                }) = vm.heap.get(h)
                {
                    shared
                        .borrow_mut()
                        .set_read_timeout(args.get(1).map(|v| i64v(*v).max(0) as u64).unwrap_or(0));
                }
            }
            Some(None)
        }
        "setTcpNoDelay"
        | "setKeepAlive"
        | "setReuseAddress"
        | "setSoLinger"
        | "setTrafficClass"
        | "startHandshake"
        | "addHandshakeCompletedListener"
        | "removeHandshakeCompletedListener" => Some(None),
        "getEnabledProtocols" | "getSupportedProtocols" => {
            let vals = ["TLSv1.3", "TLSv1.2"]
                .into_iter()
                .map(|p| jstr(vm, p))
                .collect();
            Some(Some(arr(vm, "Ljava/lang/String;", vals)))
        }
        "getEnabledCipherSuites" | "getSupportedCipherSuites" => {
            let vals = [
                "TLS_AES_128_GCM_SHA256",
                "TLS_AES_256_GCM_SHA384",
                "TLS_CHACHA20_POLY1305_SHA256",
                "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256",
                "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256",
                "TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384",
                "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384",
                "TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256",
                "TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256",
            ]
            .into_iter()
            .map(|p| jstr(vm, p))
            .collect();
            Some(Some(arr(vm, "Ljava/lang/String;", vals)))
        }
        "setEnabledProtocols" | "setEnabledCipherSuites" => Some(None),
        "getSession" => {
            let certs = match args.first().copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Socket(shared),
                        ..
                    }) => shared
                        .borrow()
                        .tls
                        .as_ref()
                        .and_then(|tls| tls.conn.peer_certificates())
                        .map(|certs| {
                            certs
                                .iter()
                                .map(|cert| cert.as_ref().to_vec())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default(),
                    _ => vec![],
                },
                _ => vec![],
            };
            let certs = certs
                .into_iter()
                .map(|der| {
                    host(
                        vm,
                        "Ljava/security/cert/X509Certificate;",
                        HostState::Bytes(std::rc::Rc::new(der), 0),
                    )
                })
                .collect();
            let (protocol, cipher) = match args.first().copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Socket(shared),
                        ..
                    }) => {
                        let st = shared.borrow();
                        let protocol = st
                            .tls
                            .as_ref()
                            .and_then(|tls| tls.conn.protocol_version())
                            .map(|v| match v {
                                rustls::ProtocolVersion::TLSv1_3 => "TLSv1.3",
                                rustls::ProtocolVersion::TLSv1_2 => "TLSv1.2",
                                _ => "TLS",
                            })
                            .unwrap_or("TLSv1.3");
                        let cipher = st
                            .tls
                            .as_ref()
                            .and_then(|tls| tls.conn.negotiated_cipher_suite())
                            .map(|suite| {
                                let name = format!("{:?}", suite.suite());
                                match name.as_str() {
                                    "TLS13_AES_128_GCM_SHA256" => {
                                        "TLS_AES_128_GCM_SHA256".to_string()
                                    }
                                    "TLS13_AES_256_GCM_SHA384" => {
                                        "TLS_AES_256_GCM_SHA384".to_string()
                                    }
                                    "TLS13_CHACHA20_POLY1305_SHA256" => {
                                        "TLS_CHACHA20_POLY1305_SHA256".to_string()
                                    }
                                    _ => name,
                                }
                            })
                            .unwrap_or_else(|| "TLS_AES_128_GCM_SHA256".to_string());
                        (protocol.to_string(), cipher)
                    }
                    _ => ("TLSv1.3".into(), "TLS_AES_128_GCM_SHA256".into()),
                },
                _ => ("TLSv1.3".into(), "TLS_AES_128_GCM_SHA256".into()),
            };
            let cert_arr = arr(vm, "Ljava/security/cert/Certificate;", certs);
            let protocol_v = jstr(vm, &protocol);
            let cipher_v = jstr(vm, &cipher);
            let session = host(vm, "Ljavax/net/ssl/SSLSession;", HostState::Empty);
            if let V::Ref(sh) = session {
                pseudo_set(vm, sh, P_SESSION_PEER_CERTS, cert_arr);
                pseudo_set(vm, sh, P_SESSION_PROTOCOL, protocol_v);
                pseudo_set(vm, sh, P_SESSION_CIPHER, cipher_v);
            }
            Some(Some(session))
        }
        "getUseClientMode" => Some(Some(V::I32(1))),
        "getInetAddress" => {
            let peer = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => pseudo_get(vm, h, P_SOCKET_PEER)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let host_name = peer.split(':').next().unwrap_or("localhost");
            Some(Some(host(
                vm,
                "Ljava/net/InetAddress;",
                HostState::StrBuf(host_name.into()),
            )))
        }
        "getPort" => {
            let peer = match args.first().copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => pseudo_get(vm, h, P_SOCKET_PEER)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let port = peer
                .rsplit(':')
                .next()
                .and_then(|p| p.parse::<i32>().ok())
                .unwrap_or(0);
            Some(Some(V::I32(port)))
        }
        "getLocalPort" | "getSoTimeout" => Some(Some(V::I32(0))),
        "shutdownInput" | "shutdownOutput" => Some(None),
        _ => None,
    })
}

fn socket_factory_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    let tls = class == "Ljavax/net/ssl/SSLSocketFactory;";
    Ok(match name {
        "getDefault" => Some(Some(host(vm, class, HostState::Empty))),
        "createSocket" => {
            let desc = if tls {
                "Ljavax/net/ssl/SSLSocket;"
            } else {
                "Ljava/net/Socket;"
            };
            let sock = new_socket(vm, tls, desc);
            // createSocket(host, port) and the layered-socket overload connect
            // eagerly. For the layered overload use the explicit host/port
            // arguments; direct connections make the wrapped socket redundant.
            let host_name = args[1..].iter().find_map(|a| match a {
                V::Ref(h) if *h != 0 => sv(vm, V::Ref(*h)).or_else(|| s(vm, *h)),
                _ => None,
            });
            let port = args[1..]
                .iter()
                .filter_map(|a| match a {
                    V::I32(p) if *p > 0 && *p <= u16::MAX as i32 => Some(*p as u16),
                    _ => None,
                })
                .next();
            if sig != "()Ljava/net/Socket;" {
                if let (V::Ref(sh), Some(host_name), Some(port)) = (sock, host_name, port) {
                    internet_or_throw(vm)?;
                    if let Some(Obj::Host {
                        state: HostState::Socket(shared),
                        ..
                    }) = vm.heap.get(sh)
                    {
                        if tls && sig.contains('Z') {
                            let auto_close = args.last().map(|v| i64v(*v) != 0).unwrap_or(true);
                            shared.borrow_mut().keep_underlying_on_close = !auto_close;
                        }
                        let layered = if tls {
                            args.get(1).copied().and_then(|v| match v {
                                V::Ref(h) => match vm.heap.get(h) {
                                    Some(Obj::Host {
                                        state: HostState::Socket(raw),
                                        ..
                                    }) => {
                                        let timeout = raw.borrow().read_timeout_ms;
                                        shared.borrow_mut().read_timeout_ms = timeout;
                                        raw.borrow().plain.as_ref().and_then(|p| p.try_clone().ok())
                                    }
                                    _ => None,
                                },
                                _ => None,
                            })
                        } else {
                            None
                        };
                        let result = if let Some(raw_sock) = layered {
                            connect_tls_stream(shared, raw_sock, &host_name)
                        } else {
                            connect_socket_state(shared, &host_name, port, tls, 0)
                        };
                        if let Err(e) = result {
                            return Err(socket_connect_error(vm, e));
                        }
                        let peer = jstr(vm, &format!("{host_name}:{port}"));
                        pseudo_set(vm, sh, P_SOCKET_PEER, peer);
                    }
                }
            }
            Some(Some(sock))
        }
        _ => None,
    })
}

#[cfg(test)]
mod regex_matcher_tests {
    use super::*;
    use crate::Vm;
    use ovelo_dex::DexFile;

    #[test]
    fn matcher_pattern_roundtrip_preserves_regex() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LDummy;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let pat = jstr(&mut vm, "%(\\d+)\\$[ds]");
        let text = jstr(&mut vm, "x=%1$s");
        let pat_obj = pattern_call(&mut vm, "compile", &[pat]).unwrap().unwrap();
        let m_obj = pattern_call(&mut vm, "matcher", &[pat_obj, text])
            .unwrap()
            .unwrap();
        let found = matcher_call(&mut vm, "find", &[m_obj, V::I32(0)])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert_eq!(i32v(found), 1);
        let g = matcher_call(&mut vm, "group", &[m_obj, V::I32(1)])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert_eq!(sv(&vm, g).as_deref(), Some("1"));
        let pats = matcher_call(&mut vm, "pattern", &[m_obj])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert_eq!(pats, pat_obj);
        let m2 = pattern_call(&mut vm, "matcher", &[pats, text])
            .unwrap()
            .unwrap();
        let found2 = matcher_call(&mut vm, "find", &[m2, V::I32(4)])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert_eq!(i32v(found2), 0);
        assert!(matcher_call(&mut vm, "usePattern", &[m_obj, V::Ref(0)]).is_err());
    }
}
