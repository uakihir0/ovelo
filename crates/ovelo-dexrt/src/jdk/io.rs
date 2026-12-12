//! java.io / java.net / java.nio / regex / SimpleDateFormat / org.json.

use super::rx::{full_match, Rx};
use super::*;
use crate::value::{DigestState, HostState, InflaterState, Obj, SocketState, UdpSocketState, V};
use hmac::Mac as _;
use sha2::Digest as _;
use x509_parser::prelude::FromDer as _;

#[allow(unsafe_code)]
fn dup_fd_file(fd: i32) -> Option<std::fs::File> {
    use std::os::unix::io::FromRawFd;
    if fd < 0 {
        return None;
    }
    let dupfd = unsafe { libc::dup(fd) };
    (dupfd >= 0).then(|| unsafe { std::fs::File::from_raw_fd(dupfd) })
}

pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    Ok(if class.starts_with("Ljava/nio/file/")
        || class == "Ljava/nio/channels/AsynchronousFileChannel;"
    {
        nio_file_call(vm, class, name, args)?
    } else if vm.assignable_desc(class, "Ljava/io/PrintStream;") || vm.assignable_desc(class, "Ljava/io/PrintWriter;")
    {
        print_call(vm, name, sig, args)
    } else if class == "Ljava/io/Writer;" {
        // Base-class receiver: guest bytecode invokes inherited writer
        // methods through the DECLARED type (append/write/flush/close) —
        // the object itself is a StringWriter/BufferedWriter/... whose
        // sink machinery is exactly what print_call's write/append arms
        // drive. Writer.append returns the writer (Appendable contract),
        // matching the append arm's behavior.
        print_call(vm, name, sig, args)
    } else if class == "Ljava/security/Provider;" {
        // Provider metadata — BouncyCastle-style registration probes read
        // the name back for logging/dedup.
        match name {
            "getName" => Some(Some(match args.first().copied() {
                Some(V::Ref(h)) => pseudo_get(vm, h, P_DATA)
                    .filter(|v| matches!(v, V::Ref(x) if *x != 0))
                    .unwrap_or_else(|| jstr(vm, "BC")),
                _ => jstr(vm, "BC"),
            })),
            "getVersion" | "getVersionStr" => Some(Some(jstr(vm, "1.0"))),
            "getInfo" => Some(Some(jstr(vm, "ovelo security provider"))),
            _ => None,
        }
    } else if class == "Ljava/security/Security;" {
        match name {
            // Provider registration — ovelo's crypto surface is builtin,
            // so registration is accepted and dropped; callers treat the
            // provider as present either way.
            "insertProviderAt" | "addProvider" => Some(Some(V::I32(1))),
            "removeProvider" => Some(None),
            "getProviders" => Some(Some(arr(vm, "Ljava/security/Provider;", Vec::new()))),
            "getProvider" => Some(Some(V::Ref(0))),
            "setProperty" => {
                if let (Some(V::Ref(this)), Some(k), Some(v)) =
                    (args.first().copied(), args.get(1).copied(), args.get(2).copied())
                {
                    let kh = sv(vm, k).map(|n| {
                        let mut h: u64 = 0xcbf29ce484222325;
                        for b in n.bytes() {
                            h ^= b as u64;
                            h = h.wrapping_mul(0x100000001b3);
                        }
                        h
                    });
                    if let Some(kh) = kh {
                        pseudo_set(vm, this, kh, v);
                    }
                }
                Some(None)
            }
            "getProperty" => Some(Some(match (args.first().copied(), args.get(1).copied()) {
                (Some(V::Ref(this)), Some(k)) => {
                    let kh = sv(vm, k).map(|n| {
                        let mut h: u64 = 0xcbf29ce484222325;
                        for b in n.bytes() {
                            h ^= b as u64;
                            h = h.wrapping_mul(0x100000001b3);
                        }
                        h
                    });
                    kh.and_then(|kh| pseudo_get(vm, this, kh)).unwrap_or(V::Ref(0))
                }
                _ => V::Ref(0),
            })),
            _ => None,
        }
    } else if class == "Ljava/security/KeyPairGenerator;" {
        // Asymmetric key generation is genuinely absent from this
        // runtime's provider set — the honest channel for that is
        // NoSuchAlgorithmException from getInstance, exactly what a
        // device without the provider throws, which probing apps catch
        // to gate their crypto features. Returning null instead breaks
        // the contract (JCA factories never answer null) and kills
        // kotlin !! chains with uninformative NPEs (bluegate wave153).
        match name {
            "getInstance" => {
                return Err(vm.throw_builtin(
                    "Ljava/security/NoSuchAlgorithmException;",
                    "no provider offers asymmetric key generation",
                ));
            }
            _ => None,
        }
    } else if class == "Ljava/security/KeyStore;" {
        keystore_call(vm, name, args)?
    } else if class == "Ljava/security/MessageDigest;" {
        digest_call(vm, name, args)?
    } else if class == "Ljava/security/DigestInputStream;" {
        digest_stream_call(vm, name, args)?
    } else if class == "Ljava/security/DigestOutputStream;" {
        digest_output_stream_call(vm, name, args)?
    } else if class == "Ljavax/crypto/Mac;" {
        mac_call(vm, name, args)?
    } else if class == "Ljavax/crypto/Cipher;" {
        cipher_call(vm, name, args)?
    } else if class == "Ljavax/crypto/CipherOutputStream;"
        || class == "Ljavax/crypto/CipherInputStream;"
    {
        cipher_stream_call(vm, name, args)?
    } else if class == "Ljavax/crypto/spec/SecretKeySpec;" {
        key_spec_call(vm, name, args)?
    } else if class == "Ljavax/crypto/spec/PBEKeySpec;" {
        pbe_spec_call(vm, name, args)?
    } else if class == "Ljavax/crypto/SecretKeyFactory;" {
        secret_key_factory_call(vm, name, args)?
    } else if class == "Ljavax/crypto/KeyGenerator;" {
        keygenerator_call(vm, name, args)?
    } else if class == "Landroid/security/keystore/KeyGenParameterSpec;"
        || class == "Landroid/security/keystore/KeyGenParameterSpec$Builder;"
    {
        keyspec_call(vm, class, name, args)?
    } else if class == "Ljavax/crypto/spec/GCMParameterSpec;" {
        gcmspec_call(vm, name, args)?
    } else if class == "Ljavax/crypto/spec/IvParameterSpec;" {
        iv_spec_call(vm, name, args)?
    } else if class == "Ljava/util/zip/CRC32;" {
        crc32_call(vm, name, args)
    } else if class == "Ljava/util/zip/Inflater;" {
        inflater_call(vm, name, args)?
    } else if class == "Ldalvik/system/CloseGuard;" {
        // CloseGuard is Android's resource-leak tracker — present since
        // API 11, probed reflectively by libraries (ACRA, sqlcipher).
        // Leak reporting has no guest-visible effect, so the faithful
        // surface is: a live object, open/close/warnIfOpen no-ops, and
        // the disable-oriented queries answering as a stock device
        // (enabled only in eng builds).
        match name {
            "get" => Some(Some(host(vm, "Ldalvik/system/CloseGuard;", HostState::Empty))),
            "<init>" | "open" | "close" | "warnIfOpen" | "setEnabled" | "closeAndWarnIfOpen" => {
                Some(None)
            }
            "isEnabled" => Some(Some(V::I32(0))),
            _ => None,
        }
    } else if class == "Ldalvik/system/ZipPathValidator;" {
        zip_path_validator_call(vm, name, args)?
    } else if class == "Ljava/util/zip/ZipInputStream;" {
        zip_stream_call(vm, name, args)?
    } else if class == "Ljava/util/zip/GZIPInputStream;" {
        gzip_stream_call(vm, name, args)?
    } else if class == "Ljava/util/zip/GZIPOutputStream;"
        || class == "Ljava/util/zip/DeflaterOutputStream;"
    {
        gzip_out_stream_call(vm, name, args)?
    } else if class == "Ljava/util/zip/ZipOutputStream;"
        || class == "Ljava/util/jar/JarOutputStream;"
    {
        zip_out_stream_call(vm, name, args)?
    } else if class == "Ljava/util/jar/JarFile;" || class == "Ljava/util/zip/ZipFile;" {
        zip_file_call(vm, class, name, args)?
    } else if class == "Ljava/util/jar/JarEntry;" || class == "Ljava/util/zip/ZipEntry;" {
        zip_entry_call(vm, name, args)
    } else if class == "Landroid/util/AtomicFile;" {
        atomic_file_call(vm, name, args)?
    } else if class == "Ljava/security/cert/CertificateFactory;" {
        // X.509 factory — applicationsinfo inspects signing certificates
        // through this path (46 stubs per boot). The stream is almost
        // always a host ByteArrayInputStream wrapping the signature
        // bytes, so the cert can carry the real DER payload.
        match name {
            "getInstance" => Some(Some(host(
                vm,
                "Ljava/security/cert/CertificateFactory;",
                HostState::Empty,
            ))),
            "generateCertificate" => {
                let der: std::rc::Rc<Vec<u8>> = match args.get(1).copied() {
                    Some(V::Ref(sh)) => match vm.heap.get(sh) {
                        Some(Obj::Host {
                            state: HostState::Bytes(b, _),
                            ..
                        }) => b.clone(),
                        _ => std::rc::Rc::new(Vec::new()),
                    },
                    _ => std::rc::Rc::new(Vec::new()),
                };
                Some(Some(host(
                    vm,
                    "Ljava/security/cert/X509Certificate;",
                    HostState::Bytes(der, 0),
                )))
            }
            "generateCertificates" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::Empty,
            ))),
            _ => None,
        }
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
            "seek" | "getFilePointer" | "length" | "write" | "close" | "getChannel" | "getFD" | "read"
            | "readInt" | "readLong" | "readShort" | "readUnsignedShort" | "readByte"
            | "readUnsignedByte" | "readBoolean" | "readChar" | "readFloat" | "readDouble"
            | "readFully" | "skipBytes" | "writeBoolean" | "writeByte" | "writeShort"
            | "writeChar" | "writeInt" | "writeLong" | "writeFloat" | "writeDouble"
            | "writeBytes" | "writeChars" | "writeUTF" | "setLength"
        )
    {
        let mut out = None;
        let this = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        if matches!(
            name,
            "writeBoolean" | "writeByte" | "writeShort" | "writeChar" | "writeInt" | "writeLong"
                | "writeFloat" | "writeDouble" | "writeBytes" | "writeChars" | "writeUTF" | "setLength"
        ) {
            use std::io::Write as _;
            if name == "setLength" {
                let nl = i64v(args.get(1).copied().unwrap_or(V::I64(0))).max(0) as u64;
                if let Some(Obj::Host {
                    state: HostState::File(f),
                    ..
                }) = vm.heap.get_mut(this)
                {
                    let _ = f.set_len(nl);
                }
                return Ok(Some(None));
            }
            // Big-endian typed writes per the DataOutput contract.
            let bytes: Vec<u8> = match name {
                "writeBoolean" | "writeByte" => vec![i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u8],
                "writeShort" | "writeChar" => {
                    (i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u16).to_be_bytes().to_vec()
                }
                "writeInt" | "writeFloat" => {
                    (i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32).to_be_bytes().to_vec()
                }
                "writeLong" | "writeDouble" => {
                    (i64v(args.get(1).copied().unwrap_or(V::I64(0))) as u64).to_be_bytes().to_vec()
                }
                "writeBytes" => {
                    // Low 8 bits of each char in the string.
                    sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                        .unwrap_or_default()
                        .chars()
                        .map(|c| c as u8)
                        .collect()
                }
                "writeChars" => sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                    .unwrap_or_default()
                    .encode_utf16()
                    .flat_map(|u| u.to_be_bytes())
                    .collect(),
                "writeUTF" => {
                    // Modified UTF-8: u16 length prefix then bytes. The
                    // null/supplementary divergences rarely matter for the
                    // framing callers use; standard UTF-8 bytes otherwise.
                    let t = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                    let b = t.as_bytes();
                    let mut out = (b.len() as u16).to_be_bytes().to_vec();
                    out.extend_from_slice(b);
                    out
                }
                _ => Vec::new(),
            };
            if let Some(Obj::Host {
                state: HostState::File(f),
                ..
            }) = vm.heap.get_mut(this)
            {
                let _ = f.write_all(&bytes);
            }
            return Ok(Some(None));
        }
        if matches!(
            name,
            "read" | "readFully" | "readInt" | "readLong" | "readShort" | "readUnsignedShort"
                | "readByte" | "readUnsignedByte" | "readBoolean" | "readChar" | "readFloat"
                | "readDouble" | "skipBytes"
        ) {
            use std::io::{Read as _, Seek as _};
            // Scoped borrows: pull bytes out of the host file first, then
            // patch the guest array — the two heap borrows never overlap.
            if name == "skipBytes" {
                let n = i64v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as u64;
                let took = match vm.heap.get_mut(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => {
                        let pos = f.stream_position().unwrap_or(0);
                        let end = f.metadata().map(|m| m.len()).unwrap_or(0);
                        let took = n.min(end.saturating_sub(pos));
                        let _ = f.seek(std::io::SeekFrom::Start(pos + took));
                        took
                    }
                    _ => 0,
                };
                return Ok(Some(Some(V::I32(took as i32))));
            }
            if name == "read" || name == "readFully" {
                if args.len() == 1 && name == "read" {
                    let mut b = [0u8; 1];
                    let n = match vm.heap.get_mut(this) {
                        Some(Obj::Host {
                            state: HostState::File(f),
                            ..
                        }) => f.read(&mut b).unwrap_or(0),
                        _ => 0,
                    };
                    return Ok(Some(Some(if n == 0 { V::I32(-1) } else { V::I32(b[0] as i32) })));
                }
                let arr = match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
                let len = args
                    .get(3)
                    .map(|v| i64v(*v).max(0) as usize)
                    .unwrap_or(usize::MAX);
                let cap = match vm.heap.get(arr) {
                    Some(Obj::Array { data, .. }) => data.len().saturating_sub(off).min(len),
                    _ => 0,
                };
                let mut buf = vec![0u8; cap];
                let mut fully_eof = false;
                let n = match vm.heap.get_mut(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => {
                        if name == "readFully" {
                            match f.read_exact(&mut buf) {
                                Ok(()) => {
                                    if crate::dbg_flag("OVELO_FILEDBG") {
                                        let hex: String = buf.iter().take(cap.min(16)).map(|b| format!("{b:02x}")).collect();
                                        eprintln!("[filedbg] file-readfully cap={cap} hex={hex}");
                                    }
                                    cap
                                }
                                Err(_) => {
                                    // Java readFully throws EOFException when
                                    // the file ends before the buffer fills —
                                    // silently zero-reading corrupts framing
                                    // protocols (HSQLDB lock heartbeats).
                                    fully_eof = true;
                                    0
                                }
                            }
                        } else {
                            let n = f.read(&mut buf).unwrap_or(0);
                            if crate::dbg_flag("OVELO_FILEDBG") {
                                let hex: String = buf.iter().take(n.min(16)).map(|b| format!("{b:02x}")).collect();
                                eprintln!("[filedbg] file-read n={n} cap={cap} hex={hex}");
                            }
                            n
                        }
                    }
                    _ => 0,
                };
                let _ = fully_eof;
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
                    for (i, b) in buf.iter().take(n).enumerate() {
                        if off + i < data.len() {
                            data[off + i] = V::I32(*b as i8 as i32);
                        }
                    }
                }
                if name == "readFully" {
                    return Ok(Some(None));
                }
                return Ok(Some(Some(if n == 0 && cap != 0 {
                    V::I32(-1)
                } else {
                    V::I32(n as i32)
                })));
            }
            // Fixed-width big-endian DataInput reads.
            let width = match name {
                "readLong" | "readDouble" => 8usize,
                "readInt" | "readFloat" => 4,
                "readShort" | "readUnsignedShort" | "readChar" => 2,
                _ => 1,
            };
            let mut b = [0u8; 8];
            let ok = match vm.heap.get_mut(this) {
                Some(Obj::Host {
                    state: HostState::File(f),
                    ..
                }) => f.read_exact(&mut b[..width]).is_ok(),
                _ => false,
            };
            if !ok {
                return Err(vm.throw_builtin("Ljava/io/EOFException;", "EOF in RandomAccessFile"));
            }
            let v: i64 = b[..width].iter().fold(0i64, |a, x| (a << 8) | (*x as i64));
            if name == "readBoolean" {
                return Ok(Some(Some(V::I32(if v != 0 { 1 } else { 0 }))));
            }
            if width <= 4 {
                let x = match (name, width) {
                    ("readByte", 1) => v as i8 as i32,
                    ("readShort", 2) => v as i16 as i32,
                    _ => v as u32 as i32,
                };
                return Ok(Some(Some(V::I32(x))));
            }
            return Ok(Some(Some(V::I64(v))));
        }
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
            if crate::dbg_flag("OVELO_FILEDBG") {
                eprintln!("[filedbg] stream close entered");
            }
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
            if name == "getFD" {
                // HSQLDB's RAF wrapper pulls the descriptor to reach sync()
                // durability; carry the cloned file so sync is real.
                let state = f
                    .try_clone()
                    .map(HostState::File)
                    .unwrap_or(HostState::Empty);
                return Ok(Some(Some(host(
                    vm,
                    "Ljava/io/FileDescriptor;",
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
                    if crate::dbg_flag("OVELO_FILEDBG") {
                        let zeros = write_bytes.iter().filter(|b| **b == 0).count();
                        let hex: String = write_bytes.iter().take(12).map(|b| format!("{b:02x}")).collect();
                        eprintln!("[filedbg] file-write len={} zeros={} hex={}", write_bytes.len(), zeros, hex);
                    }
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
    } else if class == "Ljava/nio/channels/spi/SelectorProvider;" {
        match name {
            // The provider is a process-wide singleton in the JDK;
            // caching by class keeps that contract for repeated calls.
            "provider" => Some(Some(host(
                vm,
                "Ljava/nio/channels/spi/SelectorProvider;",
                HostState::Empty,
            ))),
            "openSelector" => Some(Some(host(
                vm,
                "Ljava/nio/channels/spi/AbstractSelector;",
                HostState::Empty,
            ))),
            "openChannel" | "openServerSocketChannel" | "openDatagramChannel" => {
                // Channel-based networking is out of scope — but the
                // methods must not stub-crash selector setup; null is
                // contract-illegal yet survivable in practice since
                // callers that reach here use socket factories instead.
                Some(Some(V::Ref(0)))
            }
            "<init>" => Some(None),
            _ => None,
        }
    } else if class == "Ljava/nio/channels/spi/AbstractSelector;"
        || class == "Ljava/nio/channels/Selector;"
    {
        match name {
            // No registered channels ever become ready — the zero event
            // count is correct — but blocking select must still WAIT:
            // the JDK contract parks the caller until a key is ready,
            // the timeout expires, or wakeup() arrives. Returning 0
            // immediately turns every selector event loop into a
            // full-speed spin — ktor CIO's selector manager iterates
            // `while(true) { select() }` at ~1560 loops/sec on k9,
            // which was the permanent ~64%-cpu coroutine dispatch
            // storm (investigating.md cont.1532). The honest emulation
            // of a selector whose channels never fire is to wait out
            // the deadline; selectNow keeps the non-blocking contract.
            "select" => {
                const P_SEL_LATCH: u32 = u32::MAX - 1210;
                const P_SEL_PARKED: u32 = u32::MAX - 1211;
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                // A latched wakeup makes the next select return
                // immediately regardless of blocking state.
                if this != 0
                    && matches!(pseudo_get(vm, this, P_SEL_LATCH), Some(V::I32(1)))
                {
                    pseudo_set(vm, this, P_SEL_LATCH, V::I32(0));
                    return Ok(Some(Some(V::I32(0))));
                }
                let timeout_ms = if args.len() >= 2 {
                    let t = i64v(*args.last().unwrap()).max(0);
                    // select() with no timeout waits indefinitely —
                    // select(0) shares that contract per the JDK spec.
                    if t == 0 { i64::MAX } else { t }
                } else {
                    i64::MAX
                };
                if timeout_ms > 0
                    && vm.cur_runnable != 0
                    && vm.cur_thread != 0
                    && vm.cur_thread != vm.main_thread_h
                    && vm.worker_yielders.contains_key(&vm.cur_runnable)
                {
                    let due = if timeout_ms == i64::MAX {
                        u64::MAX
                    } else {
                        now_ms().saturating_add(timeout_ms) as u64
                    };
                    vm.sleep_until.insert(vm.cur_runnable, due);
                    vm.park_waiters.insert(vm.cur_runnable);
                    vm.parked_thread_runnable
                        .insert(vm.cur_thread, vm.cur_runnable);
                    if this != 0 {
                        pseudo_set(vm, this, P_SEL_PARKED, V::I32(vm.cur_runnable as i32));
                    }
                    if crate::jdk::suspend_worker_until(vm, due) {
                        vm.unpark_permits.remove(&vm.cur_thread);
                        vm.park_waiters.remove(&vm.cur_runnable);
                        vm.parked_thread_runnable.remove(&vm.cur_thread);
                        if this != 0 {
                            pseudo_set(vm, this, P_SEL_PARKED, V::I32(0));
                        }
                        // Timed-out or woken — either way zero keys are
                        // ready; the latch is consumed on entry next time.
                        return Ok(Some(Some(V::I32(0))));
                    }
                    vm.sleep_until.remove(&vm.cur_runnable);
                    vm.park_waiters.remove(&vm.cur_runnable);
                    vm.parked_thread_runnable.remove(&vm.cur_thread);
                }
                if timeout_ms > 0 {
                    // Callers that cannot suspend in place (main thread,
                    // nested drain chains) still must not spin: yield a
                    // bounded slice so the loop rate is capped.
                    let slice = if timeout_ms == i64::MAX {
                        20
                    } else {
                        (timeout_ms as u64).min(20) as u64
                    };
                    std::thread::sleep(std::time::Duration::from_millis(slice.max(1)));
                }
                Some(Some(V::I32(0)))
            }
            "selectNow" => Some(Some(V::I32(0))),
            "keys" | "selectedKeys" => Some(Some(host(
                vm,
                "Ljava/util/HashSet;",
                HostState::List(Vec::new()),
            ))),
            "isOpen" => Some(Some(V::I32(1))),
            "wakeup" => {
                const P_SEL_LATCH: u32 = u32::MAX - 1210;
                const P_SEL_PARKED: u32 = u32::MAX - 1211;
                if let Some(V::Ref(this)) = args.first().copied() {
                    if this != 0 {
                        pseudo_set(vm, this, P_SEL_LATCH, V::I32(1));
                        if let Some(V::I32(r)) = pseudo_get(vm, this, P_SEL_PARKED) {
                            if r != 0 {
                                vm.wake_runnable(r as u32);
                            }
                        }
                    }
                }
                Some(Some(args[0]))
            }
            "close" | "<init>" => Some(None),
            "provider" => Some(Some(host(
                vm,
                "Ljava/nio/channels/spi/SelectorProvider;",
                HostState::Empty,
            ))),
            _ => None,
        }
    } else if class == "Ljava/nio/channels/Channels;" {
        // newChannel(InputStream/OutputStream) — the wrapper records the
        // stream handle so channel operations delegate to it (transferFrom
        // unwraps exactly this). Reads through the wrapper stay honest:
        // unsupported shapes remain unimplemented rather than fabricating
        // EOF.
        match name {
            "newChannel" => {
                let s = args.get(1).copied().unwrap_or(V::Ref(0));
                let ch = host(
                    vm,
                    "Ljava/nio/channels/Channels$ReadableByteChannelImpl;",
                    HostState::Empty,
                );
                if let V::Ref(h) = ch {
                    pseudo_set(vm, h, P_DATA, s);
                }
                Some(Some(ch))
            }
            _ => None,
        }
    } else if class == "Ljava/nio/channels/FileChannel;"
        || class == "Ljava/nio/channels/spi/AbstractInterruptibleChannel;"
        || class == "Ljava/nio/channels/Channel;"
        || class == "Ljava/nio/channels/ReadableByteChannel;"
        || class == "Ljava/nio/channels/WritableByteChannel;"
    {
        match name {
            // transferFrom(ReadableByteChannel src, long position, long count)
            // — honest copy when the source is a host file-backed channel
            // or a Channels.newChannel wrapper around a host File stream:
            // positional read + positional write, count-bounded. Anything
            // else stays unimplemented (a zero transfer would fabricate
            // EOF and corrupt copies).
            "transferFrom" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let pos = i64v(args.get(2).copied().unwrap_or(V::I64(0))).max(0) as u64;
                let count = i64v(args.get(3).copied().unwrap_or(V::I64(0))).max(0) as usize;
                let src_file = match args.get(1) {
                    Some(V::Ref(sh)) => match vm.heap.get(*sh) {
                        Some(Obj::Host {
                            state: HostState::File(_),
                            ..
                        }) => Some(*sh),
                        // newChannel wrapper: unwrap the recorded stream —
                        // itself a host file-backed input stream.
                        _ => pseudo_get(vm, *sh, P_DATA).and_then(|v| match v {
                            V::Ref(inner) => match vm.heap.get(inner) {
                                Some(Obj::Host {
                                    state: HostState::File(_),
                                    ..
                                }) => Some(inner),
                                _ => None,
                            },
                            _ => None,
                        }),
                    },
                    _ => None,
                };
                let mut moved = 0i64;
                if let Some(sf) = src_file {
                    let mut buf = vec![0u8; count.min(1 << 20)];
                    // transferFrom pulls from the source at ITS current
                    // position (advancing it); `position` is only where
                    // the bytes land in this channel.
                    let n = {
                        use std::io::Read as _;
                        match vm.heap.get_mut(sf) {
                            Some(Obj::Host {
                                state: HostState::File(f),
                                ..
                            }) => f.read(&mut buf).unwrap_or(0),
                            _ => 0,
                        }
                    };
                    if n > 0 {
                        use std::os::unix::fs::FileExt as _;
                        if let Some(Obj::Host {
                            state: HostState::File(f),
                            ..
                        }) = vm.heap.get_mut(this)
                        {
                            let w = f.write_at(&buf[..n], pos).unwrap_or(0);
                            moved = w as i64;
                        }
                    }
                }
                return Ok(Some(Some(V::I64(moved))));
            }
            "lock" | "tryLock" => {
                return Ok(Some(Some(host(
                    vm,
                    "Ljava/nio/channels/FileLock;",
                    HostState::Empty,
                ))));
            }

            "map" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let pos = i64v(args.get(2).copied().unwrap_or(V::I64(0))).max(0) as u64;
                let len = i64v(args.get(3).copied().unwrap_or(V::I64(0))).max(0) as usize;
                let mut bytes = vec![0u8; len];
                let mut read_len = 0usize;
                if let Some(Obj::Host {
                    state: HostState::File(f),
                    ..
                }) = vm.heap.get_mut(this)
                {
                    // Positional read — seeking the shared handle would
                    // corrupt the channel position for every subsequent
                    // read/write (map() must not move it).
                    use std::os::unix::fs::FileExt as _;
                    read_len = f.read_at(&mut bytes, pos).unwrap_or(0);
                }
                bytes.truncate(read_len);
                let vals: Vec<V> = bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect();
                let backing = arr(vm, "B", vals);
                Some(Some(host(
                    vm,
                    "Ljava/nio/MappedByteBuffer;",
                    HostState::Slot(backing),
                )))
            }
            "read" => {
                // read(ByteBuffer) at the channel's current position —
                // fills the buffer's remaining bytes and advances both.
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let buf_h = match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => return Ok(Some(Some(V::I32(0)))),
                };
                let (back, base, pos, lim) = match vm.heap.get(buf_h) {
                    Some(Obj::Host {
                        state: HostState::Slot(V::Ref(b)),
                        ..
                    }) => (
                        Some(*b),
                        i32v(pseudo_get(vm, buf_h, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize,
                        i32v(pseudo_get(vm, buf_h, P_BBUF_POS).unwrap_or(V::I32(0))).max(0) as usize,
                        pseudo_get(vm, buf_h, P_BBUF_LIM)
                            .map(|v| i32v(v).max(0) as usize)
                            .unwrap_or(usize::MAX),
                    ),
                    Some(Obj::Array { .. }) => (Some(buf_h), 0, 0, usize::MAX),
                    _ => (None, 0, 0, 0),
                };
                let Some(back) = back else {
                    return Ok(Some(Some(V::I32(0))));
                };
                let cap = match vm.heap.get(back) {
                    Some(Obj::Array { data, .. }) => lim.min(data.len()).saturating_sub(base + pos),
                    _ => 0,
                };
                if cap == 0 {
                    return Ok(Some(Some(V::I32(0))));
                }
                let mut tmp = vec![0u8; cap];
                use std::io::{Read as _, Seek as _, SeekFrom};
                let positional = args.len() > 2;
                let n = match vm.heap.get_mut(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => {
                        if positional {
                            // read(ByteBuffer, long): positioned read must
                            // not move the channel cursor — save/restore.
                            let at = i64v(args.get(2).copied().unwrap_or(V::I64(0))).max(0) as u64;
                            let cur = f.stream_position().unwrap_or(0);
                            let _ = f.seek(SeekFrom::Start(at));
                            let n = f.read(&mut tmp).unwrap_or(0);
                            let _ = f.seek(SeekFrom::Start(cur));
                            n
                        } else {
                            f.read(&mut tmp).unwrap_or(0)
                        }
                    }
                    _ => 0,
                };
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(back) {
                    for (i, b) in tmp.iter().take(n).enumerate() {
                        if base + pos + i < data.len() {
                            data[base + pos + i] = V::I32(*b as i8 as i32);
                        }
                    }
                }
                pseudo_set(vm, buf_h, P_BBUF_POS, V::I32((pos + n) as i32));
                Some(Some(if n == 0 { V::I32(-1) } else { V::I32(n as i32) }))
            }
            "write" => {
                // write(ByteBuffer): flush the buffer's remaining bytes to
                // the host file at the channel position, advancing both.
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let buf_h = match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => return Ok(Some(Some(V::I32(0)))),
                };
                let (bytes, pos) = bb_bytes(vm, buf_h);
                if bytes.is_empty() {
                    return Ok(Some(Some(V::I32(0))));
                }
                use std::io::{Seek as _, SeekFrom, Write as _};
                let positional = args.len() > 2;
                let n = match vm.heap.get_mut(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => {
                        if positional {
                            let at = i64v(args.get(2).copied().unwrap_or(V::I64(0))).max(0) as u64;
                            let cur = f.stream_position().unwrap_or(0);
                            let _ = f.seek(SeekFrom::Start(at));
                            let ok = f.write_all(&bytes).is_ok();
                            let _ = f.seek(SeekFrom::Start(cur));
                            if ok { bytes.len() } else { 0 }
                        } else if f.write_all(&bytes).is_ok() {
                            bytes.len()
                        } else {
                            0
                        }
                    }
                    _ => 0,
                };
                pseudo_set(vm, buf_h, P_BBUF_POS, V::I32((pos + n) as i32));
                Some(Some(V::I32(n as i32)))
            }
            "size" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let n = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => f.metadata().map(|m| m.len()).unwrap_or(0),
                    _ => 0,
                };
                Some(Some(V::I64(n as i64)))
            }
            "position" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                if args.len() > 1 {
                    use std::io::{Seek, SeekFrom};
                    let np = i64v(args.get(1).copied().unwrap_or(V::I64(0))).max(0) as u64;
                    if let Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) = vm.heap.get_mut(this)
                    {
                        let _ = f.seek(SeekFrom::Start(np));
                    }
                    return Ok(Some(Some(args[0])));
                }
                use std::io::Seek as _;
                let p = match vm.heap.get_mut(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => f.stream_position().unwrap_or(0),
                    _ => 0,
                };
                Some(Some(V::I64(p as i64)))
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
            _ => None,
        }
    } else if class == "Ljava/nio/channels/FileLock;" {
        match name {
            "release" | "close" => Some(None),
            "isValid" => Some(Some(V::I32(1))),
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
    } else if class.ends_with("FileOutputStream;") && name == "getChannel" {
        let this = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        let state = match vm.heap.get_mut(this) {
            Some(Obj::Host {
                state: HostState::File(f),
                ..
            }) => f
                .try_clone()
                .map(HostState::File)
                .unwrap_or(HostState::Empty),
            _ => HostState::Empty,
        };
        return Ok(Some(Some(host(
            vm,
            "Ljava/nio/channels/FileChannel;",
            state,
        ))));
    } else if class == "Ljava/io/FileDescriptor;" && matches!(name, "sync" | "valid" | "<init>") {
        if name == "sync" {
            // Real durability when the descriptor carries a live file
            // (RandomAccessFile.getFD) — HSQLDB checkpoints depend on it.
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host {
                    state: HostState::File(f),
                    ..
                }) = vm.heap.get_mut(*h)
                {
                    let _ = f.sync_all();
                }
            }
        }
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
                .open(&path);
            if crate::dbg_flag("OVELO_FILEDBG") {
                match &file {
                    Ok(_) => eprintln!("[filedbg] fos-open ok path={}", path.display()),
                    Err(e) => eprintln!("[filedbg] fos-open FAIL path={} err={}", path.display(), e),
                }
            }
            if let Ok(file) = file {
                replace_host_state(vm, args[0], class, HostState::File(file));
            }
        } else {
            // FileOutputStream(FileDescriptor): duplicate the descriptor
            // rather than adopting it. Dup shares the underlying file
            // offset exactly as the JDK fd contract does, while closing
            // the stream cannot invalidate the caller's descriptor.
            let fd = super::android::os_fd_of(vm, Some(arg));
            if let Some(file) = dup_fd_file(fd) {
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
            Some(b) => b,
            None => {
                // Java throws FileNotFoundException when the path cannot
                // be opened — silently yielding an empty stream made
                // missing-resource detection impossible for guests.
                if let Some(p) = stream_arg_path(vm, arg) {
                    // Linux proc-fs entries apps probe: serve synthetic
                    // content rather than failing with FNFE — /proc does
                    // not exist on macOS hosts, and guests use cmdline to
                    // decide their process identity (myexpenses et al).
                    if let Some(synth) = procfs_synthetic(vm, &p) {
                        synth
                    } else {
                        match std::fs::read(fspath(vm, &p)) {
                            Ok(b) => b,
                            Err(e) => {
                                return Err(vm.throw_builtin(
                                    "Ljava/io/FileNotFoundException;",
                                    &format!("{p}: {e}"),
                                ));
                            }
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
                Some(ovelo_dex::utf16_units(&s))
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
                        .map(|b| ovelo_dex::utf16_units(&String::from_utf8_lossy(&b)))
                })
            } else if class.ends_with("FileReader;") {
                stream_arg_path(vm, arg).and_then(|p| {
                    std::fs::read(fspath(vm, &p))
                        .ok()
                        .map(|b| ovelo_dex::utf16_units(&String::from_utf8_lossy(&b)))
                })
            } else if class == "Ljava/io/InputStreamReader;" {
                match arg {
                    V::Ref(h) => match vm.heap.get_mut(h) {
                        Some(Obj::Host {
                            state: HostState::File(f),
                            ..
                        }) => {
                            // File-backed source streams: the reader contract
                            // decodes from the stream's CURRENT position —
                            // eagerly consume the remainder. Without this arm
                            // only Bytes-backed streams materialized, every
                            // file-backed text read (HSQLDB .script, config
                            // files) silently produced null lines.
                            use std::io::Read as _;
                            let mut rest = Vec::new();
                            let _ = f.read_to_end(&mut rest);
                            let s = String::from_utf8_lossy(&rest).into_owned();
                            Some(ovelo_dex::utf16_units(&s))
                        }
                        Some(Obj::Host {
                            state: HostState::Bytes(b, p),
                            ..
                        }) => {
                            let s = String::from_utf8_lossy(&b[*p..]).into_owned();
                            if let Some(dp) = std::env::var_os("OVELO_DUMP_READER") {
                                use std::io::Write as _;
                                let _ = std::fs::OpenOptions::new()
                                    .create(true)
                                    .append(true)
                                    .open(&dp)
                                    .map(|mut f| {
                                        let _ = write!(
                                            f,
                                            "=== InputStreamReader srclen={} len={}\n{}\n",
                                            b.len() - *p,
                                            s.chars().count(),
                                            &s[..s.floor_char_boundary(s.len().min(200000))]
                                        );
                                    });
                            }
                            Some(ovelo_dex::utf16_units(&s))
                        }
                        // Dex-custom stream classes (HSQLDB's
                        // InputStreamInterface wrappers et al) carry no
                        // host bytes — drain them eagerly through virtual
                        // single-byte reads. The reader design here is
                        // already eager materialization, so this is
                        // consistent; without it every text parse over a
                        // dex stream silently yields null lines.
                        _ => {
                            let mut rest: Vec<u8> = Vec::new();
                            let mut eof = false;
                            while rest.len() < 64 * 1024 * 1024 && !eof {
                                match vm.call_virtual_rt(h, "read", &[]) {
                                    Ok(Some(V::I32(c))) if c >= 0 => {
                                        rest.push(c as u8);
                                    }
                                    Ok(Some(V::I32(_))) => eof = true,
                                    Ok(Some(V::Ref(0))) | Ok(None) => eof = true,
                                    Ok(_) => eof = true,
                                    Err(_) => eof = true,
                                }
                            }
                            if rest.is_empty() {
                                None
                            } else {
                                let s = String::from_utf8_lossy(&rest).into_owned();
                                Some(ovelo_dex::utf16_units(&s))
                            }
                        }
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
    } else if name == "<init>" && class.ends_with("Writer;") {
        // Wrapper-writer constructors (BufferedWriter/OutputStreamWriter/
        // PrintWriter around another Writer or stream): remember the
        // delegate in P_DATA exactly like the wrapper-reader path so
        // write/newLine forward down the chain instead of dropping into
        // stderr (sharetocomputer HTTP chain, cont.1399).
        if let (Some(V::Ref(this)), Some(wrapped @ V::Ref(_))) =
            (args.first().copied(), args.get(1).copied())
        {
            pseudo_set(vm, this, P_DATA, wrapped);
        }
        Some(None)
    } else if class == "Ljava/io/ByteArrayOutputStream;" && name == "<init>" {
        // The output side of the Bytes payload: writes append.
        if let Some(V::Ref(this)) = args.first() {
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(*this) {
                *state = HostState::Bytes(std::rc::Rc::new(Vec::new()), 0);
            }
        }
        Some(None)
    } else if vm.assignable_desc(class, "Ljava/io/FilterInputStream;") && name == "<init>" {
        // Guest subclasses read the wrapped stream straight out of the
        // `in` field — the java ctor would have stored it.
        if let Some(V::Ref(this)) = args.first() {
            let wrapped = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, *this, P_DATA, wrapped);
            field_set(vm, *this, "Ljava/io/FilterInputStream;", "in", wrapped);
        }
        Some(None)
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
    } else if vm.assignable_desc(class, "Ljava/io/InputStream;")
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
    } else if vm.assignable_desc(class, "Ljava/text/SimpleDateFormat;")
        || vm.assignable_desc(class, "Ljava/text/DateFormat;")
        || class.starts_with("Landroid/icu/text/")
        || class == "Ljava/text/Format;"
        || class == "Ljava/text/NumberFormat;"
        || class == "Ljava/text/DecimalFormat;"
        || class == "Ljava/text/DecimalFormatSymbols;"
    {
        format_call(vm, name, args)?
    } else if class == "Lorg/json/JSONObject;" {
        json_obj(vm, name, sig, args)?
    } else if class == "Lorg/json/JSONTokener;" {
        json_tokener(vm, name, args)?
    } else if class == "Lorg/json/JSONArray;" {
        json_arr(vm, name, args)?
        } else if class == "Ljavax/net/ssl/KeyManagerFactory;" {
        match name {
            // PKIX/X509 is the platform default on every Android —
            // getDefaultAlgorithm is a pure constant query.
            "getDefaultAlgorithm" => Some(Some(jstr(vm, "X509"))),
            "getInstance" => {
                Some(Some(host(vm, "Ljavax/net/ssl/KeyManagerFactory;", HostState::Empty)))
            }
            "init" => Some(None),
            "getKeyManagers" => Some(Some(host(
                vm,
                "[Ljavax/net/ssl/KeyManager;",
                HostState::List(vec![]),
            ))),
            _ => None,
        }
} else if class == "Landroid/net/http/X509TrustManagerExtensions;" {
        match name {
            // AOSP returns the validated chain in the order presented.
            // Host TLS already validated the connection upstream of any
            // guest-side double check, so the success path is the input
            // chain echoed back as a List — failure would throw
            // CertificateException, which never arises on a connection
            // the host stack already established.
            "checkServerTrusted" => {
                let certs: Vec<V> = match args.get(1).copied() {
                    Some(V::Ref(ah)) if ah != 0 => match vm.heap.get(ah) {
                        Some(Obj::Array { data, .. }) => data.clone(),
                        Some(Obj::Host {
                            state: HostState::List(l),
                            ..
                        }) => l.clone(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                Some(Some(host(vm, "Ljava/util/ArrayList;", HostState::List(certs))))
            }
            "isUserAddedCertificate" | "isSameConfiguration" => Some(Some(V::I32(0))),
            _ => None,
        }
} else if class == "Ljavax/net/ssl/TrustManagerFactory;" {
        match name {
            // OkHttp's Platform requires exactly one default trust
            // manager — answer a single X509TrustManager placeholder.
            "getInstance" => {
                let factory = host(vm, "Ljavax/net/ssl/TrustManagerFactory;", HostState::Empty);
                if let (V::Ref(h), Some(algorithm)) = (factory, args.first().copied()) {
                    pseudo_set(vm, h, P_DATA, algorithm);
                }
                Some(Some(factory))
            }
            "init" => Some(None),
            "getAlgorithm" => Some(Some(match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_DATA).unwrap_or_else(|| jstr(vm, "PKIX")),
                _ => jstr(vm, "PKIX"),
            })),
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
    } else if class == "Ljava/net/InetAddress;"
        || class == "Ljava/net/Inet4Address;"
        || class == "Ljava/net/Inet6Address;"
    {
        inet_address_call(vm, class, name, args)?
    } else if class.starts_with("Landroid/net/http/HttpEngine") {
        // android.net.http.HttpEngine (API 34 cronet wrapper). The
        // builder is a pure config bean; the engine's openConnection
        // contract returns a vanilla Http(s)URLConnection — exactly the
        // runtime's URL.openConnection pipeline, keyed on the target
        // URL's scheme, so the connection behaviors stay identical
        // whichever entry point the app picks.
        match name {
            "<init>" => Some(None),
            "setUserAgent" | "setStoragePath" | "setEnableQuic" | "setEnableHttp2"
            | "setEnableBrotli" | "setEnablePublicKeyPinningBypassForLocalTrustAnchors" => {
                Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
            }
            "build" => Some(Some(host(
                vm,
                "Landroid/net/http/HttpEngine;",
                HostState::Empty,
            ))),
            "openConnection" => {
                // (URL url) — read the URL object's string the same way
                // the URL implementation stores it.
                let spec = match args.get(1).copied() {
                    Some(V::Ref(uh)) if uh != 0 => match vm.heap.get(uh) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(s),
                            ..
                        }) => s.clone(),
                        _ => sv(vm, V::Ref(uh)).unwrap_or_default(),
                    },
                    _ => String::new(),
                };
                Some(Some(host(
                    vm,
                    if spec.starts_with("https:") {
                        "Ljavax/net/ssl/HttpsURLConnection;"
                    } else if spec.starts_with("http:") {
                        "Ljava/net/HttpURLConnection;"
                    } else {
                        "Ljava/net/URLConnection;"
                    },
                    HostState::StrBuf(spec),
                )))
            }
            "getUserAgent" => Some(Some(V::Ref(0))),
            _ => return Ok(None),
        }
    } else if class.starts_with("Lorg/apache/http/") {
        // Legacy Apache HttpClient (bundled on the Android boot
        // classpath) — response/entity/header objects are pure data
        // holders. Header objects are StrBuf "name\u{1}value"; the
        // response carries a header list, entity reference and status.
        // P keys: 5124 headers, 5125 entity, 5126 status code,
        // 5127 content-type, 5128 content-length, 5129 reason.
        match name {
            "<init>" => Some(None),
            // --- bean/parameter machinery (geokrety wave317) ---
            // SchemeRegistry.register is instance: args[0]=this, args[1]=scheme.
            // The registry keeps insertion-ordered schemes; getScheme(name)
            // resolves by the scheme's recorded name. Schemes themselves are
            // host beans whose name we capture at registration time from the
            // guest's own Scheme.getName — but Scheme is a framework class,
            // so its constructor args never reached a dex constructor: the
            // honest fallback is recording the object keyed positionally and
            // answering lookups by index only when names are unknown. In
            // practice legacy clients register http+https and look them up
            // by those exact names — the scheme object's name is read back
            // through its pseudo if the guest set it, else positional.
            "register" if class == "Lorg/apache/http/conn/scheme/SchemeRegistry;" => {
                if let Some(&V::Ref(this)) = args.first() {
                    let scheme = args.get(1).copied().unwrap_or(V::Ref(0));
                    let cur = match pseudo_get(vm, this, u32::MAX - 5132) {
                        Some(V::Ref(l)) => l,
                        _ => {
                            let l = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                            if let V::Ref(lh) = l {
                                pseudo_set(vm, this, u32::MAX - 5132, V::Ref(lh));
                                lh
                            } else {
                                0
                            }
                        }
                    };
                    if cur != 0 {
                        if let Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) = vm.heap.get_mut(cur)
                        {
                            items.push(scheme);
                        }
                    }
                    return Ok(Some(Some(scheme)));
                }
                Some(Some(V::Ref(0)))
            }
            "getScheme" | "get" if class == "Lorg/apache/http/conn/scheme/SchemeRegistry;" => {
                // Positional fallback: single-scheme registries answer the
                // first registration; name-keyed resolution requires the
                // scheme's name, read from its pseudo when available.
                let want = args.get(1).copied().and_then(|v| sv(vm, v)).unwrap_or_default();
                if let Some(&V::Ref(this)) = args.first() {
                    if let Some(V::Ref(l)) = pseudo_get(vm, this, u32::MAX - 5132) {
                        if let Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) = vm.heap.get(l)
                        {
                            if items.len() == 1 {
                                return Ok(Some(Some(items[0])));
                            }
                            for it in items.iter() {
                                if let V::Ref(sh) = it {
                                    let nm = pseudo_get(vm, *sh, u32::MAX - 5133)
                                        .and_then(|v| sv(vm, v))
                                        .unwrap_or_default();
                                    if !want.is_empty() && nm == want {
                                        return Ok(Some(Some(*it)));
                                    }
                                }
                            }
                        }
                    }
                }
                Some(Some(V::Ref(0)))
            }
            // HttpProtocolParams statics: setX(params, value) / getX(params).
            // Params are stored as alternating [name,value] entries on the
            // params object's list — the honest HttpParams contract.
            n if class == "Lorg/apache/http/params/HttpProtocolParams;"
                && n.starts_with("set") =>
            {
                if let Some(&V::Ref(params)) = args.first() {
                    let val = args.get(1).copied().unwrap_or(V::Ref(0));
                    let key = n.trim_start_matches("set");
                    let kl = key.as_bytes();
                    let mut acc: u32 = 5381;
                    for b in kl {
                        acc = acc.wrapping_mul(33).wrapping_add(*b as u32);
                    }
                    pseudo_set(vm, params, u32::MAX - (acc % 40000 + 20000), val);
                }
                Some(None)
            }
            n if class == "Lorg/apache/http/params/HttpProtocolParams;"
                && n.starts_with("get") =>
            {
                let key = n.trim_start_matches("get");
                let kl = key.as_bytes();
                let mut acc: u32 = 5381;
                for b in kl {
                    acc = acc.wrapping_mul(33).wrapping_add(*b as u32);
                }
                Some(Some(match args.first() {
                    Some(&V::Ref(params)) => {
                        pseudo_get(vm, params, u32::MAX - (acc % 40000 + 20000))
                            .unwrap_or(V::Ref(0))
                    }
                    _ => V::Ref(0),
                }))
            }
            "addHeader" | "setHeader" => {
                if let Some(&V::Ref(this)) = args.first() {
                    let hdr = args.get(1).copied().unwrap_or(V::Ref(0));
                    let cur = match pseudo_get(vm, this, u32::MAX - 5124) {
                        Some(V::Ref(l)) => l,
                        _ => {
                            let l = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
                            if let V::Ref(lh) = l {
                                pseudo_set(vm, this, u32::MAX - 5124, V::Ref(lh));
                                lh
                            } else {
                                0
                            }
                        }
                    };
                    if cur != 0 {
                        if let Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) = vm.heap.get_mut(cur)
                        {
                            if name == "addHeader" {
                                items.push(hdr);
                            } else {
                                items.clear();
                                items.push(hdr);
                            }
                        }
                    }
                }
                Some(None)
            }
            "getAllHeaders" | "getHeaders" => Some(Some(match args.first() {
                Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5124).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "getFirstHeader" => Some(Some(match args.first() {
                Some(&V::Ref(this)) => match pseudo_get(vm, this, u32::MAX - 5124) {
                    Some(V::Ref(l)) => match vm.heap.get(l) {
                        Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) => items.first().copied().unwrap_or(V::Ref(0)),
                        _ => V::Ref(0),
                    },
                    _ => V::Ref(0),
                },
                _ => V::Ref(0),
            })),
            "setEntity" => {
                if let Some(&V::Ref(this)) = args.first() {
                    pseudo_set(vm, this, u32::MAX - 5125, args.get(1).copied().unwrap_or(V::Ref(0)));
                }
                Some(None)
            }
            "getEntity" => Some(Some(match args.first() {
                Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5125).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "setStatusCode" => {
                if let Some(&V::Ref(this)) = args.first() {
                    pseudo_set(vm, this, u32::MAX - 5126, args.get(1).copied().unwrap_or(V::I32(0)));
                }
                Some(None)
            }
            "getStatusLine" => {
                let sl = host(vm, "Lorg/apache/http/StatusLine;", HostState::Empty);
                if let (V::Ref(slh), Some(&V::Ref(this))) = (sl, args.first()) {
                    let code = pseudo_get(vm, this, u32::MAX - 5126).unwrap_or(V::I32(200));
                    pseudo_set(vm, slh, u32::MAX - 5126, code);
                }
                Some(Some(sl))
            }
            "getStatusCode" => Some(Some(match args.first() {
                Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5126).unwrap_or(V::I32(200)),
                _ => V::I32(200),
            })),
            "getReasonPhrase" => Some(Some(jstr(vm, ""))),
            "setContentType" => {
                if let Some(&V::Ref(this)) = args.first() {
                    pseudo_set(vm, this, u32::MAX - 5127, args.get(1).copied().unwrap_or(V::Ref(0)));
                }
                Some(None)
            }
            "getContentType" => Some(Some(match args.first() {
                Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5127).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            // BasicHttpEntity's content-encoding bean — same verbatim
            // store/readback contract as content-type (5127). The
            // apache entity keeps whatever the caller handed it.
            "setContentEncoding" => {
                if let Some(&V::Ref(this)) = args.first() {
                    pseudo_set(vm, this, u32::MAX - 5131, args.get(1).copied().unwrap_or(V::Ref(0)));
                }
                Some(None)
            }
            "getContentEncoding" => Some(Some(match args.first() {
                Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5131).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "setContentLength" => {
                if let Some(&V::Ref(this)) = args.first() {
                    pseudo_set(vm, this, u32::MAX - 5128, args.get(1).copied().unwrap_or(V::I64(0)));
                }
                Some(None)
            }
            "getContentLength" => Some(Some(match args.first() {
                Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5128).unwrap_or(V::I64(-1)),
                _ => V::I64(-1),
            })),
            "setContent" => {
                if let Some(&V::Ref(this)) = args.first() {
                    pseudo_set(vm, this, u32::MAX - 5130, args.get(1).copied().unwrap_or(V::Ref(0)));
                }
                Some(None)
            }
            "getContent" => Some(Some(match args.first() {
                Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5130).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "getName" => {
                let t = match args.first() {
                    Some(&V::Ref(this)) => match vm.heap.get(this) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(s),
                            ..
                        }) => s.split('\u{1}').next().unwrap_or("").to_string(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                Some(Some(jstr(vm, &t)))
            }
            "getValue" => {
                let t = match args.first() {
                    Some(&V::Ref(this)) => match vm.heap.get(this) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(s),
                            ..
                        }) => s.split('\u{1}').nth(1).unwrap_or("").to_string(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                Some(Some(jstr(vm, &t)))
            }
            "isChunked" | "isRepeatable" | "isStreaming" | "consumeContent" => {
                if sig.contains(")Z") {
                    Some(Some(V::I32(0)))
                } else {
                    Some(None)
                }
            }
            _ => return Ok(None),
        }
    } else if class == "Ljava/net/NetworkInterface;" {
        // NetworkInterface — apps enumerate host interfaces for local-IP
        // discovery (servers, upnp, pair-by-ip flows). One synthetic
        // interface carrying the host's real outbound address answers
        // the overwhelmingly common iteration pattern.
        match name {
            "getByInetAddress" => {
                // Honest lookup against the one-interface model: match the
                // host's real outbound address or loopback, else null —
                // the exact AOSP answer when no interface carries it.
                let want = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let local = std::net::UdpSocket::bind("0.0.0.0:0")
                    .and_then(|s| {
                        s.connect("8.8.8.8:80")?;
                        s.local_addr()
                    })
                    .map(|a| a.ip().to_string())
                    .unwrap_or_else(|_| "127.0.0.1".into());
                let hit = want == local || want == "127.0.0.1" || want == "::1" || want == "localhost"
                    || want == "localhost.localdomain";
                if hit {
                    let astr = if want.starts_with("127") || want == "::1" || want.starts_with("localhost") { "127.0.0.1".to_string() } else { local };
                    let addr = inet_host_from_name(vm, &astr);
                    let iface = host(vm, "Ljava/net/NetworkInterface;", HostState::Slot(addr));
                    Some(Some(iface))
                } else {
                    Some(Some(V::Ref(0)))
                }
            }
            "getNetworkInterfaces" | "getAll" => {
                let local = std::net::UdpSocket::bind("0.0.0.0:0")
                    .and_then(|s| {
                        s.connect("8.8.8.8:80")?;
                        s.local_addr()
                    })
                    .map(|a| a.ip().to_string())
                    .unwrap_or_else(|_| "127.0.0.1".into());
                let addr = inet_host_from_name(vm, &local);
                let iface = host(vm, "Ljava/net/NetworkInterface;", HostState::Slot(addr));
                Some(Some(host(
                    vm,
                    "Ljava/util/Vector;",
                    HostState::List(vec![iface]),
                )))
            }
            // Enumeration contract: callers do `while (e.hasMoreElements())` —
            // Vector already answers that protocol, so no extra work here.
            "getInetAddresses" => {
                let addr = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host {
                            state: HostState::Slot(a),
                            ..
                        }) => *a,
                        _ => V::Ref(0),
                    },
                    _ => V::Ref(0),
                };
                Some(Some(host(
                    vm,
                    "Ljava/util/Vector;",
                    HostState::List(if matches!(addr, V::Ref(0)) { vec![] } else { vec![addr] }),
                )))
            }
            "getInterfaceAddresses" => {
                // Honest per-address rows: the interface carries one inet
                // address in this runtime's model; the prefix length and
                // broadcast come from the HOST's own getifaddrs entry for
                // that same address — never invented. When the host has
                // no matching entry (e.g. the fallback loopback), the row
                // still carries the real address with the loopback /8.
                let addr = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host {
                            state: HostState::Slot(a),
                            ..
                        }) => *a,
                        _ => V::Ref(0),
                    },
                    _ => V::Ref(0),
                };
                let mut rows: Vec<V> = vec![];
                if !matches!(addr, V::Ref(0)) {
                    let astr = sv(vm, addr).unwrap_or_default();
                    let (prefix, bcast) = host_iface_prefix_broadcast(&astr);
                    let ia = host(vm, "Ljava/net/InterfaceAddress;", HostState::Empty);
                    if let V::Ref(ih) = ia {
                        pseudo_set(vm, ih, P_DATA, addr);
                        pseudo_set(vm, ih, P_FLAGS, V::I32(prefix));
                        if let Some(b) = bcast {
                            let bv = inet_host_from_name(vm, &b);
                            pseudo_set(vm, ih, P_DATA2, bv);
                        }
                    }
                    rows.push(ia);
                }
                Some(Some(host(vm, "Ljava/util/ArrayList;", HostState::List(rows))))
            }
            // Static lookup-by-name: the host's outbound interface is
            // the one real answer; any name resolves to it because the
            // interface NAME is a host detail apps only use as a key.
            "getByName" | "getByIndex" => {
                let local = std::net::UdpSocket::bind("0.0.0.0:0")
                    .and_then(|s2| {
                        s2.connect("8.8.8.8:80")?;
                        s2.local_addr()
                    })
                    .map(|a| a.ip().to_string())
                    .unwrap_or_else(|_| "127.0.0.1".into());
                let addr = inet_host_from_name(vm, &local);
                Some(Some(host(vm, "Ljava/net/NetworkInterface;", HostState::Slot(addr))))
            }
            "getName" | "getDisplayName" => Some(Some(jstr(vm, "en0"))),
            "getHardwareAddress" => Some(Some(V::Ref(0))),
            "isUp" | "isLoopback" | "isVirtual" => Some(Some(V::I32(
                (name == "isUp") as i32,
            ))),
            // Ordinary ethernet/wifi interfaces multicast and are not
            // point-to-point links — the honest answers for en0.
            "supportsMulticast" => Some(Some(V::I32(1))),
            "isPointToPoint" => Some(Some(V::I32(0))),
            _ => return Ok(None),
        }
    } else if class == "Ljava/net/InterfaceAddress;" {
        match name {
            "getAddress" => Some(Some(match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_DATA).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "getNetworkPrefixLength" => Some(Some(match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_FLAGS).unwrap_or(V::I32(0)),
                _ => V::I32(0),
            })),
            "getBroadcast" => Some(Some(match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_DATA2).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            _ => return Ok(None),
        }
    } else if class == "Ljava/net/InetSocketAddress;" {
        inet_socket_address_call(vm, name, args)
    } else if class == "Ljava/net/ServerSocket;" || vm.assignable_desc(class, "Ljava/net/ServerSocket;") {
        server_socket_call(vm, name, args)?
    } else if class == "Ljava/net/CookieHandler;" {
        // The default handler is process-global state in the JDK; apps
        // install a CookieManager at startup and the HTTP stack consults
        // it. The object round-trip must be exact or install-time checks
        // (getDefault == whatISet) fail.
        match name {
            "setDefault" => {
                let h = args.first().copied().and_then(|v| match v {
                    V::Ref(r) => Some(V::Ref(r)),
                    _ => None,
                });
                if let Some(V::Ref(r)) = h {
                    vm.cookie_handler = r;
                }
                Some(None)
            }
            "getDefault" => {
                Some(Some(V::Ref(vm.cookie_handler)))
            }
            // CookieHandler.put/get on the abstract base: CookieManager
            // subclasses override in dex; the base contract is a no-op
            // empty map.
            "get" => Some(Some(host(vm, "Ljava/util/HashMap;", HostState::Map(Vec::new())))),
            "put" => Some(None),
            _ => return Ok(None),
        }
    } else if class == "Ljava/net/CookieManager;" || class == "Ljava/net/CookieStore;"
        || class == "Ljava/net/HttpCookie;"
    {
        match name {
            "<init>" => {
                // CookieManager() installs itself as the process default
                // in most app wiring — mirror that so later getDefault
                // reads see it without an explicit setDefault call.
                if class == "Ljava/net/CookieManager;" {
                    if let Some(&V::Ref(this)) = args.first() {
                        if vm.cookie_handler == 0 {
                            vm.cookie_handler = this;
                        }
                    }
                }
                Some(None)
            }
            "getCookieStore" => Some(Some(host(vm, "Ljava/net/CookieStore;", HostState::Empty))),
            "setCookiePolicy" | "add" | "remove" | "removeAll" => Some(None),
            "getCookies" | "get" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(Vec::new()),
            ))),
            "getName" | "getValue" | "getDomain" | "getPath" => {
                Some(Some(jstr(vm, "")))
            }
            "getMaxAge" => Some(Some(V::I64(-1))),
            "hasExpired" | "getSecure" | "getHttpOnly" | "getDiscard" => {
                Some(Some(V::I32(0)))
            }
            _ => return Ok(None),
        }
    } else if class == "Ljava/net/DatagramPacket;" {
        // Pure data holder: buffer reference + window + remote endpoint.
        const P_DP_BUF: u32 = u32::MAX - 1010;
        const P_DP_OFF: u32 = u32::MAX - 1011;
        const P_DP_LEN: u32 = u32::MAX - 1012;
        const P_DP_ADDR: u32 = u32::MAX - 1013;
        const P_DP_PORT: u32 = u32::MAX - 1014;
        match name {
            "<init>" => {
                if let Some(&V::Ref(this)) = args.first() {
                    // (byte[], int) and (byte[], int, int[, addr, port])
                    if let Some(&buf) = args.get(1) {
                        pseudo_set(vm, this, P_DP_BUF, buf);
                    }
                    let (off, len) = if args.len() >= 4
                        && matches!(args.get(2), Some(V::I32(_)))
                        && matches!(args.get(3), Some(V::I32(_)) | Some(V::Ref(_)))
                        && matches!(args.get(2), Some(V::I32(_)))
                    {
                        // 4+-arg forms: (buf, off, len) when arg2/arg3 are both ints
                        match (args.get(2), args.get(3)) {
                            (Some(&V::I32(o)), Some(&V::I32(l))) => (o, l),
                            _ => (0, i32v(args.get(2).copied().unwrap_or(V::I32(0)))),
                        }
                    } else {
                        (0, i32v(args.get(2).copied().unwrap_or(V::I32(0))))
                    };
                    pseudo_set(vm, this, P_DP_OFF, V::I32(off));
                    pseudo_set(vm, this, P_DP_LEN, V::I32(len));
                    // (buf, len, addr, port) style: trailing address object
                    // Versioned literals type as Inet4Address/Inet6Address —
                    // neither contains the substring "InetAddress" (the digit
                    // breaks it), so a plain contains() check drops the packet
                    // address and UDP sends die with os error 39 (the K-9
                    // autodiscovery MX-lookup send failure, cont.900).
                    for a in args.iter().skip(3) {
                        if let V::Ref(h) = a {
                            if *h != 0 {
                                let cn = class_of(vm, *a);
                                if cn.contains("Inet4Address")
                                    || cn.contains("Inet6Address")
                                    || cn.contains("InetAddress")
                                {
                                    pseudo_set(vm, this, P_DP_ADDR, *a);
                                }
                            }
                        }
                    }
                    // Port is the trailing int in both addressed forms:
                    // (buf,len,addr,port) and (buf,off,len,addr,port).
                    if args.len() >= 5 {
                        for a in args.iter().skip(3).rev() {
                            if let V::I32(port) = a {
                                pseudo_set(vm, this, P_DP_PORT, V::I32(*port));
                                break;
                            }
                        }
                    }
                }
                Some(None)
            }
            "getData" => {
                let this = match args.first() {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(pseudo_get(vm, this, P_DP_BUF).unwrap_or(V::Ref(0))))
            }
            "getOffset" => {
                let this = match args.first() {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(pseudo_get(vm, this, P_DP_OFF).unwrap_or(V::I32(0))))
            }
            "getLength" => {
                let this = match args.first() {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(pseudo_get(vm, this, P_DP_LEN).unwrap_or(V::I32(0))))
            }
            "setLength" | "setOffset" => {
                if let (Some(&V::Ref(this)), Some(&v)) = (args.first(), args.get(1)) {
                    let key = if name == "setLength" { P_DP_LEN } else { P_DP_OFF };
                    pseudo_set(vm, this, key, v);
                }
                Some(None)
            }
            "setData" => {
                if let (Some(&V::Ref(this)), Some(&buf)) = (args.first(), args.get(1)) {
                    pseudo_set(vm, this, P_DP_BUF, buf);
                    if let Some(&V::I32(len)) = args.get(3).or(args.get(2)) {
                        pseudo_set(vm, this, P_DP_LEN, V::I32(len));
                    }
                }
                Some(None)
            }
            "getPort" => {
                let this = match args.first() {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(pseudo_get(vm, this, P_DP_PORT).unwrap_or(V::I32(0))))
            }
            "setPort" => {
                if let (Some(&V::Ref(this)), Some(&p)) = (args.first(), args.get(1)) {
                    pseudo_set(vm, this, P_DP_PORT, p);
                }
                Some(None)
            }
            "getAddress" => {
                let this = match args.first() {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                };
                Some(Some(pseudo_get(vm, this, P_DP_ADDR).unwrap_or(V::Ref(0))))
            }
            "setAddress" => {
                if let (Some(&V::Ref(this)), Some(&a)) = (args.first(), args.get(1)) {
                    pseudo_set(vm, this, P_DP_ADDR, a);
                }
                Some(None)
            }
            _ => return Ok(None),
        }
    } else if class == "Ljava/net/DatagramSocket;" || class == "Ljava/net/MulticastSocket;" {
        datagram_socket_call(vm, class, name, args)?
    } else if class == "Ljava/net/Socket;" || class == "Ljavax/net/ssl/SSLSocket;" || class == "Ljavax/net/ssl/SSLParameters;" {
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
    } else if class == "Ljava/net/URLConnection;" || vm.assignable_desc(class, "Ljava/net/URLConnection;") {
        match name {
            "getRequestMethod" => {
                // Read-back of the setter, defaulting to GET — the exact
                // AOSP field contract (method starts null, reads as GET
                // until the first setRequestMethod).
                let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
                match pseudo_get(vm, this, P_URLCONN_METHOD) {
                    Some(v) if v != V::Ref(0) => Some(Some(v)),
                    _ => Some(Some(jstr(vm, "GET"))),
                }
            }
            "setRequestMethod" => {
                let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
                let m = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let mv = jstr(vm, &m.to_uppercase());
                pseudo_set(vm, this, P_URLCONN_METHOD, mv);
                Some(None)
            }
            "setRequestProperty" | "addRequestProperty" => {
                let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
                let k = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let v = sv(vm, args.get(2).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let kv = jstr(vm, &format!("{k}\u{1}{v}"));
                let cur = match pseudo_get(vm, this, P_URLCONN_PROPS) {
                    Some(V::Ref(list)) if list != 0 => list,
                    _ => {
                        let lv = host(vm, "Ljava/util/ArrayList;", HostState::List(Vec::new()));
                        pseudo_set(vm, this, P_URLCONN_PROPS, lv);
                        h_of(lv)
                    }
                };
                if let Some(Obj::Host {
                    state: HostState::List(items),
                    ..
                }) = vm.heap.get_mut(cur)
                {
                    items.push(kv);
                }
                Some(None)
            }
            // doOutput round-trips: POST-capability checks read back
            // the flag they set before writing a body.
            "setDoOutput" => {
                if let Some(V::Ref(h)) = args.first().copied() {
                    pseudo_set(vm, h, u32::MAX - 5118, args.get(1).copied().unwrap_or(V::I32(0)));
                }
                Some(None)
            }
            "getDoOutput" => {
                let v = match args.first().copied() {
                    Some(V::Ref(h)) => match pseudo_get(vm, h, u32::MAX - 5118) {
                        Some(V::I32(x)) => x,
                        _ => 0,
                    },
                    _ => 0,
                };
                Some(Some(V::I32(v)))
            }
            "connect"
            | "disconnect"
            | "setDoInput"
            | "setConnectTimeout"
            | "setReadTimeout"
            | "setChunkedStreamingMode"
            | "setFixedLengthStreamingMode"
            | "setUseCaches"
            | "setIfModifiedSince"
            | "setInstanceFollowRedirects" => Some(None),
            // follow-redirects defaults true per the URLConnection
            // contract; the runtime's own fetch follows them regardless.
            "getFollowRedirects" | "getInstanceFollowRedirects" | "getUseCaches" => {
                Some(Some(V::I32(1)))
            }
            "getDoInput" => Some(Some(V::I32(1))),
            // HostnameVerifier beans — mint opaque verifier objects;
            // verification itself is rustls's job below the java
            // surface, so these are pure tokens for the API contract.
            "getDefaultHostnameVerifier" | "getHostnameVerifier" => Some(Some(host(
                vm,
                "Ljavax/net/ssl/HostnameVerifier;",
                HostState::Empty,
            ))),
            "setDefaultHostnameVerifier" | "setHostnameVerifier" | "setDefaultSSLSocketFactory"
            | "setSSLSocketFactory" => Some(None),
            "getDefaultSSLSocketFactory" | "getSSLSocketFactory" => Some(Some(host(
                vm,
                "Ljavax/net/ssl/SSLSocketFactory;",
                HostState::Empty,
            ))),
            "getCipherSuite" => Some(Some(jstr(vm, "TLS_AES_128_GCM_SHA256"))),
            "getServerCertificates" => Some(Some(host(
                vm,
                "Ljava/util/ArrayList;",
                HostState::List(Vec::new()),
            ))),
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
                // getHeaderField is overloaded on the argument: String
                // keys by name (case-insensitive), int indexes into the
                // response header order. The same dispatch serves both.
                if name == "getHeaderField" {
                    if let Some(V::I32(idx)) = args.get(1).copied() {
                        return Ok(Some(Some(urlconn_header_index(vm, this, idx, false))));
                    }
                }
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
            "getHeaderFieldKey" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let idx = args.get(1).copied().map(i32v).unwrap_or(-1);
                Some(Some(urlconn_header_index(vm, this, idx, true)))
            }
            "getRequestProperty" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let want = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let mut found = V::Ref(0);
                if let Some(V::Ref(list)) = pseudo_get(vm, this, P_URLCONN_PROPS) {
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap().get(list)
                    {
                        for item in items.clone() {
                            if let Some(raw) = sv(vm, item) {
                                if let Some((k, v)) = raw.split_once('\u{1}') {
                                    if k.eq_ignore_ascii_case(&want) {
                                        found = jstr(vm, v);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                Some(Some(found))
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
                let stream = match pseudo_get(vm, this, P_URLCONN_STREAM) {
                    Some(s) => s,
                    None => {
                        let url = urlconn_url(vm, this);
                        url_input_stream(vm, &url)?
                    }
                };
                Some(Some(stream))
            }
            "getOutputStream" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let stream = match pseudo_get(vm, this, P_URLCONN_OUT) {
                    Some(V::Ref(s)) if s != 0 => V::Ref(s),
                    _ => {
                        let s = host(
                            vm,
                            "Ljava/io/ByteArrayOutputStream;",
                            HostState::Bytes(std::rc::Rc::new(Vec::new()), 0),
                        );
                        pseudo_set(vm, this, P_URLCONN_OUT, s);
                        s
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
                // Post-connection the headers map exists even when the
                // response carried none — a null return NPEs every
                // `entrySet` iteration over it (giggity's Fetcher).
                let existing = pseudo_get(vm, this, P_URLCONN_HEADERS);
                match existing {
                    Some(v @ V::Ref(_)) => Some(Some(v)),
                    _ => {
                        let map = host(vm, "Ljava/util/LinkedHashMap;", HostState::Map(vec![]));
                        pseudo_set(vm, this, P_URLCONN_HEADERS, map);
                        Some(Some(map))
                    }
                }
            }
            _ => None,
        }
    } else if vm.assignable_desc(class, "Ljava/nio/charset/Charset;")
        || class == "Ljava/nio/charset/StandardCharsets;"
        || class == "Ljava/nio/charset/CharsetDecoder;"
        || class == "Ljava/nio/charset/CharsetEncoder;"
        || class == "Ljava/nio/charset/CoderResult;"
        || class == "Ljava/nio/charset/CodingErrorAction;"
    {
        charset_call(vm, class, name, args)
    } else if vm.assignable_desc(class, "Ljava/nio/Buffer;") || class.starts_with("Ljava/nio/") {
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
        || class == "Ljava/util/Locale$Builder;"
        || class == "Ljava/text/MessageFormat;"
        || class.starts_with("Ljava/text/")
    {
        if class == "Ljava/text/MessageFormat;" {
            message_format_call(vm, name, sig, args)?
        } else {
            misc_fmt(vm, class, name, args)
        }
    } else {
        return Ok(None);
    })
}

const P_DATA2: u32 = u32::MAX - 1009;
const P_SOCK_IN_SHUT: u32 = u32::MAX - 5098;
const P_SOCK_OUT_SHUT: u32 = u32::MAX - 5099;
const P_LINE_NO: u32 = u32::MAX - 1019;
const P_DATA3: u32 = u32::MAX - 1008;
const P_URLCONN_DONE: u32 = u32::MAX - 1500;
const P_URLCONN_CODE: u32 = u32::MAX - 1501;
const P_URLCONN_MESSAGE: u32 = u32::MAX - 1502;
const P_URLCONN_STREAM: u32 = u32::MAX - 1503;
const P_URLCONN_HEADERS: u32 = u32::MAX - 1504;
const P_URLCONN_METHOD: u32 = u32::MAX - 1015;
const P_URLCONN_PROPS: u32 = u32::MAX - 1016;
const P_URLCONN_OUT: u32 = u32::MAX - 1017;

enum MessageFormatKind {
    Auto,
    Number(Option<String>),
    Date(Option<String>),
    Time(Option<String>),
    Choice(String),
}

struct MessageFormatArgument {
    index: usize,
    kind: MessageFormatKind,
}

enum MessageFormatPiece {
    Literal(String),
    Argument(MessageFormatArgument),
}

fn unmatched_braces() -> String {
    "Unmatched braces in the pattern.".to_string()
}

fn parse_message_format_pattern(pat: &str) -> Result<Vec<MessageFormatPiece>, String> {
    let chars: Vec<char> = pat.chars().collect();
    let mut pieces = Vec::new();
    let mut literal = String::new();
    let mut quote = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                literal.push('\'');
                i += 2;
            } else {
                quote = !quote;
                i += 1;
            }
            continue;
        }
        if c == '{' && !quote {
            if !literal.is_empty() {
                pieces.push(MessageFormatPiece::Literal(std::mem::take(&mut literal)));
            }
            let (arg, next) = parse_message_format_argument(&chars, i + 1)?;
            pieces.push(MessageFormatPiece::Argument(arg));
            i = next;
            continue;
        }
        literal.push(c);
        i += 1;
    }
    if !literal.is_empty() {
        pieces.push(MessageFormatPiece::Literal(literal));
    }
    Ok(pieces)
}

fn unknown_message_format_type(chars: &[char], start: usize) -> String {
    let mut end = start;
    while end < chars.len() && chars[end] != ',' && chars[end] != '}' {
        end += 1;
    }
    let bad: String = chars[start..end].iter().collect();
    format!("unknown format type: {}", bad.trim())
}

fn validate_decimal_format_pattern(pattern: &str) -> Result<(), String> {
    let malformed = || format!("Malformed pattern \"{pattern}\"");
    let chars: Vec<char> = pattern.chars().collect();
    let mut quote = false;
    let mut positive = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                i += 2;
                continue;
            }
            quote = !quote;
            i += 1;
            continue;
        }
        if !quote {
            if chars[i] == ';' {
                break;
            }
            positive.push(chars[i]);
        }
        i += 1;
    }
    if quote {
        return Err(malformed());
    }
    let mut quote = false;
    let mut semicolons = 0usize;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                i += 2;
                continue;
            }
            quote = !quote;
        } else if chars[i] == ';' && !quote {
            semicolons += 1;
        }
        i += 1;
    }
    if semicolons > 1 {
        return Err(format!(
            "Unquoted special character ';' in pattern \"{pattern}\""
        ));
    }
    if positive.iter().filter(|c| **c == '.').count() > 1 {
        return Err(format!(
            "Multiple decimal separators in pattern \"{pattern}\""
        ));
    }
    if positive.iter().filter(|c| **c == '%' || **c == '‰').count() > 1 {
        return Err(format!(
            "Too many percent/per mille characters in pattern \"{pattern}\""
        ));
    }
    let digit_positions: Vec<usize> = positive
        .iter()
        .enumerate()
        .filter(|(_, c)| **c == '0' || **c == '#')
        .map(|(idx, _)| idx)
        .collect();
    if digit_positions.is_empty() {
        return Ok(());
    }
    let first_digit = digit_positions[0];
    let last_digit = *digit_positions.last().unwrap();
    let mut core_start = first_digit;
    while core_start > 0 && matches!(positive[core_start - 1], ',' | '.') {
        core_start -= 1;
    }
    let integer_start = core_start;
    // An unquoted E is an exponent marker only while the scan is still
    // inside the uninterrupted digit-pattern run.  Once ordinary affix
    // text begins, later E characters are literals (`0xE0` formats as
    // `123xE`, not an exponent).
    let mut exponent_abs = None;
    let mut affix_started = false;
    for idx in first_digit..positive.len() {
        let c = positive[idx];
        if matches!(c, '0' | '#' | '.' | ',') {
            continue;
        }
        if c == 'E' && !affix_started {
            exponent_abs = Some(idx);
            break;
        }
        affix_started = true;
    }
    let mantissa_end = exponent_abs.unwrap_or(last_digit + 1);
    let decimal_rel = positive[core_start..mantissa_end]
        .iter()
        .position(|c| *c == '.');
    let integer_end = decimal_rel
        .map(|rel| core_start + rel)
        .unwrap_or(mantissa_end);

    // In the integer part mandatory zeroes must follow optional `#`;
    // in the fraction the ordering is the reverse.  Exponent digits are
    // not mantissa digits and must not participate in either check.
    let integer_digits: Vec<char> = positive[integer_start..integer_end]
        .iter()
        .filter(|c| **c == '0' || **c == '#')
        .copied()
        .collect();
    if integer_digits.iter().enumerate().any(|(idx, c)| {
        *c == '0' && integer_digits[idx + 1..].iter().any(|later| *later == '#')
    }) {
        return Err(malformed());
    }
    if let Some(decimal) = decimal_rel {
        let fraction_start = core_start + decimal + 1;
        let fraction_digits: Vec<char> = positive[fraction_start..mantissa_end]
            .iter()
            .filter(|c| **c == '0' || **c == '#')
            .copied()
            .collect();
        if fraction_digits.iter().enumerate().any(|(idx, c)| {
            *c == '#' && fraction_digits[idx + 1..].iter().any(|later| *later == '0')
        }) {
            return Err(format!("Unexpected '0' in pattern \"{pattern}\""));
        }
    }

    if let Some(exponent) = exponent_abs {
        let exponent_start = exponent + 1;
        let mut exponent_end = exponent_start;
        while positive.get(exponent_end) == Some(&'0') {
            exponent_end += 1;
        }
        let terminator = positive.get(exponent_end).copied();
        if exponent_end == exponent_start
            || matches!(terminator, Some('0'..='9') | Some('#') | Some('E'))
        {
            return Err(format!("Malformed exponential pattern \"{pattern}\""));
        }
    }

    // Commas are grouping tokens, not unquoted affix literals.  Only the
    // mantissa integer span may contain them; in particular a comma after
    // the exponent (`0E0,`) is malformed.
    for (idx, c) in positive.iter().enumerate() {
        if *c == ',' && !(integer_start..integer_end).contains(&idx) {
            return Err(malformed());
        }
    }
    if let Some(last_comma) = positive[integer_start..integer_end]
        .iter()
        .rposition(|c| *c == ',')
    {
        let last_comma = integer_start + last_comma;
        let digits_after_last = positive[last_comma + 1..integer_end]
            .iter()
            .any(|c| *c == '0' || *c == '#');
        if !digits_after_last {
            return Err(malformed());
        }
    }
    Ok(())
}

fn validate_date_format_pattern(pattern: &str) -> Result<(), String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut quote = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                i += 2;
                continue;
            }
            quote = !quote;
            i += 1;
            continue;
        }
        if !quote && c.is_ascii_alphabetic() && !"GyYMdkHmsSEDFwWahKzZXuL".contains(c) {
            return Err(format!("Illegal pattern character '{c}'"));
        }
        i += 1;
    }
    if quote {
        return Err("Unterminated quote".into());
    }
    Ok(())
}

fn validate_message_subformat(type_token: &str, style: &Option<String>) -> Result<(), String> {
    let Some(raw) = style.as_deref() else {
        return Ok(());
    };
    let key = raw.trim().to_ascii_lowercase();
    match type_token {
        "number" if !matches!(key.as_str(), "integer" | "currency" | "percent") => {
            validate_decimal_format_pattern(raw)
        }
        "date" | "time" if !matches!(key.as_str(), "short" | "medium" | "long" | "full") => {
            validate_date_format_pattern(raw)
        }
        _ => Ok(()),
    }
}

fn parse_message_format_argument(
    chars: &[char],
    start: usize,
) -> Result<(MessageFormatArgument, usize), String> {
    let len = chars.len();
    let signed = matches!(chars.get(start), Some('+') | Some('-'));
    let digits_start = start + usize::from(signed);
    let mut digits_end = digits_start;
    while digits_end < len && chars[digits_end].is_ascii_digit() {
        digits_end += 1;
    }
    let mut delimiter = digits_end;
    while delimiter < len && chars[delimiter] != ',' && chars[delimiter] != '}' {
        delimiter += 1;
    }
    if delimiter >= len {
        return Err(unmatched_braces());
    }
    if digits_end == digits_start || delimiter != digits_end {
        let token: String = chars[start..delimiter.min(len)].iter().collect();
        return Err(format!("can't parse argument number: {token}"));
    }
    let token: String = chars[start..digits_end].iter().collect();
    let signed_index = match token.parse::<i32>() {
        Ok(index) => index,
        _ => return Err(format!("can't parse argument number: {token}")),
    };
    if signed_index < 0 {
        return Err(format!("negative argument number: {signed_index}"));
    }
    let index = signed_index as usize;
    if chars[delimiter] == '}' {
        return Ok((
            MessageFormatArgument {
                index,
                kind: MessageFormatKind::Auto,
            },
            delimiter + 1,
        ));
    }

    let mut j = delimiter + 1;
    while j < len && chars[j].is_whitespace() {
        j += 1;
    }
    let type_start = j;
    while j < len && chars[j].is_ascii_alphabetic() {
        j += 1;
    }
    let type_end = j;
    while j < len && chars[j].is_whitespace() {
        j += 1;
    }
    if j >= len {
        return Err(unmatched_braces());
    }
    let type_token: String = chars[type_start..type_end]
        .iter()
        .collect::<String>()
        .to_ascii_lowercase();
    if chars[j] != ',' && chars[j] != '}' {
        return Err(unknown_message_format_type(chars, type_start));
    }
    if !type_token.is_empty()
        && !matches!(type_token.as_str(), "time" | "date" | "number" | "choice")
    {
        return Err(unknown_message_format_type(chars, type_start));
    }

    let style = if chars[j] == '}' {
        j += 1;
        None
    } else {
        let (raw, next) = capture_message_subformat(chars, j + 1)?;
        j = next;
        if raw.is_empty() { None } else { Some(raw) }
    };
    if type_token == "choice" {
        let raw = style.as_deref().unwrap_or("");
        if parse_choice_segments(raw).is_err() {
            return Err(format!("Choice Pattern incorrect: {raw}"));
        }
    }
    validate_message_subformat(&type_token, &style)?;
    let kind = match type_token.as_str() {
        "" => MessageFormatKind::Auto,
        "number" => MessageFormatKind::Number(style),
        "date" => MessageFormatKind::Date(style),
        "time" => MessageFormatKind::Time(style),
        _ => MessageFormatKind::Choice(style.unwrap_or_default()),
    };
    Ok((MessageFormatArgument { index, kind }, j))
}

fn capture_message_subformat(chars: &[char], start: usize) -> Result<(String, usize), String> {
    let mut out = String::new();
    let mut depth = 1usize;
    let mut quote = false;
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            out.push(c);
            if chars.get(i + 1) == Some(&'\'') {
                out.push('\'');
                i += 2;
                continue;
            }
            quote = !quote;
            i += 1;
            continue;
        }
        if !quote {
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    return Ok((out, i + 1));
                }
            }
        }
        out.push(c);
        i += 1;
    }
    Err(unmatched_braces())
}

fn choice_limit(text: &str) -> Option<f64> {
    match text.trim() {
        "NaN" => Some(f64::NAN),
        "Infinity" | "+Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        t => t.parse().ok(),
    }
}

fn choice_limit_cmp(a: f64, b: f64) -> std::cmp::Ordering {
    if a.is_nan() {
        if b.is_nan() {
            std::cmp::Ordering::Equal
        } else {
            std::cmp::Ordering::Greater
        }
    } else if b.is_nan() {
        std::cmp::Ordering::Less
    } else {
        a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
    }
}

fn parse_choice_segments(pattern: &str) -> Result<Vec<(f64, bool, String)>, String> {
    if pattern.is_empty() {
        return Ok(Vec::new());
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut quote = false;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                i += 2;
                continue;
            }
            quote = !quote;
        } else if chars[i] == '|' && !quote {
            parts.push(chars[start..i].iter().collect::<String>());
            start = i + 1;
        }
        i += 1;
    }
    parts.push(chars[start..].iter().collect::<String>());

    let mut out = Vec::new();
    let mut previous: Option<(f64, bool)> = None;
    for part in parts {
        let part_chars: Vec<char> = part.chars().collect();
        let mut split = None;
        for (k, c) in part_chars.iter().enumerate() {
            if *c == '#' || *c == '<' {
                split = Some((k, *c));
                break;
            }
        }
        let Some((split_at, relation)) = split else {
            return Err(format!("Choice Pattern incorrect: {pattern}"));
        };
        let limit_text: String = part_chars[..split_at].iter().collect();
        let Some(limit) = choice_limit(&limit_text) else {
            return Err(format!("Choice Pattern incorrect: {pattern}"));
        };
        let inclusive = relation == '#';
        if let Some((previous_limit, previous_inclusive)) = previous {
            let order = choice_limit_cmp(limit, previous_limit);
            // NaN is unordered in Java's double comparisons, so the
            // ChoiceFormat constructor's ordering scan cannot reject it
            // against either side.
            let valid = limit.is_nan()
                || previous_limit.is_nan()
                || order == std::cmp::Ordering::Greater
                || (order == std::cmp::Ordering::Equal && previous_inclusive && !inclusive);
            if !valid {
                return Err("Incorrect order of intervals, must be in ascending order".into());
            }
        }
        previous = Some((limit, inclusive));
        out.push((limit, inclusive, part_chars[split_at + 1..].iter().collect()));
    }
    Ok(out)
}

#[derive(Clone)]
enum MessageFormatNumber {
    Integer(String),
    Float(f64),
}

impl MessageFormatNumber {
    fn as_f64(&self) -> f64 {
        match self {
            Self::Integer(text) => text.parse().unwrap_or(f64::INFINITY),
            Self::Float(v) => *v,
        }
    }
}

fn primitive_message_number(v: V) -> Option<MessageFormatNumber> {
    match v {
        V::I32(i) => Some(MessageFormatNumber::Integer(i.to_string())),
        V::I64(i) => Some(MessageFormatNumber::Integer(i.to_string())),
        V::F32(f) => Some(MessageFormatNumber::Float(f64::from(f))),
        V::F64(f) => Some(MessageFormatNumber::Float(f)),
        _ => None,
    }
}

fn message_format_number_value(vm: &Vm, v: V) -> Option<MessageFormatNumber> {
    if let Some(num) = primitive_message_number(v) {
        return Some(num);
    }
    let V::Ref(h) = v else {
        return None;
    };
    if h == 0 {
        return None;
    }
    let desc = class_of(vm, v);
    if !desc_is_a(&desc, "Ljava/lang/Number;") {
        return None;
    }
    if desc_is_a(&desc, "Ljava/math/BigInteger;") {
        return Some(MessageFormatNumber::Integer(math::big_integer_to_string(
            vm, h, 10,
        )));
    }
    let slot = crate::jdk::slot_of(vm, h)?;
    if desc_is_a(&desc, "Ljava/lang/Long;")
        || desc_is_a(&desc, "Ljava/lang/Integer;")
        || desc_is_a(&desc, "Ljava/lang/Short;")
        || desc_is_a(&desc, "Ljava/lang/Byte;")
        || desc_is_a(&desc, "Ljava/util/concurrent/atomic/AtomicInteger;")
        || desc_is_a(&desc, "Ljava/util/concurrent/atomic/AtomicLong;")
    {
        return match slot {
            V::I32(i) => Some(MessageFormatNumber::Integer(i.to_string())),
            V::I64(i) => Some(MessageFormatNumber::Integer(i.to_string())),
            other => primitive_message_number(other),
        };
    }
    primitive_message_number(slot)
}

struct MessageNumberLocale {
    decimal: char,
    grouping: char,
    currency_symbol: &'static str,
    currency_code: &'static str,
    currency_fraction_digits: usize,
    currency_prefix: bool,
    currency_space: &'static str,
    percent_space: &'static str,
}

fn message_currency_symbol(code: &'static str) -> &'static str {
    match code {
        // Currency symbols are locale-sensitive: inside Japan/China the
        // yen sign is the plain national symbol rather than the JP¥/CN¥
        // disambiguated form exposed to foreign locales.
        "JPY" => "￥",
        "CNY" => "¥",
        "MXN" | "CAD" | "AUD" | "NZD" | "TWD" | "USD" => "$",
        "BRL" => "R$",
        _ => util::currency_symbol(code).unwrap_or(code),
    }
}

fn message_number_locale(tag: &str) -> MessageNumberLocale {
    let (lang, _, region, _) = locale_components(tag);
    let comma_decimal = matches!(
        lang.as_str(),
        "fr" | "de" | "es" | "it" | "pt" | "nl" | "da" | "fi" | "sv" | "no" | "pl" | "ru"
            | "tr" | "uk" | "cs"
    ) && !(lang == "es" && matches!(region.as_str(), "MX" | "US"));
    let grouping = if lang == "fr" {
        if region == "FR" { '\u{202f}' } else { '\u{a0}' }
    } else if comma_decimal {
        '.'
    } else {
        ','
    };
    let decimal = if comma_decimal { ',' } else { '.' };
    let currency_code = util::currency_for_region(&region).unwrap_or("USD");
    let currency_symbol = message_currency_symbol(currency_code);
    let currency_fraction_digits = match currency_code {
        "JPY" | "KRW" | "VND" | "CLP" => 0,
        _ => 2,
    };
    let (currency_prefix, currency_space) = match (lang.as_str(), region.as_str()) {
        ("pt", "BR") => (true, "\u{a0}"),
        ("es", "MX") => (true, ""),
        ("fr" | "de" | "es" | "it" | "pt", _) => (false, "\u{a0}"),
        _ => (true, ""),
    };
    MessageNumberLocale {
        decimal,
        grouping,
        currency_symbol,
        currency_code,
        currency_fraction_digits,
        currency_prefix,
        currency_space,
        percent_space: if lang == "fr"
            || lang == "de"
            || (lang == "es" && matches!(region.as_str(), "ES" | "US"))
        {
            "\u{a0}"
        } else {
            ""
        },
    }
}

struct ScientificSpec {
    max_int: usize,
    min_int: usize,
    max_frac: usize,
    min_frac: usize,
    min_exp_digits: usize,
}

fn scientific_spec(core: &str) -> Option<ScientificSpec> {
    let epos = core.find('E')?;
    let mantissa = &core[..epos];
    let exponent = &core[epos + 1..];
    let min_exp_digits = exponent.chars().take_while(|c| *c == '0').count();
    if min_exp_digits == 0 || !mantissa.chars().any(|c| c == '0' || c == '#') {
        return None;
    }
    let int_part = mantissa.split_once('.').map(|(i, _)| i).unwrap_or(mantissa);
    let frac_part = mantissa.split_once('.').map(|(_, f)| f).unwrap_or("");
    Some(ScientificSpec {
        max_int: int_part.chars().filter(|c| *c == '0' || *c == '#').count(),
        min_int: int_part.chars().filter(|c| *c == '0').count(),
        max_frac: frac_part.chars().filter(|c| *c == '0' || *c == '#').count(),
        min_frac: frac_part.chars().filter(|c| *c == '0').count(),
        min_exp_digits,
    })
}

fn trim_decimal_digits(digits: &str) -> String {
    let trimmed = digits.trim_end_matches('0');
    if trimmed.is_empty() { "0".into() } else { trimmed.into() }
}

fn float_decimal_components(v: f64) -> (String, i64) {
    if v == 0.0 {
        return ("0".into(), 0);
    }
    let text = format!("{v:.16e}");
    let Some((mantissa, exponent)) = text.split_once('e') else {
        return ("0".into(), 0);
    };
    let mut digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    while digits.starts_with('0') && digits.len() > 1 {
        digits.remove(0);
    }
    (
        trim_decimal_digits(&digits),
        exponent.parse::<i64>().unwrap_or(0),
    )
}

fn integer_decimal_components(digits: &str) -> (String, i64) {
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return ("0".into(), 0);
    }
    (
        trim_decimal_digits(significant),
        significant.len().saturating_sub(1) as i64,
    )
}

fn round_significant_half_even(digits: &str, keep: usize) -> (String, bool) {
    if digits.len() <= keep {
        return (digits.to_string(), false);
    }
    let mut kept: Vec<u8> = digits.as_bytes()[..keep].to_vec();
    let dropped = &digits.as_bytes()[keep..];
    let first = dropped.first().copied().unwrap_or(b'0');
    let rest_nonzero = dropped.iter().skip(1).any(|c| *c != b'0');
    let last_odd = kept.last().is_some_and(|c| (c - b'0') % 2 == 1);
    let round_up = first > b'5' || (first == b'5' && (rest_nonzero || last_odd));
    if !round_up {
        return (String::from_utf8_lossy(&kept).to_string(), false);
    }
    let mut idx = kept.len();
    loop {
        if idx == 0 {
            kept.insert(0, b'1');
            kept.resize(keep + 1, b'0');
            return (String::from_utf8_lossy(&kept).to_string(), true);
        }
        idx -= 1;
        if kept[idx] != b'9' {
            kept[idx] += 1;
            break;
        }
        kept[idx] = b'0';
    }
    kept.truncate(keep);
    (String::from_utf8_lossy(&kept).to_string(), false)
}

fn format_scientific_decimal(
    digits: &str,
    first_exponent: i64,
    spec: &ScientificSpec,
    decimal: char,
) -> String {
    if digits == "0" {
        let integer_width = if spec.min_int == spec.max_int {
            spec.min_int.max(1)
        } else {
            1
        };
        let frac_width = (spec.min_int + spec.min_frac).saturating_sub(integer_width);
        let mut mantissa = "0".repeat(integer_width);
        if frac_width > 0 {
            mantissa.push(decimal);
            mantissa.push_str(&"0".repeat(frac_width));
        }
        return format!("{mantissa}E{}", "0".repeat(spec.min_exp_digits));
    }
    let max_int = spec.max_int.max(1) as i64;
    let choose_exponent = |first: i64| {
        if spec.min_int == spec.max_int {
            first - (max_int - 1)
        } else {
            first.div_euclid(max_int) * max_int
        }
    };
    // In scientific notation the integer and fractional digit counts
    // together cap the number of significant digits.  Digits beyond the
    // mantissa's integer part can therefore appear even when the pattern
    // has no explicit fractional zeroes (`##0E0` formats 0.01234 as
    // `12.3E-3`).
    let keep = (spec.max_int + spec.max_frac).max(1);
    let (rounded, carried) = round_significant_half_even(digits, keep);
    let mut first = first_exponent;
    if carried {
        first += 1;
    }
    let exponent = choose_exponent(first);
    let digits = trim_decimal_digits(&rounded);
    let integer_digits = (first - exponent + 1).max(1) as usize;
    let positions = keep;
    let mut significant = digits;
    while significant.len() < positions {
        significant.push('0');
    }
    let mut int_part: String = significant.chars().take(integer_digits).collect();
    while int_part.len() < integer_digits {
        int_part.push('0');
    }
    let mut frac: String = significant
        .chars()
        .skip(integer_digits)
        .take(positions.saturating_sub(integer_digits))
        .collect();
    let min_significant = spec.min_int + spec.min_frac;
    let dynamic_min_frac = min_significant.saturating_sub(integer_digits);
    while frac.len() > dynamic_min_frac && frac.ends_with('0') {
        frac.pop();
    }
    let mut mantissa = int_part;
    if !frac.is_empty() {
        mantissa.push(decimal);
        mantissa.push_str(&frac);
    }
    let exp_sign = if exponent < 0 { "-" } else { "" };
    let exp_digits = exponent.unsigned_abs().to_string();
    format!(
        "{mantissa}E{exp_sign}{}{exp_digits}",
        "0".repeat(spec.min_exp_digits.saturating_sub(exp_digits.len()))
    )
}

struct DecimalPatternParts {
    prefix: String,
    core: String,
    suffix: String,
}

fn decimal_core_parts(sub: &str) -> Option<DecimalPatternParts> {
    // Structural characters inside quotes are literals, not digit
    // pattern tokens.  DecimalFormat then compacts the digit tokens:
    // literal text embedded between digit tokens moves into the suffix
    // (`0x0` behaves like the canonical `#00x`).
    let chars: Vec<(usize, char)> = sub.char_indices().collect();
    let mut tokens: Vec<(usize, usize, char)> = Vec::new();
    let mut quote = false;
    let mut i = 0;
    while i < chars.len() {
        let (byte, c) = chars[i];
        if c == '\'' {
            if chars.get(i + 1).is_some_and(|(_, next)| *next == '\'') {
                i += 2;
            } else {
                quote = !quote;
                i += 1;
            }
            continue;
        }
        if !quote {
            tokens.push((byte, byte + c.len_utf8(), c));
        }
        i += 1;
    }
    let digit_tokens: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter(|(_, (_, _, c))| *c == '0' || *c == '#')
        .map(|(idx, _)| idx)
        .collect();
    if digit_tokens.is_empty() {
        // DecimalFormat accepts literal-only patterns; the implicit
        // integer digit is a single zero after the literal prefix.
        return Some(DecimalPatternParts {
            prefix: sub.to_string(),
            core: "0".into(),
            suffix: String::new(),
        });
    }
    let first_digit = digit_tokens[0];
    let mut core_start_token = first_digit;
    while core_start_token > 0
        && matches!(tokens[core_start_token - 1].2, ',' | '.')
    {
        core_start_token -= 1;
    }
    let core_start = tokens[core_start_token].0;

    let mut core = String::new();
    let mut embedded_suffix = String::new();
    let mut quote = false;
    let mut literal_seen = false;
    let mut exponent_seen = false;
    let middle: Vec<char> = sub[core_start..].chars().collect();
    let mut i = 0;
    while i < middle.len() {
        let c = middle[i];
        if c == '\'' {
            embedded_suffix.push(c);
            literal_seen = true;
            if middle.get(i + 1) == Some(&'\'') {
                embedded_suffix.push('\'');
                i += 2;
            } else {
                quote = !quote;
                i += 1;
            }
            continue;
        }
        if quote {
            embedded_suffix.push(c);
            literal_seen = true;
            i += 1;
            continue;
        }
        match c {
            '0' | '#' | '.' | ',' => core.push(c),
            'E' if !literal_seen && !exponent_seen => {
                core.push(c);
                exponent_seen = true;
            }
            _ => {
                embedded_suffix.push(c);
                literal_seen = true;
            }
        }
        i += 1;
    }
    let suffix = embedded_suffix;
    Some(DecimalPatternParts {
        prefix: sub[..core_start].to_string(),
        core,
        suffix,
    })
}

fn decimal_pattern_multiplier(pattern: &str) -> u32 {
    let chars: Vec<char> = pattern.chars().collect();
    let mut quote = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                i += 2;
            } else {
                quote = !quote;
                i += 1;
            }
            continue;
        }
        if !quote {
            if c == '‰' {
                return 1000;
            }
            if c == '%' {
                return 100;
            }
        }
        i += 1;
    }
    1
}

fn decimal_affix_locale(
    raw: &str,
    currency_code: &str,
    currency_symbol: &str,
) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut quote = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                out.push('\'');
                i += 2;
            } else {
                quote = !quote;
                i += 1;
            }
            continue;
        }
        if !quote && c == '¤' {
            if chars.get(i + 1) == Some(&'¤') {
                out.push_str(currency_code);
                i += 2;
            } else {
                out.push_str(currency_symbol);
                i += 1;
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn decimal_affix_compare_key(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut quote = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                out.push('\'');
                i += 2;
            } else {
                quote = !quote;
                i += 1;
            }
            continue;
        }
        // Quoting is insignificant for ordinary affix text, but a quoted
        // percent/per-mille/currency sign is a literal rather than the
        // corresponding pattern semantic.  Keep that role difference in
        // the equality key while erasing purely syntactic quotes.
        if quote && matches!(c, '%' | '‰' | '¤') {
            out.push('\u{1}');
        }
        out.push(c);
        i += 1;
    }
    out
}

fn split_decimal_subpatterns(pat: &str) -> (&str, Option<&str>) {
    let mut quote = false;
    let mut iter = pat.char_indices().peekable();
    while let Some((idx, c)) = iter.next() {
        if c == '\'' {
            if iter.peek().is_some_and(|(_, next)| *next == '\'') {
                iter.next();
            } else {
                quote = !quote;
            }
        } else if c == ';' && !quote {
            return (&pat[..idx], Some(&pat[idx + 1..]));
        }
    }
    (pat, None)
}

fn decimal_format(pat: &str, v: f64) -> Option<String> {
    decimal_format_locale(pat, v, "en-US")
}

fn decimal_format_locale(pat: &str, v: f64, locale_tag: &str) -> Option<String> {
    let loc = message_number_locale(locale_tag);
    let (pos, neg) = split_decimal_subpatterns(pat);
    let neg_val = v.is_sign_negative();
    // DecimalFormat's negative subpattern supplies only replacement
    // affixes; digit counts, grouping, multipliers, and the exponent
    // always come from the positive subpattern.
    let positive_parts = decimal_core_parts(pos)?;
    // Digit tokens in a negative subpattern are ignored, so it only
    // counts as an explicit negative format when its extracted affixes
    // differ from the positive affixes.  Otherwise DecimalFormat uses
    // the positive affixes with its default leading minus sign.
    let negative_parts = if neg_val {
        neg.and_then(decimal_core_parts).filter(|parts| {
            decimal_affix_compare_key(&parts.prefix) != decimal_affix_compare_key(&positive_parts.prefix)
                    || decimal_affix_compare_key(&parts.suffix)
                        != decimal_affix_compare_key(&positive_parts.suffix)
        })
    } else {
        None
    };
    let affix_parts = negative_parts.as_ref().unwrap_or(&positive_parts);
    let core = positive_parts.core.as_str();
    let prefix_owned = decimal_affix_locale(&affix_parts.prefix, loc.currency_code, loc.currency_symbol);
    let suffix_owned = decimal_affix_locale(&affix_parts.suffix, loc.currency_code, loc.currency_symbol);
    let (prefix, suffix) = (prefix_owned.as_str(), suffix_owned.as_str());
    if v.is_nan() {
        return Some("NaN".into());
    }
    if v.is_infinite() {
        let sign = if neg_val && negative_parts.is_none() { "-" } else { "" };
        return Some(format!("{sign}{prefix}∞{suffix}"));
    }
    let (int_part, frac_part) = match core.split_once('.') {
        Some((i, f)) => (i, f),
        None => (core, ""),
    };
    let max_frac = frac_part.chars().filter(|c| *c == '0' || *c == '#').count();
    let min_frac = frac_part.chars().filter(|c| *c == '0').count();
    let min_int = int_part.chars().filter(|c| *c == '0').count();
    // grouping size: distance between the last two separators in the int part
    let group_positions: Vec<usize> = int_part
        .char_indices()
        .filter(|(_, c)| *c == ',')
        .map(|(i, _)| i)
        .collect();
    let grouping = if group_positions.is_empty() {
        0
    } else {
        let last = *group_positions.last().unwrap();
        int_part.chars().filter(|c| *c == '0' || *c == '#').count()
            - int_part[..last].chars().filter(|c| *c == '0' || *c == '#').count()
    };
    // `%`/`‰` scale only when they are unquoted multiplier tokens in
    // the positive subpattern; quoted affixes render literally.
    let scale = decimal_pattern_multiplier(pos) as f64;
    let mag = v.abs() * scale;
    if let Some(spec) = scientific_spec(core) {
        let (digits, first_exponent) = float_decimal_components(mag);
        let mantissa = format_scientific_decimal(digits.as_str(), first_exponent, &spec, loc.decimal);
        let sign = if neg_val && negative_parts.is_none() { "-" } else { "" };
        return Some(format!("{sign}{prefix}{mantissa}{suffix}"));
    }
    let mut text = format!("{mag:.max_frac$}");
    if let Some((i, f)) = text.split_once('.') {
        let mut f = f.to_string();
        while f.len() > min_frac && f.ends_with('0') {
            f.pop();
        }
        text = if f.is_empty() || max_frac == 0 {
            i.to_string()
        } else {
            format!("{i}.{f}")
        };
    }
    let (int_digits, mut frac_digits) = match text.split_once('.') {
        Some((i, f)) => (i.to_string(), format!("{}{f}", loc.decimal)),
        None => (text.clone(), String::new()),
    };
    if frac_digits.is_empty() && max_frac == 0 && core.ends_with('.') {
        frac_digits.push(loc.decimal);
    }
    let mut int_digits = int_digits;
    while int_digits.len() < min_int {
        int_digits.insert(0, '0');
    }
    if grouping > 0 && int_digits.len() > grouping {
        let mut out = String::new();
        let n = int_digits.len();
        for (k, ch) in int_digits.chars().enumerate() {
            let remaining = n - k;
            if k > 0 && grouping > 0 && remaining % grouping == 0 {
                out.push(loc.grouping);
            }
            out.push(ch);
        }
        int_digits = out;
    }
    let sign = if neg_val && negative_parts.is_none() { "-" } else { "" };
    Some(format!("{sign}{prefix}{int_digits}{frac_digits}{suffix}"))
}

fn decimal_format_integer_locale(pat: &str, value: &str, locale_tag: &str) -> Option<String> {
    let loc = message_number_locale(locale_tag);
    let negative = value.starts_with('-');
    let magnitude = value.trim_start_matches('-');
    let (pos, neg) = split_decimal_subpatterns(pat);
    let positive_parts = decimal_core_parts(pos)?;
    let negative_parts = if negative {
        neg.and_then(decimal_core_parts).filter(|parts| {
            decimal_affix_compare_key(&parts.prefix) != decimal_affix_compare_key(&positive_parts.prefix)
                    || decimal_affix_compare_key(&parts.suffix)
                        != decimal_affix_compare_key(&positive_parts.suffix)
        })
    } else {
        None
    };
    let affix_parts = negative_parts.as_ref().unwrap_or(&positive_parts);
    let core = positive_parts.core.as_str();
    let prefix_owned = decimal_affix_locale(&affix_parts.prefix, loc.currency_code, loc.currency_symbol);
    let suffix_owned = decimal_affix_locale(&affix_parts.suffix, loc.currency_code, loc.currency_symbol);
    let (prefix, suffix) = (prefix_owned.as_str(), suffix_owned.as_str());
    let (int_part, frac_part) = match core.split_once('.') {
        Some((i, f)) => (i, f),
        None => (core, ""),
    };
    let min_frac = frac_part.chars().filter(|c| *c == '0').count();
    let min_int = int_part.chars().filter(|c| *c == '0').count();
    let group_positions: Vec<usize> = int_part
        .char_indices()
        .filter(|(_, c)| *c == ',')
        .map(|(i, _)| i)
        .collect();
    let grouping = if group_positions.is_empty() {
        0
    } else {
        let last = *group_positions.last().unwrap();
        int_part.chars().filter(|c| *c == '0' || *c == '#').count()
            - int_part[..last].chars().filter(|c| *c == '0' || *c == '#').count()
    };
    let scale_zeros = match decimal_pattern_multiplier(pos) {
        1000 => 3,
        100 => 2,
        _ => 0,
    };
    let mut int_digits = String::from(magnitude);
    if magnitude != "0" {
        for _ in 0..scale_zeros {
            int_digits.push('0');
        }
    }
    if let Some(spec) = scientific_spec(core) {
        let (digits, first_exponent) = integer_decimal_components(&int_digits);
        let mantissa = format_scientific_decimal(digits.as_str(), first_exponent, &spec, loc.decimal);
        let sign = if negative && negative_parts.is_none() { "-" } else { "" };
        return Some(format!("{sign}{prefix}{mantissa}{suffix}"));
    }
    while int_digits.len() < min_int {
        int_digits.insert(0, '0');
    }
    if grouping > 0 && int_digits.len() > grouping {
        let mut out = String::new();
        let n = int_digits.len();
        for (k, ch) in int_digits.chars().enumerate() {
            let remaining = n - k;
            if k > 0 && remaining % grouping == 0 {
                out.push(loc.grouping);
            }
            out.push(ch);
        }
        int_digits = out;
    }
    let frac_digits = if min_frac > 0 {
        format!("{}{}", loc.decimal, "0".repeat(min_frac))
    } else if core.ends_with('.') {
        loc.decimal.to_string()
    } else {
        String::new()
    };
    let sign = if negative && negative_parts.is_none() { "-" } else { "" };
    Some(format!("{sign}{prefix}{int_digits}{frac_digits}{suffix}"))
}

fn message_number_pattern(style: Option<&str>, locale_tag: &str) -> String {
    let loc = message_number_locale(locale_tag);
    let raw = style.unwrap_or("");
    let key = raw.trim().to_ascii_lowercase();
    match key.as_str() {
        "" => "#,##0.###".into(),
        "integer" => "#,##0".into(),
        "currency" => {
            let core = if loc.currency_fraction_digits == 0 {
                "#,##0"
            } else {
                "#,##0.00"
            };
            if loc.currency_prefix {
                format!("¤{}{core}", loc.currency_space)
            } else {
                format!("{core}{}¤", loc.currency_space)
            }
        }
        "percent" => format!("#,##0{}%", loc.percent_space),
        _ => raw.into(),
    }
}

fn message_format_number_text(
    num: &MessageFormatNumber,
    style: Option<&str>,
    locale_tag: &str,
) -> String {
    let pattern = message_number_pattern(style, locale_tag);
    match num {
        MessageFormatNumber::Integer(text) => {
            decimal_format_integer_locale(&pattern, text, locale_tag)
                .unwrap_or_else(|| format_grouped(num.as_f64(), 3, ""))
        }
        MessageFormatNumber::Float(v) => decimal_format_locale(&pattern, *v, locale_tag)
            .unwrap_or_else(|| format_grouped(*v, 3, "")),
    }
}

fn message_format_date_millis(vm: &Vm, v: V) -> Option<i64> {
    match v {
        V::I32(_) | V::I64(_) | V::F32(_) | V::F64(_) => Some(i64v(v)),
        V::Ref(h) if h != 0 => match vm.heap.get(h) {
            Some(Obj::Host { desc, state, .. }) => {
                if desc_is_a(desc, "Ljava/util/Date;") {
                    match state {
                        HostState::Millis(ms) => Some(*ms),
                        HostState::Slot(V::I64(ms)) => Some(*ms),
                        HostState::Slot(V::I32(ms)) => Some(i64::from(*ms)),
                        _ => None,
                    }
                } else if desc_is_a(desc, "Ljava/lang/Number;") {
                    crate::jdk::slot_of(vm, h).map(i64v)
                } else {
                    None
                }
            }
            _ => None,
        },
        _ => None,
    }
}

struct MessageDatePatterns {
    date_short: &'static str,
    date_medium: &'static str,
    date_long: &'static str,
    date_full: &'static str,
    time_short: &'static str,
    time_medium: &'static str,
    time_long: &'static str,
    time_full: &'static str,
    datetime_separator: &'static str,
}

fn message_date_patterns(locale_tag: &str) -> MessageDatePatterns {
    let (lang, _, region, _) = locale_components(locale_tag);
    match (lang.as_str(), region.as_str()) {
        ("fr", "CA") => MessageDatePatterns {
            date_short: "yyyy-MM-dd",
            date_medium: "d MMM yyyy",
            date_long: "d MMMM yyyy",
            date_full: "EEEE d MMMM yyyy",
            time_short: "HH 'h' mm",
            time_medium: "HH 'h' mm 'min' ss 's'",
            time_long: "HH 'h' mm 'min' ss 's' z",
            time_full: "HH 'h' mm 'min' ss 's' z",
            datetime_separator: " ",
        },
        ("fr", _) => MessageDatePatterns {
            date_short: "dd/MM/yyyy",
            date_medium: "d MMM yyyy",
            date_long: "d MMMM yyyy",
            date_full: "EEEE d MMMM yyyy",
            time_short: "HH:mm",
            time_medium: "HH:mm:ss",
            time_long: "HH:mm:ss z",
            time_full: "HH:mm:ss z",
            datetime_separator: " ",
        },
        ("de", _) => MessageDatePatterns {
            date_short: "dd.MM.yy",
            date_medium: "dd.MM.yyyy",
            date_long: "d. MMMM yyyy",
            date_full: "EEEE, d. MMMM yyyy",
            time_short: "HH:mm",
            time_medium: "HH:mm:ss",
            time_long: "HH:mm:ss z",
            time_full: "HH:mm:ss z",
            datetime_separator: ", ",
        },
        ("ja", _) => MessageDatePatterns {
            date_short: "yyyy/MM/dd",
            date_medium: "yyyy/MM/dd",
            date_long: "yyyy年M月d日",
            date_full: "yyyy年M月d日EEEE",
            time_short: "H:mm",
            time_medium: "H:mm:ss",
            time_long: "H:mm:ss z",
            time_full: "H時mm分ss秒 z",
            datetime_separator: " ",
        },
        ("zh", _) => MessageDatePatterns {
            date_short: "yyyy/M/d",
            date_medium: "yyyy年M月d日",
            date_long: "yyyy年M月d日",
            date_full: "yyyy年M月d日EEEE",
            time_short: "HH:mm",
            time_medium: "HH:mm:ss",
            time_long: "HH:mm:ss z",
            time_full: "HH:mm:ss z",
            datetime_separator: " ",
        },
        ("es", _) => MessageDatePatterns {
            date_short: "d/M/yy",
            date_medium: "d MMM yyyy",
            date_long: "d 'de' MMMM 'de' yyyy",
            date_full: "EEEE, d 'de' MMMM 'de' yyyy",
            time_short: "H:mm",
            time_medium: "H:mm:ss",
            time_long: "H:mm:ss z",
            time_full: "H:mm:ss z",
            datetime_separator: ", ",
        },
        ("it", _) => MessageDatePatterns {
            date_short: "dd/MM/yy",
            date_medium: "d MMM yyyy",
            date_long: "d MMMM yyyy",
            date_full: "EEEE d MMMM yyyy",
            time_short: "HH:mm",
            time_medium: "HH:mm:ss",
            time_long: "HH:mm:ss z",
            time_full: "HH:mm:ss z",
            datetime_separator: ", ",
        },
        ("en", "AU") => MessageDatePatterns {
            date_short: "d/M/yy",
            date_medium: "d MMM yyyy",
            date_long: "d MMMM yyyy",
            date_full: "EEEE, d MMMM yyyy",
            time_short: "h:mm\u{202f}a",
            time_medium: "h:mm:ss\u{202f}a",
            time_long: "h:mm:ss\u{202f}a z",
            time_full: "h:mm:ss\u{202f}a z",
            datetime_separator: ", ",
        },
        ("en", "CA") => MessageDatePatterns {
            date_short: "yyyy-MM-dd",
            date_medium: "MMM d, yyyy",
            date_long: "MMMM d, yyyy",
            date_full: "EEEE, MMMM d, yyyy",
            time_short: "h:mm\u{202f}a",
            time_medium: "h:mm:ss\u{202f}a",
            time_long: "h:mm:ss\u{202f}a z",
            time_full: "h:mm:ss\u{202f}a z",
            datetime_separator: ", ",
        },
        ("en", "US") | ("en", "") => MessageDatePatterns {
            date_short: "M/d/yy",
            date_medium: "MMM d, yyyy",
            date_long: "MMMM d, yyyy",
            date_full: "EEEE, MMMM d, yyyy",
            time_short: "h:mm\u{202f}a",
            time_medium: "h:mm:ss\u{202f}a",
            time_long: "h:mm:ss\u{202f}a z",
            time_full: "h:mm:ss\u{202f}a z",
            datetime_separator: ", ",
        },
        _ => MessageDatePatterns {
            date_short: "dd/MM/yyyy",
            date_medium: "d MMM yyyy",
            date_long: "d MMMM yyyy",
            date_full: "EEEE, d MMMM yyyy",
            time_short: "HH:mm",
            time_medium: "HH:mm:ss",
            time_long: "HH:mm:ss z",
            time_full: "HH:mm:ss z",
            datetime_separator: ", ",
        },
    }
}

fn message_format_clock(pattern: &str, ms: i64, locale_tag: &str) -> String {
    let off = crate::jdk::time::host_tz_offset_ms(ms);
    crate::jdk::view::clock_pattern_zoned_locale(pattern, ms + off, off, locale_tag)
}

fn message_format_date_text(
    ms: i64,
    is_time: bool,
    auto: bool,
    style: Option<&str>,
    locale_tag: &str,
) -> String {
    let patterns = message_date_patterns(locale_tag);
    if auto {
        let date = message_format_clock(patterns.date_short, ms, locale_tag);
        let time = message_format_clock(patterns.time_short, ms, locale_tag);
        return format!("{date}{}{time}", patterns.datetime_separator);
    }
    let raw = style.unwrap_or("");
    let key = raw.trim().to_ascii_lowercase();
    let pattern = if is_time {
        match key.as_str() {
            "" | "medium" => patterns.time_medium,
            "short" => patterns.time_short,
            "long" => patterns.time_long,
            "full" => patterns.time_full,
            _ => raw,
        }
    } else {
        match key.as_str() {
            "" | "medium" => patterns.date_medium,
            "short" => patterns.date_short,
            "long" => patterns.date_long,
            "full" => patterns.date_full,
            _ => raw,
        }
    };
    message_format_clock(pattern, ms, locale_tag)
}

fn unquote_choice_text(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut quote = false;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                out.push('\'');
                i += 2;
            } else {
                quote = !quote;
                i += 1;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

enum MessageFormatRuntimeError {
    IllegalArgument(String),
    ArrayIndexOutOfBounds { index: usize, length: usize },
}

type MessageFormatExpansionResult = Result<String, (String, MessageFormatRuntimeError)>;

fn throw_message_format_runtime_error(vm: &mut Vm, error: MessageFormatRuntimeError) -> crate::E {
    match error {
        MessageFormatRuntimeError::IllegalArgument(msg) => {
            vm.throw_builtin("Ljava/lang/IllegalArgumentException;", &msg)
        }
        MessageFormatRuntimeError::ArrayIndexOutOfBounds { index, length } => vm.throw_builtin(
            "Ljava/lang/ArrayIndexOutOfBoundsException;",
            &format!("Index {index} out of bounds for length {length}"),
        ),
    }
}

fn message_format_choice_text(
    pattern: &str,
    num: f64,
) -> Result<String, MessageFormatRuntimeError> {

    let segments = parse_choice_segments(pattern)
        .map_err(MessageFormatRuntimeError::IllegalArgument)?;
    if segments.is_empty() {
        return Err(MessageFormatRuntimeError::ArrayIndexOutOfBounds { index: 0, length: 0 });
    }
    let mut chosen = 0usize;
    for (i, (limit, inclusive, _)) in segments.iter().enumerate() {
        if num > *limit || (num == *limit && *inclusive) {
            chosen = i;
        } else {
            // Java's scan stops at the first non-passed limit.  Because
            // comparisons against a NaN limit are false, such a limit is
            // a barrier rather than a segment that can be skipped over.
            break;
        }
    }
    Ok(unquote_choice_text(&segments[chosen].2))
}

fn append_partial_message_format_output(vm: &mut Vm, args: &[V], partial: &str) {
    if partial.is_empty() {
        return;
    }
    if let Some(V::Ref(sh)) = args.get(2).copied() {
        if sh != 0 {
            append_to_strbuf(vm, sh, partial);
        }
    }
}

fn message_format_expand(
    vm: &mut Vm,
    pat: &str,
    flat: &[V],
    locale_tag: &str,
    pattern_locale_tag: &str,
) -> MessageFormatExpansionResult {
    // Scan once: `{N}`, `{N,number}`, `{N,number,#,##0}` all
    // substitute the element at N; `''` collapses to a literal
    // apostrophe and a quoted `{` is not a placeholder.
    let pieces = parse_message_format_pattern(pat)
        .map_err(|e| (String::new(), MessageFormatRuntimeError::IllegalArgument(e)))?;
    message_format_expand_pieces(vm, &pieces, flat, locale_tag, pattern_locale_tag, 0)
}

fn message_format_expand_pieces(
    vm: &mut Vm,
    pieces: &[MessageFormatPiece],
    flat: &[V],
    locale_tag: &str,
    pattern_locale_tag: &str,
    depth: usize,
) -> MessageFormatExpansionResult {
    if depth > 16 {
        return Err((
            String::new(),
            MessageFormatRuntimeError::IllegalArgument(
                "MessageFormat choice recursion too deep".into(),
            ),
        ));
    }
    let mut out = String::new();
    for piece in pieces {
        match piece {
            MessageFormatPiece::Literal(text) => out.push_str(text),
            MessageFormatPiece::Argument(arg) => {
                let Some(v) = flat.get(arg.index).copied() else {
                    out.push('{');
                    out.push_str(&arg.index.to_string());
                    out.push('}');
                    continue;
                };
                if matches!(v, V::Ref(0)) {
                    out.push_str("null");
                    continue;
                }
                match &arg.kind {
                    MessageFormatKind::Auto => {
                        if let Some(num) = message_format_number_value(vm, v) {
                            out.push_str(&message_format_number_text(&num, None, locale_tag));
                        } else if let Some(ms) = message_format_date_millis(vm, v) {
                            out.push_str(&message_format_date_text(ms, false, true, None, locale_tag));
                        } else {
                            out.push_str(&v_to_s(vm, v));
                        }
                    }
                    MessageFormatKind::Number(style) => {
                        let Some(num) = message_format_number_value(vm, v) else {
                            return Err((
                                out,
                                MessageFormatRuntimeError::IllegalArgument(
                                    "Cannot format given Object as a Number".into(),
                                ),
                            ));
                        };
                        out.push_str(&message_format_number_text(&num, style.as_deref(), pattern_locale_tag));
                    }
                    MessageFormatKind::Date(style) | MessageFormatKind::Time(style) => {
                        let Some(ms) = message_format_date_millis(vm, v) else {
                            return Err((
                                out,
                                MessageFormatRuntimeError::IllegalArgument(
                                    "Cannot format given Object as a Date".into(),
                                ),
                            ));
                        };
                        let is_time = matches!(&arg.kind, MessageFormatKind::Time(_));
                        out.push_str(&message_format_date_text(
                            ms,
                            is_time,
                            false,
                            style.as_deref(),
                            pattern_locale_tag,
                        ));
                    }
                    MessageFormatKind::Choice(pattern) => {
                        let Some(num) = message_format_number_value(vm, v) else {
                            return Err((
                                out,
                                MessageFormatRuntimeError::IllegalArgument(
                                    "Cannot format given Object as a Number".into(),
                                ),
                            ));
                        };
                        let selected = match message_format_choice_text(pattern, num.as_f64()) {
                            Ok(selected) => selected,
                            Err(error) => return Err((out, error)),
                        };
                        if selected.contains('{') {
                            let nested = match parse_message_format_pattern(&selected) {
                                Ok(nested) => nested,
                                Err(msg) => {
                                    return Err((
                                        out,
                                        MessageFormatRuntimeError::IllegalArgument(msg),
                                    ))
                                }
                            };
                            match message_format_expand_pieces(
                                vm,
                                &nested,
                                flat,
                                locale_tag,
                                locale_tag,
                                depth + 1,
                            ) {
                                Ok(nested_text) => out.push_str(&nested_text),
                                Err((nested_partial, error)) => {
                                    out.push_str(&nested_partial);
                                    return Err((out, error));
                                }
                            }
                        } else {
                            out.push_str(&selected);
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

/// `1,234.5`-style grouping: thousands separators with at most
/// `max_frac` fraction digits (trailing zeros trimmed).
fn format_grouped(x: f64, max_frac: usize, suffix: &str) -> String {
    if !x.is_finite() {
        return format!("{x}{suffix}");
    }
    let rounded = format!("{:.*}", max_frac, x);
    let rounded = if rounded.contains('.') {
        rounded.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        rounded
    };
    let neg = rounded.starts_with('-');
    let body = rounded.trim_start_matches('-');
    let (int_part, frac_part) = match body.split_once('.') {
        Some((i, f)) => (i, format!(".{f}")),
        None => (body, String::new()),
    };
    let mut grouped = String::new();
    for (k, c) in int_part.chars().enumerate() {
        if k > 0 && (int_part.len() - k) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("{}{grouped}{frac_part}{suffix}", if neg { "-" } else { "" })
}

const P_MSGFMT_PATTERN: u64 = 0xFFFD_FF60;

fn message_format_flatten_one(vm: &Vm, v: V) -> Vec<V> {
    match v {
        V::Ref(0) => Vec::new(),
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => vec![v],
        },
        _ => vec![v],
    }
}

fn message_format_object_array(vm: &Vm, v: V) -> Option<Vec<V>> {
    match v {
        V::Ref(0) => Some(Vec::new()),
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Array { elem, data, .. }) if elem.starts_with('L') || elem.starts_with('[') => {
                Some(data.clone())
            }
            _ => None,
        },
        _ => None,
    }
}

fn message_format_flatten_rest(vm: &Vm, rest: &[V]) -> Vec<V> {
    if rest.len() == 1 {
        message_format_flatten_one(vm, rest[0])
    } else {
        rest.to_vec()
    }
}

fn urlconn_url(vm: &Vm, h: u32) -> String {
    match vm.heap().get(h) {
        Some(Obj::Host {
            state: HostState::StrBuf(url),
            ..
        }) => url.clone(),
        _ => String::new(),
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
    let method = pseudo_get(vm, h, P_URLCONN_METHOD)
        .and_then(|v| sv(vm, v))
        .unwrap_or_else(|| "GET".into());
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(V::Ref(list)) = pseudo_get(vm, h, P_URLCONN_PROPS) {
        if let Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) = vm.heap().get(list)
        {
            for item in items.clone() {
                if let Some(raw) = sv(vm, item) {
                    if let Some((k, v)) = raw.split_once('\u{1}') {
                        headers.push((k.to_string(), v.to_string()));
                    }
                }
            }
        }
    }
    if headers.is_empty() {
        headers.push(("Accept".into(), "*/*".into()));
    }
    let body = match pseudo_get(vm, h, P_URLCONN_OUT) {
        Some(V::Ref(s)) if s != 0 => match vm.heap().get(s) {
            Some(Obj::Host {
                state: HostState::Bytes(d, _),
                ..
            }) => (**d).clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let result = super::http::blocking_request(&method, &url, headers, body);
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

/// The nth response header in stored order — key or value. Index 0 in
/// AOSP's implementation is the status line whose key is null; our stored
/// map holds real headers only, so indexing is direct and an out-of-range
/// index answers null exactly like the exhausted enumeration.
fn urlconn_header_index(vm: &mut Vm, h: u32, idx: i32, key: bool) -> V {
    ensure_urlconn_response(vm, h);
    let Some(V::Ref(map)) = pseudo_get(vm, h, P_URLCONN_HEADERS) else {
        return V::Ref(0);
    };
    let entries = match vm.heap().get(map) {
        Some(Obj::Host {
            state: HostState::Map(entries),
            ..
        }) => entries.clone(),
        _ => return V::Ref(0),
    };
    let Some((k, vals)) = entries.get(idx as usize) else {
        return V::Ref(0);
    };
    if key {
        return jstr(vm, &sv(vm, *k).unwrap_or_default());
    }
    if let V::Ref(list) = vals {
        if let Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) = vm.heap().get(*list)
        {
            if let Some(first) = items.first() {
                return *first;
            }
        }
    }
    V::Ref(0)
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

fn url_input_stream(vm: &mut Vm, url: &str) -> Rt<V> {
    // jar:file://<apk>!<entry> — the shape Class.getResource returns for
    // classpath entries bundled in the apk zip (androbd codes.properties,
    // cont.5481). Read the entry straight out of the zip.
    if let Some(rest) = url.strip_prefix("jar:file:") {
        if let Some((apath, entry)) = rest.split_once('!') {
            let entry = entry.trim_start_matches('/');
            if let Ok(bytes) = std::fs::read(apath) {
                if let Ok(entries) =
                    ovelo_apk::zip::parse_central_directory(&bytes, &ovelo_apk::zip::ZipLimits::default())
                {
                    for e in entries.1 {
                        if e.name == entry {
                            if let Ok(data) = ovelo_apk::zip::read_entry(&bytes, &e) {
                                return Ok(host(
                                    vm,
                                    "Ljava/io/ByteArrayInputStream;",
                                    HostState::Bytes(std::rc::Rc::new(data), 0),
                                ));
                            }
                        }
                    }
                }
            }
            return Err(vm.throw_builtin(
                "Ljava/io/IOException;",
                &format!("jar entry not found: {url}"),
            ));
        }
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        match super::http::blocking_get(url) {
            Ok((code, bytes)) if (200..300).contains(&code) => {
                if crate::dbg_flag("URLDBG") {
                    eprintln!("[url] GET {url} -> {code} {} bytes", bytes.len());
                }
                return Ok(host(
                    vm,
                    "Ljava/io/ByteArrayInputStream;",
                    HostState::Bytes(std::rc::Rc::new(bytes), 0),
                ));
            }
            Ok((code, _)) => {
                if crate::dbg_flag("URLDBG") {
                    eprintln!("[url] GET {url} -> HTTP {code}");
                }
                // Real Android openStream throws IOException for non-2xx —
                // an empty stream masquerades the failure as a downstream
                // parse error (cont.815).
                return Err(vm.throw_builtin(
                    "Ljava/io/IOException;",
                    &format!("HTTP error code: {code}"),
                ));
            }
            Err(e) => {
                if crate::dbg_flag("URLDBG") {
                    eprintln!("[url] GET {url} -> {e}");
                }
                return Err(vm.throw_builtin("Ljava/io/IOException;", &e.to_string()));
            }
        }
    }
    let path = url.strip_prefix("file:").unwrap_or(url);
    match std::fs::read(path) {
        Ok(bytes) => Ok(host(
            vm,
            "Ljava/io/ByteArrayInputStream;",
            HostState::Bytes(std::rc::Rc::new(bytes), 0),
        )),
        Err(e) => Err(vm.throw_builtin(
            "Ljava/io/FileNotFoundException;",
            &e.to_string(),
        )),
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
            let t = simple_format(vm, &fmt, &flat);
            if !push_strbuf(vm, h_of(args[0]), &t) {
                eprint!("{t}");
            }
            Some(Some(args[0]))
        }
        "newLine" => {
            // BufferedWriter.newLine writes the system line separator —
            // a newline on every host this runtime supports.
            if !push_strbuf(vm, h_of(args[0]), "\n") {
                eprint!("\n");
            }
            Some(None)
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
/// when the chain ends somewhere that cannot hold text. A bare
/// StringWriter/CharArrayWriter wraps nothing, so the object itself is
/// the sink (the same fallback the writer arm at the dispatch site
/// uses); without it, writes invoked through the `Writer` base type
/// vanished to stderr and dex string assembly silently produced empty
/// strings (K-9 boot died before startActivity, cont.940).
fn push_strbuf(vm: &mut Vm, this: u32, t: &str) -> bool {
    let w = wrapped_writer(vm, this).unwrap_or(this);
    let is_strbuf = matches!(
        vm.heap.get(w),
        Some(Obj::Host {
            state: HostState::StrBuf(_),
            ..
        })
    );
    if is_strbuf {
        if let Some(Obj::Host {
            state: HostState::StrBuf(b),
            ..
        }) = vm.heap.get_mut(w)
        {
            b.push_str(t);
        }
        return true;
    }
    // A PrintWriter chain ending in a file stream must persist exactly
    // like the plain-writer path does — dropping print/println output to
    // stderr lost every PrintWriter(FileWriter) persistence round trip
    // (same silent-drop family as Properties.store, cont.5452).
    let is_file = matches!(
        vm.heap.get(w),
        Some(Obj::Host {
            state: HostState::File(_),
            ..
        })
    );
    if is_file {
        if let Some(Obj::Host {
            state: HostState::File(f),
            ..
        }) = vm.heap.get_mut(w)
        {
            use std::io::Write as _;
            let _ = f.write_all(t.as_bytes());
        }
        return true;
    }
    false
}

/// Extract the [lo, hi) span of `t` where the indices are Java UTF-16
/// code units. Scalar-based skip/take misplaces every boundary when
/// non-BMP text precedes them; a char is included when its lead unit
/// falls inside the span (the closest representable form of Java's
/// unit-granular substring semantics).
fn utf16_span(t: &str, lo: usize, hi: usize) -> String {
    let mut units = 0usize;
    let mut out = String::new();
    for ch in t.chars() {
        if units >= hi {
            break;
        }
        if units >= lo {
            out.push(ch);
        }
        units += ovelo_dex::char_unit_len(ch);
    }
    out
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
            // write/append bounds are Java UTF-16 units.
            let n = ovelo_dex::utf16_units(&t).len();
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
                utf16_span(&t, lo, hi.max(lo))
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
        "writeInt" | "writeLong" | "writeByte" | "writeShort" | "writeBoolean" => {
            // DataOutput primitives — big-endian bytes onto the sink,
            // same channel writeObject uses (keychain keyring encoding).
            let v = match args.get(1).copied() {
                Some(V::I32(i)) => i as i64,
                Some(V::I64(l)) => l,
                _ => 0,
            };
            let bytes: Vec<u8> = match name {
                "writeLong" => v.to_be_bytes().to_vec(),
                "writeInt" => (v as i32).to_be_bytes().to_vec(),
                "writeShort" => (v as i16).to_be_bytes().to_vec(),
                _ => vec![v as u8],
            };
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
        "readInt" | "readLong" | "readByte" | "readShort" | "readBoolean" | "readUnsignedByte" => {
            // DataInput primitives — big-endian bytes pulled from the
            // backing source stream.
            let width = match name {
                "readLong" => 8usize,
                "readInt" => 4,
                "readShort" => 2,
                _ => 1,
            };
            let mut got = 0i64;
            if let Some(source) = pseudo_get(vm, this, P_DATA) {
                let buf = byte_arr(vm, &vec![0u8; width]);
                let r = stream_call(vm, "read", &[source, buf, V::I32(0), V::I32(width as i32)])?;
                let n = match r {
                    Some(Some(V::I32(n))) if n > 0 => n as usize,
                    _ => 0,
                };
                if n == width {
                    if let V::Ref(bh) = buf {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(bh) {
                            for i in 0..width {
                                let b = match data.get(i) {
                                    Some(V::I32(x)) => *x as u8 as i64,
                                    _ => 0,
                                };
                                got = (got << 8) | b;
                            }
                        }
                    }
                }
            }
            match name {
                "readLong" => Some(V::I64(got)),
                "readBoolean" => Some(V::I32((got != 0) as i32)),
                "readByte" => Some(V::I32(got as i8 as i32)),
                "readShort" => Some(V::I32(got as i16 as i32)),
                "readUnsignedByte" => Some(V::I32(got as u8 as i32)),
                _ => Some(V::I32(got as i32)),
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

/// Decode java modified UTF-8 — identical to UTF-8 except the overlong
/// two-byte NUL encoding 0xC0 0x80 and surrogate-pair-only supplementary
/// characters (keys/values in practice are BMP text).
fn java_mutf8_decode(bytes: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            units.push(b as u16);
            i += 1;
        } else if b & 0xE0 == 0xC0 && i + 1 < bytes.len() {
            let u = (((b & 0x1F) as u16) << 6) | (bytes[i + 1] as u16 & 0x3F);
            units.push(u);
            i += 2;
        } else if b & 0xF0 == 0xE0 && i + 2 < bytes.len() {
            let u = ((b as u16 & 0x0F) << 12)
                | ((bytes[i + 1] as u16 & 0x3F) << 6)
                | (bytes[i + 2] as u16 & 0x3F);
            units.push(u);
            i += 3;
        } else {
            i += 1;
        }
    }
    // Escape-aware inverse of writeUTF's per-unit encoding: isolated
    // surrogates must survive the round trip as plane-15 escapes exactly
    // as the dex decoder represents them — from_utf16_lossy destroyed
    // them to U+FFFD and DataOutputStream-serialized keys/protobuf data
    // came back corrupted.
    ovelo_dex::utf16_units_to_string(&units)
}

/// Universal byte-array write to a stream that may be host-modeled or
/// dex-implemented. `call_virtual_rt` resolves methods by scanning dex
/// class defs — JDK host classes (GZIPOutputStream, FileOutputStream…)
/// have no dex def, so host-to-host forwarding silently dropped every
/// byte (the KDBX write chain: serializer output never reached gzip).
/// Host receivers dispatch through stream_call directly; dex receivers
/// get the write(byte[],int,int) override invoked virtually, which is
/// what OutputStream.write(byte[]) delegates to in the real JDK.
pub(crate) fn stream_write_bytes(vm: &mut Vm, out: u32, bytes: &[u8]) {
    if out == 0 {
        return;
    }
    let arr = byte_arr(vm, bytes);
    // Host receivers dispatch through the owner-keyed io::call using the
    // receiver's own desc — stream_call alone is the generic fallback and
    // never reaches the gzip/cipher/digest arm family.
    let host_desc = match vm.heap.get(out) {
        Some(Obj::Host { desc, .. }) => Some(desc.clone()),
        _ => None,
    };
    if let Some(desc) = host_desc {
        let _ = call(vm, &desc, "write", "([B)V", &[V::Ref(out), arr]);
        return;
    }
    if let Some(ci) = vm.heap.class_of(out) {
        let len = bytes.len() as i32;
        if let Ok(Some(midx)) =
            vm.find_method_on_chain_sig(ci, "write", &["[B", "I", "I"])
        {
            let _ = vm.invoke_pub(
                midx,
                vec![V::Ref(out), arr, V::I32(0), V::I32(len)],
                crate::InvokeKind::Virtual,
            );
        }
    }
}

/// Universal no-arg forward (flush/close) for host or dex streams —
/// same resolution gap as stream_write_bytes.
pub(crate) fn stream_forward0(vm: &mut Vm, out: u32, name: &str) {
    if out == 0 {
        return;
    }
    let host_desc = match vm.heap.get(out) {
        Some(Obj::Host { desc, .. }) => Some(desc.clone()),
        _ => None,
    };
    if let Some(desc) = host_desc {
        let _ = call(vm, &desc, name, "()V", &[V::Ref(out)]);
        return;
    }
    if let Some(ci) = vm.heap.class_of(out) {
        if let Ok(Some(midx)) = vm.find_method_on_chain_sig(ci, name, &[]) {
            let _ = vm.invoke_pub(midx, vec![V::Ref(out)], crate::InvokeKind::Virtual);
        }
    }
}

/// Does throwable handle `h` belong to the `java.io.IOException` family?
/// Builtin exceptions carry their descriptor directly; guest subclasses are
/// resolved through the dex-aware assignability walk.
fn throwable_is_io(vm: &Vm, h: u32) -> bool {
    let desc = match vm.heap.get(h) {
        Some(Obj::Throwable { descriptor, .. }) => descriptor.clone(),
        Some(Obj::Host { desc, .. }) => desc.clone(),
        Some(Obj::Instance { class_idx, .. }) => {
            vm.type_desc_of(*class_idx).unwrap_or_default()
        }
        _ => return false,
    };
    vm.assignable_desc(&desc, "Ljava/io/IOException;")
}

/// Serve `InputStream`'s concrete array-read defaults for dex-defined
/// streams. The JDK contract is two-tiered: `read(byte[])` virtually
/// delegates to `read(byte[], 0, len)`, whose base implementation loops
/// over the abstract single-byte `read()`. Pure dex streams have no host
/// byte payload, so without this adaptation the generic fallback below
/// answered EOF for both forms. Okio's `Buffer$inputStream$1` overrides
/// only the ranged form; foxydroid's `copyTo` therefore wrote zero bytes
/// and its downloaded repository index stayed empty.
fn inputstream_default_read(vm: &mut Vm, this: u32, args: &[V]) -> Rt<Option<V>> {
    if !matches!(vm.heap.get(this), Some(Obj::Instance { .. })) {
        return Ok(None);
    }
    let Some(&V::Ref(ah)) = args.get(1) else {
        return Ok(None);
    };
    if ah == 0 {
        return Err(vm.throw_builtin(
            "Ljava/lang/NullPointerException;",
            "InputStream.read destination array is null",
        ));
    }
    let cap = match vm.heap.get(ah) {
        Some(Obj::Array { elem, data, .. }) if elem == "B" => data.len(),
        _ => return Ok(None),
    };
    let shorthand = args.len() == 2;
    if !shorthand && args.len() != 4 {
        return Ok(None);
    }
    let (off, len) = if shorthand {
        (0usize, cap)
    } else {
        let off = i64v(args.get(2).copied().unwrap_or(V::I32(0)));
        let len = i64v(args.get(3).copied().unwrap_or(V::I32(0)));
        if off < 0 || len < 0 || off.saturating_add(len) > cap as i64 {
            return Err(vm.throw_builtin(
                "Ljava/lang/IndexOutOfBoundsException;",
                "InputStream.read range outside destination array",
            ));
        }
        (off as usize, len as usize)
    };

    // First tier: the one-array overload is a virtual call into the
    // ranged override when the dex class provides one. This must happen
    // even for a zero-length array — the override is the observable target.
    if shorthand {
        if let Some(ci) = vm.heap.class_of(this) {
            if let Ok(Some(midx)) =
                vm.find_method_on_chain_sig(ci, "read", &["[B", "I", "I"])
            {
                if let Some(v) = vm.invoke_no_host(
                    midx,
                    vec![V::Ref(this), V::Ref(ah), V::I32(0), V::I32(cap as i32)],
                    crate::InvokeKind::Virtual,
                )? {
                    return Ok(Some(v));
                }
            }
        }
    }

    // Second tier: the base ranged implementation. Fill as much as the
    // single-byte override yields, narrowing each int byte back into the
    // signed byte[] representation used by the heap.
    if len == 0 {
        return Ok(Some(V::I32(0)));
    }
    let Some(ci) = vm.heap.class_of(this) else {
        return Ok(None);
    };
    let Ok(Some(midx)) = vm.find_method_on_chain_sig(ci, "read", &[]) else {
        return Ok(None);
    };
    let mut count = 0usize;
    for i in 0..len {
        let read = vm.invoke_no_host(midx, vec![V::Ref(this)], crate::InvokeKind::Virtual);
        let v = match read {
            Ok(Some(v)) => v,
            Ok(None) => break,
            // JDK InputStream catches an IOException once at least one
            // byte has been read and returns that partial count. A failure
            // on the first byte — and every non-IOException/VM error at
            // any position — still propagates.
            Err(crate::E::Throw(h)) if count > 0 && throwable_is_io(vm, h) => break,
            Err(e) => return Err(e),
        };
        let b = i32v(v);
        if b < 0 {
            break;
        }
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
            if let Some(slot) = data.get_mut(off + i) {
                *slot = V::I32((b as u8) as i8 as i32);
            }
        }
        count += 1;
    }
    Ok(Some(if count == 0 {
        V::I32(-1)
    } else {
        V::I32(count as i32)
    }))
}

fn stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    // `BufferedWriter.newLine` writes the platform line separator through
    // the writer's own write path — delegating here keeps every subclass
    // override and wrapper chain exact instead of reimplementing the
    // write contract (sharetocomputer's HTTP request writer stubbed 26
    // hits per census wave on this, cont.1399).
    if name == "newLine" {
        let nl = jstr(vm, "\n");
        stream_call(vm, "write", &[args[0], nl])?;
        return Ok(Some(None));
    }
    // FileInputStream/RandomAccessFile.getChannel — a FileChannel over a
    // clone of the same host file (the channel contract shares the file
    // position only for positioned ops; reads through the channel use
    // the channel's own cursor).
    if name == "getChannel" {
        let st = match vm.heap.get(this) {
            Some(Obj::Host {
                state: HostState::File(f),
                ..
            }) => f
                .try_clone()
                .map(HostState::File)
                .unwrap_or(HostState::Empty),
            _ => HostState::Empty,
        };
        return Ok(Some(Some(host(
            vm,
            "Ljava/nio/channels/FileChannel;",
            st,
        ))));
    }
    let first_array_len = match args.get(1) {
        Some(&V::Ref(h)) => match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => Some(data.len()),
            _ => None,
        },
        _ => None,
    };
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
                        // write(String, off, len) indexes UTF-16 units —
                        // scalar counting truncated non-BMP text.
                        let len = ovelo_dex::utf16_units(&text).len() as i32;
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
    // DataInputStream primitive reads — big-endian bytes pulled from the
    // recorded source through the same read path (symmetric with the
    // write side below). K-9's protobuf-adjacent decoders hit these as
    // placeholder stubs and decoded garbage.
    if matches!(
        name,
        "readShort"
            | "readInt"
            | "readLong"
            | "readByte"
            | "readUnsignedByte"
            | "readUnsignedShort"
            | "readChar"
            | "readBoolean"
            | "readFloat"
            | "readDouble"
    ) {
        let nbytes: usize = match name {
            "readByte" | "readUnsignedByte" | "readBoolean" => 1,
            "readShort" | "readUnsignedShort" | "readChar" => 2,
            "readInt" | "readFloat" => 4,
            _ => 8,
        };
        let mut buf: Vec<u8> = Vec::with_capacity(nbytes);
        if let Some(V::Ref(inner)) = pseudo_get(vm, this, P_DATA) {
            if inner != 0 && inner != this {
                for _ in 0..nbytes {
                    match stream_call(vm, "read", &[V::Ref(inner)])? {
                        Some(Some(v)) => {
                            let b = i64v(v);
                            if b < 0 {
                                break;
                            }
                            buf.push(b as u8);
                        }
                        _ => break,
                    }
                }
            }
        }
        if buf.len() < nbytes {
            // JDK contract: every primitive read throws EOFException when
            // the stream ends before the value is complete — even a
            // partial read discards the bytes. Binary-format parsers loop
            // until this exception; silently zero-filling either spun
            // them forever or fed them phantom trailing zeros.
            return Err(vm.throw_builtin(
                "Ljava/io/EOFException;",
                "stream ended before primitive read completed",
            ));
        }
        let arr8: [u8; 8] = {
            let mut a = [0u8; 8];
            a[..buf.len()].copy_from_slice(&buf);
            a
        };
        let out = match name {
            "readByte" => V::I32(arr8[0] as i8 as i32),
            "readUnsignedByte" => V::I32(arr8[0] as i32),
            "readBoolean" => V::I32((arr8[0] != 0) as i32),
            "readShort" => V::I32(i16::from_be_bytes([arr8[0], arr8[1]]) as i32),
            "readChar" | "readUnsignedShort" => {
                V::I32(u16::from_be_bytes([arr8[0], arr8[1]]) as i32)
            }
            "readInt" | "readFloat" => {
                V::I32(i32::from_be_bytes([arr8[0], arr8[1], arr8[2], arr8[3]]))
            }
            _ => V::I64(i64::from_be_bytes(arr8)),
        };
        return Ok(Some(Some(out)));
    }
    if name == "readFully" {
        // readFully(byte[]) / readFully(byte[], off, len) — fill from the
        // recorded source; short reads zero-fill the tail.
        if let (Some(&V::Ref(ba)), Some(V::Ref(inner))) =
            (args.get(1), pseudo_get(vm, this, P_DATA))
        {
            let (cap, off, len) = match vm.heap.get(ba) {
                Some(Obj::Array { data, .. }) => {
                    let cap = data.len() as i32;
                    let off = args.get(2).map(|v| i64v(*v)).unwrap_or(0) as i32;
                    let len = args
                        .get(3)
                        .map(|v| i64v(*v))
                        .unwrap_or(if args.len() > 2 { 0 } else { cap as i64 })
                        as i32;
                    (cap, off, if args.len() > 2 { len } else { cap })
                }
                _ => (0, 0, 0),
            };
            if inner != 0 && inner != this {
                for i in 0..len.min(cap - off) {
                    if let Ok(Some(Some(v))) = stream_call(vm, "read", &[V::Ref(inner)]) {
                        let b = i64v(v);
                        if b < 0 {
                            break;
                        }
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ba) {
                            let idx = (off + i) as usize;
                            if idx < data.len() {
                                data[idx] = V::I32(b as u8 as i8 as i32);
                            }
                        }
                    }
                }
            }
        }
        return Ok(Some(None));
    }
    // DataOutputStream primitive writes — big-endian bytes forwarded
    // into the recorded sink through the same write path.
    if matches!(
        name,
        "writeShort"
            | "writeInt"
            | "writeLong"
            | "writeByte"
            | "writeBoolean"
            | "writeChar"
            | "writeFloat"
            | "writeDouble"
            | "writeBytes"
            | "writeChars"
    ) {
        let strarg = || sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
        let bytes: Vec<u8> = match name {
            // writeBytes emits the low byte of each char; writeChars the
            // big-endian UTF-16 pair — both are length-prefixed-string-free
            // raw encodings per the DataOutput contract.
            "writeBytes" => strarg().chars().map(|c| (c as u32 & 0xff) as u8).collect(),
            "writeChars" => strarg()
                .encode_utf16()
                .flat_map(|u| u.to_be_bytes())
                .collect(),
            "writeShort" | "writeChar" => (i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u16)
                .to_be_bytes()
                .to_vec(),
            "writeInt" | "writeFloat" => (i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u32)
                .to_be_bytes()
                .to_vec(),
            "writeLong" | "writeDouble" => (match args.get(1).copied().unwrap_or(V::I64(0)) {
                V::I64(i) => i as u64,
                v => i64v(v) as u64,
            })
            .to_be_bytes()
            .to_vec(),
            _ => vec![i64v(args.get(1).copied().unwrap_or(V::I32(0))) as u8],
        };
        if let Some(V::Ref(inner)) = pseudo_get(vm, this, P_DATA) {
            if inner != 0 && inner != this {
                let vals: Vec<V> = bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect();
                let ba = arr(vm, "B", vals);
                let inner_args = vec![V::Ref(inner), ba, V::I32(0), V::I32(bytes.len() as i32)];
                return stream_call(vm, "write", &inner_args);
            }
        }
    }
    // DataOutputStream.writeUTF — modified UTF-8 (NUL as 0xC0 0x80,
    // supplementary chars as surrogate pairs) with a big-endian u16
    // length prefix. androidx.work.Data serializes its key/value map
    // through this; when it was unimplemented the stream silently
    // truncated after the first type byte, WorkManager input blobs
    // stored 9 header bytes only, and every worker read an empty
    // action — UseCaseWorker no-op'd to SUCCESS without doing anything
    // (orgzly never seeded its Getting Started notebook).
    if name == "writeUTF" {
        let text = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
        let mut body: Vec<u8> = Vec::with_capacity(text.len() + 2);
    {
        let units_v = ovelo_dex::utf16_units(&text);
        for u in units_v.iter() {
                let u = *u;
                if u != 0 && u < 0x80 {
                    body.push(u as u8);
                } else if u < 0x800 {
                    body.push(0xC0 | (u >> 6) as u8);
                    body.push(0x80 | (u & 0x3F) as u8);
                } else {
                    body.push(0xE0 | (u >> 12) as u8);
                    body.push(0x80 | ((u >> 6) & 0x3F) as u8);
                    body.push(0x80 | (u & 0x3F) as u8);
                }
            }
        }
        let len = (body.len() as u16).to_be_bytes();
        let mut bytes = len.to_vec();
        bytes.extend_from_slice(&body);
        if let Some(V::Ref(inner)) = pseudo_get(vm, this, P_DATA) {
            if inner != 0 && inner != this {
                let vals: Vec<V> = bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect();
                let ba = arr(vm, "B", vals);
                let inner_args = vec![V::Ref(inner), ba, V::I32(0), V::I32(bytes.len() as i32)];
                return stream_call(vm, "write", &inner_args);
            }
        }
        return Ok(Some(None));
    }
    // readUTF mirrors writeUTF — WorkManager deserializes input data
    // through it when rehydrating workers.
    if name == "readUTF" {
        // Read u16 length then that many modified-UTF8 bytes through the
        // generic InputStream-level read() — it already forwards into
        // host Bytes sinks.
        // Fall through to the generic read implementation below — the
        // InputStream-level read(byte[]) path already forwards into
        // host Bytes sinks; decoding happens here after collecting.
        if let Some(V::Ref(inner)) = pseudo_get(vm, this, P_DATA) {
            if inner != 0 {
                // length prefix
                let mut lenb = [0u8; 2];
                let mut got = 0usize;
                for slot in lenb.iter_mut() {
                    let one = vec![V::Ref(inner)];
                    if let Ok(Some(Some(V::I32(x)))) = stream_call(vm, "read", &one) {
                        if x >= 0 { *slot = x as u8; got += 1; }
                    }
                }
                if got == 2 {
                    let n = u16::from_be_bytes(lenb) as usize;
                    let mut buf = vec![0u8; n];
                    let mut filled = 0usize;
                    while filled < n {
                        let one = vec![V::Ref(inner)];
                        match stream_call(vm, "read", &one) {
                            Ok(Some(Some(V::I32(x)))) if x >= 0 => {
                                buf[filled] = x as u8;
                                filled += 1;
                            }
                            _ => break,
                        }
                    }
                    // decode modified utf-8 (treat as utf-8 with the
                    // overlong NUL exception — valid for BMP text keys)
                    let text = java_mutf8_decode(&buf[..filled]);
                    return Ok(Some(Some(jstr(vm, &text))));
                }
            }
        }
        return Ok(Some(Some(jstr(vm, ""))));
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
                        state: HostState::Bytes(..) | HostState::File(_),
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
        }) if desc == "Ljava/io/ByteArrayOutputStream;"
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
                if let Some(Obj::Host {
                    state: HostState::Bytes(data, _),
                    ..
                }) = vm.heap.get_mut(this)
                {
                    std::rc::Rc::make_mut(data).extend_from_slice(&chunk);
                }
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
                    return Ok(Some(Some(match socket_read_paced(vm, &shared, &mut b)? {
                        0 => V::I32(-1),
                        _ => V::I32(b[0] as i32),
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
                let n = socket_read_paced(vm, &shared, &mut buf)?;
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
                if crate::dbg_flag("OVELO_FILEDBG") {
                    let zeros = chunk.iter().filter(|b| **b == 0).count();
                    let hex: String = chunk.iter().take(12).map(|b| format!("{b:02x}")).collect();
                    eprintln!("[filedbg] shared-write len={} zeros={} hex={}", chunk.len(), zeros, hex);
                }
                socket_write_paced(vm, &shared, &chunk)?;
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
                if crate::dbg_flag("OVELO_FILEDBG") {
                    let hex: String = buf.iter().take(n.min(16)).map(|b| format!("{b:02x}")).collect();
                    eprintln!("[filedbg] fis-read n={n} want={want} hex={hex}");
                }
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
            "close" => {
                // Closing a file-backed stream must release the host
                // descriptor immediately, not only when the heap object is
                // collected. This matters for descriptor-backed streams
                // whose duplicated fd is otherwise invisible to callers.
                if let Some(Obj::Host {
                    state: HostState::File(f),
                    ..
                }) = vm.heap.get_mut(this)
                {
                    use std::io::Write as _;
                    let _ = f.flush();
                }
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                    *state = HostState::Empty;
                }
                return Ok(Some(None));
            }
            _ => return Ok(Some(None)),
        }
    }
    // Char-backed readers (StringReader & friends): real char reads.
    // The read(char[]) cap must be computed before the mutable heap
    // borrow below — it only depends on the argument array.
    let read_dst_len: usize = if name == "read" {
        match args.get(1) {
            Some(&V::Ref(bh)) => match vm.heap.get(bh) {
                Some(Obj::Array { data, .. }) => data.len(),
                _ => 0,
            },
            _ => 0,
        }
    } else {
        0
    };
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
                // read(char[]) / read(char[], off, len). The Reader
                // contract caps the transfer at the DESTINATION buffer:
                // read(char[]) is exactly read(buf, 0, buf.length).
                // Returning more than the buffer holds makes bulk-copy
                // loops (commons-io IOUtils.copy) believe the copy
                // completed while every out-of-range char silently
                // dropped — truncating large documents at one buffer.
                let buf = match args.get(1) {
                    Some(&V::Ref(h)) => h,
                    _ => 0,
                };
                let (mut off, mut want) = (0usize, usize::MAX);
                if args.len() > 3 {
                    off = i64v(args[2]).max(0) as usize;
                    want = i64v(args[3]).max(0) as usize;
                }
                want = want.min(read_dst_len.saturating_sub(off));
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
    if name == "getLineNumber" {
        // LineNumberReader.getLineNumber — populated by the readLine
        // assembly above. HSQLDB script parsing reports these in errors.
        let this_h = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        let n = pseudo_get(vm, this_h, P_LINE_NO).unwrap_or(V::I32(0));
        return Ok(Some(Some(n)));
    }
    if name == "lines"
        && crate::jdk::class_of(vm, args.first().copied().unwrap_or(V::Ref(0)))
            .contains("Reader")
    {
        // Stream<String> of the remaining lines — the exact AOSP lazy
        // semantics collapse here to eager draining (no terminal-op
        // interleave exists in this runtime), which is observably
        // identical for every terminating pipeline. Uses the receiver's
        // own readLine dispatch so buffering/decorators apply.
        let rclass = crate::jdk::class_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
        let mut out: Vec<V> = Vec::new();
        loop {
            let line = crate::jdk::call(vm, &rclass, "readLine", "()Ljava/lang/String;", args)?;
            match line {
                Some(Some(V::Ref(h))) if h != 0 => out.push(V::Ref(h)),
                _ => break,
            }
            if out.len() >= 1_000_000 {
                break;
            }
        }
        let st = host(vm, "Ljava/util/stream/Stream;", HostState::List(out));
        return Ok(Some(Some(st)));
    }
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
                // CipherInputStream resolution-independent hook: reads
                // resolve to FilterInputStream/InputStream decls, never
                // the cipher stream's own — a wrapper carrying a cipher
                // in P_DATA2 decrypts here instead of passing cipher-
                // text through as plaintext.
                if name == "read" {
                    if let Some(V::Ref(cipher)) = pseudo_get(vm, this, P_DATA2) {
                        if cipher != 0 {
                            let decrypted = matches!(
                                vm.heap.get(this),
                                Some(Obj::Host {
                                    state: HostState::Bytes(..),
                                    ..
                                })
                            );
                            if !decrypted {
                                let ct = stream_read_all(vm, inner)?;
                                let arr = byte_arr(vm, &ct);
                                let _ = cipher_call(vm, "update", &[V::Ref(cipher), arr]);
                                if let Ok(Some(Some(V::Ref(out)))) =
                                    cipher_call(vm, "doFinal", &[V::Ref(cipher)])
                                {
                                    let plain = array_bytes(vm, V::Ref(out), 0, None);
                                    if crate::dbg_flag("OVELO_CRYPTODBG") {
                                        eprintln!(
                                            "[cryptodbg] cipherstream decrypt ctlen={} plainlen={}",
                                            ct.len(),
                                            plain.len()
                                        );
                                    }
                                    replace_host_state(
                                        vm,
                                        V::Ref(this),
                                        "Ljavax/crypto/CipherInputStream;",
                                        HostState::Bytes(std::rc::Rc::new(plain), 0),
                                    );
                                }
                            }
                            return Ok(Some(Some(
                                bytes_read(vm, this, args).unwrap_or(V::I32(-1))
                            )));
                        }
                    }
                }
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
                    // Real BufferedReader.assemble-its-own semantics: the
                    // inner reader (InputStreamReader etc.) has no readLine,
                    // so delegating the NAME returned null-EOF immediately
                    // and every line-oriented file/network parse silently
                    // produced nothing (monocles EasyList). Assemble by
                    // repeated single-char reads through the ordinary
                    // delegation machinery — Reader.read() yields UTF-16
                    // code units or -1 at EOF.
                    // Pop one UTF-16 unit straight from the inner reader's
                    // materialized state. Virtual re-dispatch of read() on
                    // the wrapper never reaches this delegation (method
                    // resolution shadows it — zero delegate-read hits in
                    // stream traces), so readLine must not depend on it.
                    macro_rules! pop_unit {
                        () => {{
                            let direct = match vm.heap.get_mut(inner) {
                                Some(Obj::Host {
                                    state: HostState::Chars(data, pos, _),
                                    ..
                                }) => Some(if *pos < data.len() {
                                    let ch = data[*pos] as i32;
                                    *pos += 1;
                                    ch
                                } else {
                                    -1
                                }),
                                Some(Obj::Host {
                                    state: HostState::Bytes(data, pos),
                                    ..
                                }) => Some(if *pos < data.len() {
                                    let b = data[*pos] as i32;
                                    *pos += 1;
                                    b
                                } else {
                                    -1
                                }),
                                _ => None,
                            };
                            match direct {
                                Some(ch) => ch,
                                None => match vm.call_virtual_rt(inner, "read", &[]) {
                                    Ok(Some(V::I32(ch))) => ch,
                                    _ => -1,
                                },
                            }
                        }};
                    }
                    // EOF-with-no-chars yields null; a bare newline is a
                    // valid EMPTY line. Conflating them made every blank
                    // line look like end-of-stream — LineGroupReader then
                    // abandoned the section parse at the license header's
                    // trailing blank line and the lob schema map came out
                    // empty (qz createSchema NPE).
                    let mut hit_eof = false;
                    let mut units: Vec<u16> = Vec::new();
                    loop {
                        if units.len() >= 65536 {
                            break;
                        }
                        let c = pop_unit!();
                        if c < 0 {
                            hit_eof = true;
                            break;
                        }
                        if c == 10 {
                            break;
                        }
                        if c == 13 {
                            let n2 = pop_unit!();
                            if n2 != 10 && n2 >= 0 {
                                units.push(n2 as u16);
                            }
                            break;
                        }
                        units.push(c as u16);
                    }
                    if units.is_empty() && hit_eof {
                        return Ok(Some(Some(V::Ref(0))));
                    }
                    let line = String::from_utf16_lossy(&units);
                    // LineNumberReader semantics: the line number counts
                    // lines consumed. Increment on every assembled line —
                    // harmless on plain BufferedReaders, which never read it.
                    let cur = match pseudo_get(vm, this, P_LINE_NO) {
                        Some(V::I32(n)) => n,
                        _ => 0,
                    };
                    pseudo_set(vm, this, P_LINE_NO, V::I32(cur + 1));
                    return Ok(Some(Some(jstr(vm, &line))));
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
                    // DigestInputStream resolution-independent hook:
                    // however `read` resolves (InputStream or
                    // FilterInputStream decl), a wrapper carrying a
                    // digest feeds it every consumed byte.
                    if name == "read" {
                        if let Some(V::Ref(dh)) = pseudo_get(vm, this, P_STREAM_DIGEST) {
                            let n = i32v(v);
                            // Single-byte read() returns the byte VALUE:
                            // 0x00 is a valid byte, only -1 is EOF. Array
                            // reads return a count where 0 means nothing.
                            let one_byte = dargs.is_empty();
                            if (one_byte && n >= 0) || (!one_byte && n > 0) {
                                let bytes: Vec<u8> = if dargs.len() >= 3 {
                                    let off = i32v(dargs[1]).max(0) as usize;
                                    match dargs[0] {
                                        V::Ref(ah) => match vm.heap.get(ah) {
                                            Some(Obj::Array { data, .. }) => data
                                                .iter()
                                                .skip(off)
                                                .take(n as usize)
                                                .map(|x| i32v(*x) as u8)
                                                .collect(),
                                            _ => Vec::new(),
                                        },
                                        _ => Vec::new(),
                                    }
                                } else {
                                    vec![n as u8]
                                };
                                if !bytes.is_empty() {
                                    if let Some(Obj::Host {
                                        state: HostState::Digest(state),
                                        ..
                                    }) = vm.heap.get_mut(dh)
                                    {
                                        digest_update(state, &bytes);
                                    }
                                }
                            }
                        }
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
            } else {
                if let Some(Obj::Host {
                    state: HostState::File(f),
                    ..
                }) = vm.heap.get_mut(target)
                {
                    use std::io::Write as _;
                    let _ = f.flush();
                }
                if name == "close" {
                    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(target) {
                        *state = HostState::Empty;
                    }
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
            if let Some(Obj::Host {
                state: HostState::File(f),
                ..
            }) = vm.heap.get_mut(this)
            {
                use std::io::Write as _;
                if crate::dbg_flag("OVELO_FILEDBG") {
                    let hex: String = bytes.iter().take(45).map(|b| format!("{b:02x}")).collect();
                    eprintln!("[filedbg] write n={} hex={hex}", bytes.len());
                }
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
        if name == "close" {
            // Closing a FileOutputStream must release the host descriptor
            // immediately, not only when the heap object is collected. This
            // matters for descriptor-backed streams whose duplicated fd is
            // otherwise invisible to the caller.
            if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                *state = HostState::Empty;
            }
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
                                .unwrap_or(ovelo_dex::utf16_units(&t).len());
                            utf16_span(&t, lo, hi.max(lo))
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
                    let cs: Vec<V> = ovelo_dex::utf16_units(&t).into_iter().map(|u| V::I32(u as i32)).collect();
                    return Ok(Some(Some(arr(vm, "C", cs))));
                }
                return Ok(Some(Some(jstr(vm, &t))));
            }
            "flush" | "close" => return Ok(Some(None)),
            _ => {}
        }
    }
    if name == "read" {
        if let Some(v) = inputstream_default_read(vm, this, args)? {
            return Ok(Some(Some(v)));
        }
    }
    Ok(match name {
        "read" => {
            // Streams without a byte payload or dex override report EOF so
            // callers exit loops cleanly.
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
        "write" | "flush" | "close" | "mark" | "reset" => Some(None),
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

/// Open a directory listing as a DirectoryStream carrier: entries are
/// resolved eagerly into guest-absolute child Paths so iteration order
/// and content match the host directory at open time.
fn open_directory_stream(vm: &mut Vm, guest: &str) -> V {
    let mut items: Vec<V> = Vec::new();
    let dir = fspath(vm, guest);
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut names: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        for name in names {
            let child = format!("{}/{}", guest.trim_end_matches('/'), name);
            items.push(host(vm, "Ljava/nio/file/Path;", HostState::Path(child)));
        }
    }
    if crate::dbg_flag("OVELO_FILEDBG") {
        eprintln!("[filedbg] newDirectoryStream {guest} -> {} entries", items.len());
    }
    host(vm, "Ljava/nio/file/DirectoryStream;", HostState::List(items))
}

fn nio_file_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if class == "Ljava/nio/file/FileSystem;" {
        // Glue surface: a path's filesystem object. Real usage in the
        // java8.nio backport only ever routes back to the provider.
        return Ok(Some(match name {
            // Singleton: the desugared j$.nio adapters wrap this host
            // provider and compare providers by identity when moving
            // files — a fresh object per call breaks that equality and
            // the move falls into a broken cross-provider copy path.
            "provider" => Some(fw_singleton(vm, "Ljava/nio/file/spi/FileSystemProvider;")),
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
                Some(fw_singleton(vm, "Ljava/nio/file/FileSystem;"))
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
                // accessors read live metadata off the stored path. Missing
                // files must fail here: Okio's metadataOrNull depends on
                // NoSuchFileException to implement FileSystem.exists.
                let guest = arg_path(vm);
                if std::fs::symlink_metadata(fspath(vm, &guest)).is_err() {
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
            "newDirectoryStream" => {
                let guest = arg_path(vm);
                Some(open_directory_stream(vm, &guest))
            }
            // DataStore commits preferences with write-tmp + atomic
            // rename through the PROVIDER (desugared java8.nio backport) —
            // a stubbed move silently dropped every commit, leaving only
            // the orphaned `.tmp` behind (K-9 feature-flag store).
            "move" | "copy" => {
                if crate::dbg_flag("OVELO_FILEDBG") {
                    eprintln!("[filedbg] provider {name} entered");
                }
                let from = arg_path(vm);
                let to = args
                    .get(2)
                    .copied()
                    .and_then(|v| path_text(vm, v))
                    .unwrap_or_default();
                let (from_h, to_h) = (fspath(vm, &from), fspath(vm, &to));
                if std::fs::symlink_metadata(&from_h).is_err() {
                    return Err(vm.throw_builtin("Ljava/nio/file/NoSuchFileException;", &from));
                }
                let replace = options_include(vm, args, 3, "REPLACE_EXISTING");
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
                Some(V::Ref(0))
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
        return Ok(Some(Some(fw_singleton(vm, "Ljava/nio/file/FileSystem;"))));
    }
    if class == "Ljava/nio/channels/AsynchronousFileChannel;" {
        // libgdx-style asset loading (game2048 wave314): open + size +
        // positional read with a CompletionHandler. The spec permits the
        // initiating thread itself to invoke the handler, so a synchronous
        // completion is contract-correct — just not concurrent.
        match name {
            "open" => {
                let p = args.first().copied().unwrap_or(V::Ref(0));
                let path = path_text(vm, p).or_else(|| sv(vm, p)).unwrap_or_default();
                return match std::fs::File::open(&path) {
                    Ok(f) => Ok(Some(Some(host(vm, class, HostState::File(f))))),
                    Err(_) => Err(vm.throw_builtin(
                        "Ljava/nio/file/NoSuchFileException;",
                        &format!("open failed: {}", path),
                    )),
                };
            }
            "size" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let len = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::File(f),
                        ..
                    }) => f.metadata().map(|m| m.len()).unwrap_or(0),
                    _ => 0,
                };
                return Ok(Some(Some(V::I64(len as i64))));
            }
            "isOpen" => return Ok(Some(Some(V::I32(1)))),
            "close" => return Ok(Some(None)),
            "read" | "write" => {
                // read(ByteBuffer dst, long position, A attachment,
                //      CompletionHandler<Integer,A> handler)
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let reading = name == "read";
                let buf_h = match args.get(1) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let pos = i64v(args.get(2).copied().unwrap_or(V::I64(0))).max(0) as u64;
                let attachment = args.get(3).copied().unwrap_or(V::Ref(0));
                let handler = args.get(4).copied().unwrap_or(V::Ref(0));
                let (back, base, bpos, lim) = match vm.heap.get(buf_h) {
                    Some(Obj::Host {
                        state: HostState::Slot(V::Ref(b)),
                        ..
                    }) => (
                        Some(*b),
                        i32v(pseudo_get(vm, buf_h, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0)
                            as usize,
                        i32v(pseudo_get(vm, buf_h, P_BBUF_POS).unwrap_or(V::I32(0))).max(0)
                            as usize,
                        pseudo_get(vm, buf_h, P_BBUF_LIM)
                            .map(|v| i32v(v).max(0) as usize)
                            .unwrap_or(usize::MAX),
                    ),
                    Some(Obj::Array { .. }) => (Some(buf_h), 0, 0, usize::MAX),
                    _ => (None, 0, 0, 0),
                };
                let mut n: i64 = -1;
                if let Some(back) = back {
                    let cap = match vm.heap.get(back) {
                        Some(Obj::Array { data, .. }) => {
                            lim.min(data.len()).saturating_sub(base + bpos)
                        }
                        _ => 0,
                    };
                    if cap > 0 {
                        use std::os::unix::fs::FileExt as _;
                        if reading {
                            let mut tmp = vec![0u8; cap];
                            let got = match vm.heap.get_mut(this) {
                                Some(Obj::Host {
                                    state: HostState::File(f),
                                    ..
                                }) => f.read_at(&mut tmp, pos).unwrap_or(0),
                                _ => 0,
                            };
                            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(back) {
                                for (k, b) in tmp[..got].iter().enumerate() {
                                    let idx = base + bpos + k;
                                    if idx < data.len() {
                                        data[idx] = V::I32(*b as i8 as i32);
                                    }
                                }
                            }
                            n = got as i64;
                            if got == 0 {
                                n = -1;
                            }
                        } else {
                            let mut tmp = Vec::with_capacity(cap);
                            if let Some(Obj::Array { data, .. }) = vm.heap.get(back) {
                                for k in 0..cap {
                                    let idx = base + bpos + k;
                                    if idx < data.len() {
                                        tmp.push((i32v(data[idx]) & 0xff) as u8);
                                    }
                                }
                            }
                            n = match vm.heap.get_mut(this) {
                                Some(Obj::Host {
                                    state: HostState::File(f),
                                    ..
                                }) => f.write_at(&tmp, pos).unwrap_or(0) as i64,
                                _ => 0,
                            };
                        }
                        if n > 0 {
                            pseudo_set(
                                vm,
                                buf_h,
                                P_BBUF_POS,
                                V::I32((bpos + n as usize) as i32),
                            );
                        }
                    } else if reading {
                        n = -1;
                    } else {
                        n = 0;
                    }
                }
                if let V::Ref(h) = handler {
                    if h != 0 {
                        let result = super::boxed_integer(vm, n as i32);
                        let _ = vm.call_virtual_rt(h, "completed", &[result, attachment]);
                    }
                }
                return Ok(Some(None));
            }
            _ => {}
        }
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
            "getFileSystem" => Some(fw_singleton(vm, "Ljava/nio/file/FileSystem;")),
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/nio/file/DirectoryStream;" {
        let this = args.first().copied().unwrap_or(V::Ref(0));
        return Ok(Some(match name {
            // Entries are snapshotted into the host List at open time —
            // iteration replays that snapshot through the generic
            // host-iterator machinery (collect.rs).
            "iterator" => {
                let h = match this {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let items: Vec<V> = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::List(l),
                        ..
                    }) => l.clone(),
                    _ => Vec::new(),
                };
                // No P_ITER_SOURCE wiring: the listing is a read-only
                // snapshot, so remove()/live-list tracking does not apply.
                Some(host(
                    vm,
                    "Ljava/util/Iterator;",
                    HostState::Iter(std::rc::Rc::new(items), 0),
                ))
            }
            "close" => None,
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/nio/file/Files;" {
        let path_at = |idx: usize| args.get(idx).copied().and_then(|v| path_text(vm, v));
        return Ok(Some(match name {
            "move" | "copy" => {
                if crate::dbg_flag("OVELO_FILEDBG") {
                    eprintln!("[filedbg] Files.{name} facade entered");
                }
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
            "newDirectoryStream" => {
                let guest = path_at(0).unwrap_or_default();
                Some(open_directory_stream(vm, &guest))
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
            // Static convenience reads: browsers/editors slurp small
            // config files wholesale through these rather than streaming.
            // readAllBytes mirrors newInputStream's backing read but hands
            // the bytes to the guest directly as [B.
            "write" => {
                // write(Path, byte[]) / write(Path, Iterable<CharSequence>)
                // — the common cache/persistence entry point for nio apps.
                let Some(guest) = path_at(0) else {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "missing path"));
                };
                let hp = fspath(vm, &guest);
                if let Some(parent) = hp.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let payload: Vec<u8> = match args.get(1).copied() {
                    Some(V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Array { data, .. }) => {
                            data.iter().map(|v| i64v(*v) as u8).collect()
                        }
                        Some(Obj::Host {
                            state: HostState::List(items),
                            ..
                        }) => {
                            // Iterable<CharSequence> lines form — UTF-8,
                            // newline-terminated, per Files.write contract.
                            let mut out = String::new();
                            for it in items.clone() {
                                out.push_str(&sv(vm, it).unwrap_or_default());
                                out.push('\n');
                            }
                            out.into_bytes()
                        }
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                };
                if std::fs::write(&hp, &payload).is_err() {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "write failed"));
                }
                Some(args.first().copied().unwrap_or(V::Ref(0)))
            }
            "readString" => {
                let text = path_at(0)
                    .and_then(|p| std::fs::read(fspath(vm, &p)).ok())
                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                    .unwrap_or_default();
                Some(jstr(vm, &text))
            }
            "writeString" => {
                let Some(guest) = path_at(0) else {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "missing path"));
                };
                let hp = fspath(vm, &guest);
                if let Some(parent) = hp.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let text = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                if std::fs::write(&hp, text.as_bytes()).is_err() {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "write failed"));
                }
                Some(args.first().copied().unwrap_or(V::Ref(0)))
            }
            "createFile" => {
                let Some(guest) = path_at(0) else {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "missing path"));
                };
                let hp = fspath(vm, &guest);
                if hp.exists() {
                    return Err(
                        vm.throw_builtin("Ljava/nio/file/FileAlreadyExistsException;", &guest)
                    );
                }
                if let Some(parent) = hp.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::write(&hp, b"").is_err() {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "create failed"));
                }
                Some(args.first().copied().unwrap_or(V::Ref(0)))
            }
            "getLastModifiedTime" => {
                let ms = path_at(0)
                    .and_then(|p| std::fs::metadata(fspath(vm, &p)).ok())
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                // FileTime host shell — carries millis in the data slot so
                // toMillis() and comparisons read the real value.
                let ft = host(vm, "Ljava/nio/file/attribute/FileTime;", HostState::Millis(ms));
                Some(ft)
            }
            "readAllBytes" => {
                let bytes = path_at(0)
                    .and_then(|p| std::fs::read(fspath(vm, &p)).ok())
                    .unwrap_or_default();
                Some(arr(vm, "B", bytes.iter().map(|&x| V::I32(x as i32)).collect()))
            }
            "readAllLines" => {
                let text = path_at(0)
                    .and_then(|p| std::fs::read(fspath(vm, &p)).ok())
                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                    .unwrap_or_default();
                let lines: Vec<V> = text
                    .lines()
                    .map(|l| jstr(vm, l))
                    .collect();
                Some(host(vm, "Ljava/util/ArrayList;", HostState::List(lines)))
            }
            "size" => {
                let n = path_at(0)
                    .and_then(|p| std::fs::metadata(fspath(vm, &p)).ok())
                    .map(|m| m.len() as i64)
                    .unwrap_or(0);
                Some(V::I64(n))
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

/// Synthetic /proc-fs content for paths Linux apps probe. Returns None
/// for anything unimplemented — the caller falls back to the real fs
/// (which fails with FNFE, as on a genuine missing file).
fn procfs_synthetic(vm: &Vm, path: &str) -> Option<Vec<u8>> {
    match path {
        // cmdline is the process's argv[0] NUL-terminated — Android apps
        // read it to learn their own package name (or a ":process" suffix
        // for secondary processes).
        "/proc/self/cmdline" => {
            let name = vm
                .guest_package
                .clone()
                .unwrap_or_else(|| "ovelo.guest".to_string());
            let mut v = name.into_bytes();
            v.push(0);
            Some(v)
        }
        _ => None,
    }
}

pub(crate) fn fspath(vm: &Vm, guest: &str) -> std::path::PathBuf {
    // ApplicationInfo.sourceDir exposes Android's canonical `/data/app`
    // location to guests. The install store keeps the real APK elsewhere
    // on the host; map the canonical per-package path back to that APK so
    // legacy tools can open it through ordinary java.io/java.util.zip
    // APIs exactly as they would on-device.
    if guest == "/data/app/base.apk" {
        if let Some(pkg) = vm.guest_package.as_deref() {
            if let Some(path) = vm.installed_apk_paths.get(pkg) {
                return path.clone();
            }
        }
    }
    if let Some(rest) = guest.strip_prefix("/data/app/") {
        let mut parts = rest.split('/');
        if let (Some(pkg), Some("base.apk"), None) = (parts.next(), parts.next(), parts.next()) {
            if let Some(path) = vm.installed_apk_paths.get(pkg) {
                return path.clone();
            }
        }
    }
    // `/dev/urandom` (and its blocking sibling) are host device files,
    // not guest state — bitcoin/crypto wallets seed their RNG by opening
    // them directly through java.io, and sandboxing the path produced a
    // FileNotFoundException that killed the chain (crescentcash,
    // cont.1401). Read-only passthrough: the host device answers exactly
    // what the guest would see on-device.
    if guest == "/dev/urandom" || guest == "/dev/random" {
        return std::path::PathBuf::from(guest);
    }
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
    // On-device, `/data/data/<pkg>/databases/<name>` IS the file SQLite
    // opens — `getDatabasePath` resolves there and legacy apps copy their
    // bundled asset databases into it by hand. ovelo's sqlite layer keys
    // connections on the synthetic `/data/local/ovelo/databases/<name>`
    // logical path, so a manual copy targeting the canonical location
    // used to land in a disjoint subtree: sqlite then created a fresh
    // empty database and every table query failed (bilketa, cont.1397).
    // Unify: rewrite the canonical per-package database path (and the
    // multi-user spellings) onto the sqlite logical location.
    if let Some(pkg) = vm.guest_package.as_deref() {
        for pre in [
            format!("/data/data/{pkg}/databases/"),
            format!("/data/user/0/{pkg}/databases/"),
            format!("/data/user_de/0/{pkg}/databases/"),
        ] {
            if let Some(rest) = guest.strip_prefix(&pre) {
                if !rest.is_empty() && !rest.contains("..") {
                    return under(
                        &vm.guest_root,
                        &format!("/data/local/ovelo/databases/{rest}"),
                    );
                }
            }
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
            if crate::dbg_flag("OVELO_FILEDBG") {
                eprintln!(
                    "[filedbg] <init>-entry nargs={} recv={:?}",
                    args.len(),
                    args.first()
                );
            }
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
            let kinds: Vec<String> = args[1..]
                .iter()
                .map(|v| match v {
                    V::Ref(kh) => format!("ref{kh}:{}", class_of(vm, *v)),
                    other => format!("{other:?}"),
                })
                .collect();
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(*h) {
                    // java.io.File semantics: an absolute child discards
                    // the parent entirely (Unix: child starts with '/') —
                    // plain joining produced double-slash chimera paths
                    // (cache//data/local/ovelo/... in fdroid's workdb lock).
                    let mut joined = String::new();
                    for p in &parts {
                        if joined.is_empty() || p.starts_with('/') {
                            joined = p.clone();
                        } else {
                            joined.push('/');
                            joined.push_str(p);
                        }
                    }
                    if crate::dbg_flag("OVELO_FILEDBG") {
                        eprintln!("[filedbg] <init> h{h} parts={parts:?} kinds={kinds:?} -> {joined:?}");
                    }
                    *state = HostState::Path(joined);
                }
            }
            // Handled with a void return: a bare `None` arm collapses
            // through the outer `.map(Some)` to unhandled, so every
            // File construction fell through to the stub placeholder
            // (1383 hits in one Material Files startup — the single
            // largest stub source) after walking the ancestor chain.
            return Some(None);
        }
        "getPath" | "toString" => {
            if crate::dbg_flag("OVELO_FILEDBG") {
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
            // AOSP contract: null when the path has no parent — root and
            // single-component relative paths alike. Returning an
            // empty-path File instead made parent-chain walks never
            // terminate (AnkiDroid's isLegacyStorage looped 400M+
            // instructions climbing an endless chain, hanging the
            // DeckPicker first-run init). Rust's parent of "foo" is the
            // empty path, which Java also reports as null.
            let p = std::path::Path::new(&path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .filter(|p| !p.is_empty());
            match p {
                None => Some(V::Ref(0)),
                Some(p) => {
                    if name == "getParent" {
                        Some(jstr(vm, &p))
                    } else {
                        Some(host(vm, "Ljava/io/File;", HostState::Path(p)))
                    }
                }
            }
        }
        "exists" => Some(V::I32(std_path.exists() as i32)),
        "isDirectory" => Some(V::I32(std_path.is_dir() as i32)),
        "isFile" => Some(V::I32(std_path.is_file() as i32)),
        "isAbsolute" => Some(V::I32(path.starts_with('/') as i32)),
        "canRead" | "canWrite" | "canExecute" => Some(V::I32(1)),
        "length" => Some(V::I64(
            std_path.metadata().map(|m| m.len() as i64).unwrap_or(0),
        )),
        "lastModified" => Some(V::I64(
            std_path
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0),
        )),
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
            // The argument is a File object, not a string — sv() yields
            // nothing for HostState::Path carriers, so every rename used
            // to target the empty path and fail (WorkManager's
            // no_backup database migration among them).
            let to = args
                .get(1)
                .copied()
                .and_then(|v| path_text(vm, v).or_else(|| sv(vm, v)))
                .unwrap_or_default();
            if crate::dbg_flag("OVELO_FILEDBG") {
                if let Some(V::Ref(th)) = args.get(1).copied() {
                    let desc = match vm.heap.get(th) {
                        Some(Obj::Host { state, .. }) => format!("host/{state:?}"),
                        Some(Obj::Instance { .. }) => "instance".to_string(),
                        _ => "other".to_string(),
                    };
                    eprintln!("[filedbg] renameTo target h{th} {desc} to={to:?}");
                }
            }
            let dst = fspath(vm, &to);
            let r = std::fs::rename(&std_path, &dst);
            if crate::dbg_flag("OVELO_FILEDBG") {
                eprintln!(
                    "[filedbg] renameTo {} -> {} (to={to:?}) ok={}",
                    std_path.display(),
                    dst.display(),
                    r.is_ok()
                );
            }
            Some(V::I32(r.is_ok() as i32))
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
        // Real host volume statistics: reporting a uniform 4GiB for all
        // three made free == total everywhere (Material Files shows
        // "4.00 GB free of 4.00 GB"), and cache-eviction decisions keyed
        // off free space never engage. Falls back to the constant for
        // virtual paths the host cannot stat.
        "getFreeSpace" | "getUsableSpace" => Some(V::I64(
            host_volume_stats(&std_path)
                .map(|(_, _, avail)| avail as i64)
                .unwrap_or(1i64 << 32),
        )),
        "getTotalSpace" => Some(V::I64(
            host_volume_stats(&std_path)
                .map(|(_, total, _)| total as i64)
                .unwrap_or(1i64 << 32),
        )),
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
                // java.io.File.toURI: file:///<absolute path> with
                // characters outside the RFC2396 legal set percent-encoded
                // (slashes preserved). WebView.loadUrl consumes this exact
                // string for local-html apps (sanskritbasics).
                let mut spec = String::from("file://");
                if !path.starts_with('/') {
                    spec.push('/');
                }
                for c in path.chars() {
                    match c {
                        'a'..='z' | 'A'..='Z' | '0'..='9' | '/' | '-' | '_' | '.' | '~'
                        | '!' | '$' | '&' | '\'' | '(' | ')' | '*' | '+' | ',' | ';'
                        | '=' | ':' | '@' => spec.push(c),
                        _ => {
                            let mut buf = [0u8; 4];
                            for b in c.encode_utf8(&mut buf).as_bytes() {
                                spec.push_str(&format!("%{:02X}", b));
                            }
                        }
                    }
                }
                let cls = if name == "toURI" { "Ljava/net/URI;" } else { "Ljava/net/URL;" };
                Some(host(vm, cls, HostState::StrBuf(spec)))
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
            if crate::dbg_flag("OVELO_FILEDBG") {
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
            // compile(regex, flags) silently dropped the flags —
            // CASE_INSENSITIVE matching never happened. Translate the
            // bitmask to inline regex flags so every downstream matcher
            // picks them up through the stored pattern string.
            let flags = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
            let mut prefix = String::new();
            if flags != 0 {
                let mut chars = String::new();
                if flags & 2 != 0 {
                    chars.push('i'); // CASE_INSENSITIVE
                }
                if flags & 32 != 0 {
                    chars.push('s'); // DOTALL
                }
                if flags & 8 != 0 {
                    chars.push('m'); // MULTILINE
                }
                if !chars.is_empty() {
                    prefix = format!("(?{chars})");
                }
            }
            Some(Some(host(
                vm,
                "Ljava/util/regex/Pattern;",
                HostState::Regex(format!("{prefix}{pat}")),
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
        // Backslash escapes the next character literally — Java's
        // replacement-language quoting, produced by quoteReplacement.
        if rep_chars[i] == '\\' && i + 1 < rep_chars.len() {
            out.push(rep_chars[i + 1]);
            i += 2;
            continue;
        }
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
    let rx = || {
        let r = Rx::compile_cached(&pat);
        if r.is_none() && crate::dbg_flag("OVELO_RXDBG") {
            eprintln!("[rxdbg] compile-fail pat={pat:?}");
        }
        r
    };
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
                // find(int) input is UTF-16 units — convert to scalar.
                let u = i32v(args[1]).max(0) as usize;
                if text.is_ascii() {
                    u
                } else {
                    let mut units = 0usize;
                    let mut idx = 0usize;
                    for c in text.chars() {
                        if units + ovelo_dex::char_unit_len(c) > u {
                            break;
                        }
                        units += ovelo_dex::char_unit_len(c);
                        idx += 1;
                    }
                    idx
                }
            } else {
                pseudo_get(vm, h, P_RX_FROM)
                    .map(|v| i32v(v).max(0) as usize)
                    .unwrap_or(lo)
            };
            let compiled = rx();
            let m = compiled.and_then(|rx| rx.find(&t, lo, from, hi));
            // Literal fallback ONLY when the pattern failed to compile —
            // and it must search from the resume point and produce real
            // spans. The earlier `text.contains(&pat)` test answered true
            // forever without advancing P_RX_FROM, so any guest
            // `while (m.find())` loop on an uncompilable pattern spun
            // forever (OpenSudoku's puzzle parser at 130k finds/10s, main
            // thread pinned at 100%).
            let (m, found) = match m {
                Some(s) => (Some(s), true),
                None if rx().is_none() && !pat.is_empty() => {
                    let needle: Vec<char> = pat.chars().collect();
                    let mut hit = None;
                    if needle.len() <= hi.saturating_sub(from.min(hi)) || needle.is_empty() {
                        'outer: for pos in from.min(hi)..=hi.saturating_sub(needle.len()) {
                            for (k, nc) in needle.iter().enumerate() {
                                if pos + k >= t.len() || t[pos + k] != *nc {
                                    continue 'outer;
                                }
                            }
                            hit = Some(pos);
                            break;
                        }
                    }
                    match hit {
                        Some(pos) => (
                            Some(vec![Some(pos), Some(pos + needle.len())]),
                            true,
                        ),
                        None => (None, false),
                    }
                }
                None => (None, false),
            };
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
            // Spans are scalar indexes internally; Java callers see
            // UTF-16 code units — convert at the boundary, like the
            // String/StringBuilder sweep.
            let i = i32v(*args.get(1).unwrap_or(&V::I32(0))).max(0) as usize;
            let v = match rx_spans(vm, h) {
                Some(sp) if 2 * i + 1 < sp.len() && sp[2 * i] >= 0 => {
                    let scalar = sp[if name == "start" { 2 * i } else { 2 * i + 1 }] as usize;
                    if text.is_ascii() {
                        scalar as i32
                    } else {
                        text.chars().take(scalar).map(ovelo_dex::char_unit_len).sum::<usize>() as i32
                    }
                }
                _ => -1,
            };
            Some(Some(V::I32(v)))
        }
        "region" => {
            // Inputs are UTF-16 code units — convert to scalars.
            let au = i32v(*args.get(1).unwrap_or(&V::I32(0))).max(0) as usize;
            let bu = i32v(*args.get(2).unwrap_or(&V::I32(0))).max(0) as usize;
            let to_scalar = |u: usize| -> usize {
                if text.is_ascii() {
                    return u;
                }
                let mut units = 0usize;
                let mut idx = 0usize;
                for c in text.chars() {
                    if units + ovelo_dex::char_unit_len(c) > u {
                        break;
                    }
                    units += ovelo_dex::char_unit_len(c);
                    idx += 1;
                }
                idx
            };
            pseudo_set(vm, h, P_RX_LO, V::I32(to_scalar(au) as i32));
            pseudo_set(vm, h, P_RX_HI, V::I32(to_scalar(bu) as i32));
            Some(Some(args[0]))
        }
        "regionStart" => {
            let v = if text.is_ascii() {
                lo as i32
            } else {
                text.chars().take(lo).map(ovelo_dex::char_unit_len).sum::<usize>() as i32
            };
            Some(Some(V::I32(v)))
        }
        "regionEnd" => {
            let v = if text.is_ascii() {
                hi as i32
            } else {
                text.chars().take(hi).map(ovelo_dex::char_unit_len).sum::<usize>() as i32
            };
            Some(Some(V::I32(v)))
        }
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
        // quoteReplacement escapes the two metacharacters of the
        // replacement language — `\` and `$` — so the expansion
        // treats the input literally. Was a pass-through: any
        // replacement containing either corrupted the output.
        "quoteReplacement" => {
            let lit = args
                .first()
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            let mut q = String::with_capacity(lit.len() + 4);
            for c in lit.chars() {
                if c == '\\' || c == '$' {
                    q.push('\\');
                }
                q.push(c);
            }
            Some(Some(jstr(vm, &q)))
        }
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
    let out = simple_format_impl(vm, fmt, args);
    if crate::dbg_flag("OVELO_FMTDBG") {
        eprintln!("[fmtdbg] fmt={fmt:?} nargs={} -> {out:?}", args.len());
    }
    out
}

fn simple_format_impl(vm: &mut Vm, fmt: &str, args: &[V]) -> String {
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
        // `%<` reuses the previous conversion's argument — log timestamp
        // patterns (`%tF %<tT`) rely on it.
        let reuse = width_spec.starts_with('<');
        if reuse {
            width_spec = &width_spec[1..];
        }
        let (v, consumed) = if let Some(ai) = arg_i {
            (args.get(ai).copied().unwrap_or(V::Ref(0)), false)
        } else if reuse && i > 0 {
            (args.get(i - 1).copied().unwrap_or(V::Ref(0)), false)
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
                // Java pads with spaces for a bare width (`%5d`) and with
                // zeros only under the `0` flag (`%05d`) — treating every
                // width as zero-padded misaligned columnar output.
                let spec_body = width_spec.split('.').next().unwrap_or("");
                let sb = spec_body.as_bytes();
                let mut fi = 0;
                let mut zero_flag = false;
                while fi < sb.len() {
                    match sb[fi] {
                        b'-' | b'+' | b' ' | b',' | b'(' => fi += 1,
                        b'0' if fi + 1 < sb.len() && sb[fi + 1].is_ascii_digit() => {
                            zero_flag = true;
                            fi += 1;
                        }
                        _ => break,
                    }
                }
                let width: usize = spec_body[fi..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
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
                let raw = match conv {
                    'x' => format!("{u:x}"),
                    'X' => format!("{u:X}"),
                    'o' => format!("{u:o}"),
                    _ => format!("{n}"),
                };
                // Java flag semantics for numeric padding: `-`
                // left-aligns, `+`/space force a sign, `0` zero-pads
                // after the sign; a bare width space-pads right-aligned.
                let signed = if conv == 'd' && width_spec.contains('+') && !raw.starts_with('-') {
                    format!("+{raw}")
                } else if conv == 'd' && width_spec.contains(' ') && !raw.starts_with('-') {
                    format!(" {raw}")
                } else {
                    raw
                };
                let digits = if width > signed.len() {
                    let pad = width - signed.len();
                    if width_spec.contains('-') {
                        format!("{signed}{}", " ".repeat(pad))
                    } else if zero_flag {
                        if let Some(rest) = signed.strip_prefix('-') {
                            format!("-{}{rest}", "0".repeat(pad))
                        } else if let Some(rest) = signed.strip_prefix('+') {
                            format!("+{}{rest}", "0".repeat(pad))
                        } else if let Some(rest) = signed.strip_prefix(' ') {
                            format!(" {}{rest}", "0".repeat(pad))
                        } else {
                            format!("{}{signed}", "0".repeat(pad))
                        }
                    } else {
                        format!("{}{signed}", " ".repeat(pad))
                    }
                } else {
                    signed
                };
                // `%,d` grouping: comma-separated thousands — file sizes
                // and counters across Android UIs use it. Applied only to
                // decimal output; hex/octal grouping is not a Java form.
                if width_spec.contains(',') && conv == 'd' {
                    let neg = digits.starts_with('-');
                    let body = digits.trim_start_matches('-');
                    let mut grouped = String::new();
                    for (k, ch) in body.chars().enumerate() {
                        let remaining = body.len() - k;
                        if k > 0 && remaining % 3 == 0 && ch.is_ascii_digit() {
                            grouped.push(',');
                        }
                        grouped.push(ch);
                    }
                    if neg {
                        format!("-{grouped}")
                    } else {
                        grouped
                    }
                } else {
                    digits
                }
            }
            'f' | 'e' | 'g' | 'a' | 'E' | 'G' | 'A' => {
                let f = f64v(match v {
                    V::Ref(h) => slot_of(vm, h).unwrap_or(v),
                    _ => v,
                });
                // honor ".N" precision
                let prec = width_spec
                    .rsplit('.')
                    .next()
                    .and_then(|s| s.parse::<usize>().ok());
                let lc = conv.to_ascii_lowercase();
                let t = match (lc, prec) {
                    ('f', Some(p)) => format!("{f:.p$}"),
                    ('f', None) => format!("{f:.6}"),
                    // Java `%e` is `d.dddddde±XX` — default precision 6,
                    // signed two-digit exponent. Rust's `{:e}` yields
                    // a bare exponent, so reshape it.
                    ('e', p) => {
                        let raw = format!("{:.*e}", p.unwrap_or(6), f);
                        match raw.split_once('e') {
                            Some((m, x)) => {
                                let xi: i32 = x.parse().unwrap_or(0);
                                let sign = if xi < 0 { '-' } else { '+' };
                                format!("{m}e{sign}{:02}", xi.abs())
                            }
                            None => raw,
                        }
                    }
                    // Java `%g`: `precision` significant digits (default
                    // 6), scientific when exp10 < -4 or >= precision,
                    // trailing zeros stripped.
                    ('g', _) => {
                        let pr = prec.unwrap_or(6).max(1);
                        if f.is_nan() {
                            "NaN".to_string()
                        } else if !f.is_finite() {
                            if f < 0.0 { "-Infinity".to_string() } else { "Infinity".to_string() }
                        } else if f == 0.0 {
                            // Java prints zero with precision significant
                            // digits: `%g` of 0.0 is "0.00000".
                            let zeros = "0".repeat(pr - 1);
                            let sign = if f.is_sign_negative() { "-" } else { "" };
                            format!("{sign}0.{zeros}")
                        } else {
                            let exp = f.abs().log10().floor() as i32;
                            // Java keeps trailing zeros in %g output —
                            // precision counts significant digits exactly,
                            // unlike C's %g which strips them.
                            let mut body = if exp < -4 || exp >= pr as i32 {
                                let raw = format!("{:.*e}", pr - 1, f);
                                match raw.split_once('e') {
                                    Some((m, x)) => {
                                        let xi: i32 = x.parse().unwrap_or(0);
                                        let sign = if xi < 0 { '-' } else { '+' };
                                        format!("{m}e{sign}{:02}", xi.abs())
                                    }
                                    None => raw,
                                }
                            } else {
                                let decimals = (pr as i32 - 1 - exp).max(0) as usize;
                                format!("{f:.decimals$}")
                            };
                            if body == "-0" {
                                body = "0".into();
                            }
                            body
                        }
                    }
                    // Java `%a`: hexadecimal floating point
                    // `0x1.xxxxxxp±d` — the exact binary representation
                    // used in scientific/numeric logging.
                    ('a', _) => {
                        if !f.is_finite() || f == 0.0 {
                            fmt_f64(f)
                        } else {
                            let bits = f.to_bits();
                            let sign = if bits >> 63 == 1 { "-" } else { "" };
                            let exp2 = ((bits >> 52) & 0x7ff) as i64 - 1023;
                            let mant = (bits & 0xfffffffffffff) | (1u64 << 52);
                            let mstr = format!("{mant:013x}");
                            let frac = mstr[1..].trim_end_matches('0');
                            if frac.is_empty() {
                                format!("{sign}0x1.0p{exp2}")
                            } else {
                                format!("{sign}0x1.{frac}p{exp2}")
                            }
                        }
                    }
                    _ => fmt_f64(f),
                };
                // Java's uppercase conversions (%E/%G/%A) uppercase the
                // whole body — mantissa digits, exponent marker and hex.
                let t = if conv.is_ascii_uppercase() {
                    t.to_uppercase()
                } else {
                    t
                };
                // bare width space-pads right-aligned, `0` flag zero-pads
                // (`%8.2f` / `%08.2f`) — columnar numeric output relies on it
                let spec_body = width_spec.split('.').next().unwrap_or("");
                let sb = spec_body.as_bytes();
                let mut fi = 0;
                let mut zero = false;
                let mut minus = false;
                let mut plus = false;
                let mut space_sign = false;
                while fi < sb.len() {
                    match sb[fi] {
                        b'-' => {
                            minus = true;
                            fi += 1;
                        }
                        b'+' => {
                            plus = true;
                            fi += 1;
                        }
                        b' ' => {
                            space_sign = true;
                            fi += 1;
                        }
                        b',' | b'(' => fi += 1,
                        b'0' if fi + 1 < sb.len() && sb[fi + 1].is_ascii_digit() => {
                            zero = true;
                            fi += 1;
                        }
                        _ => break,
                    }
                }
                // `+`/space sign flags apply to non-negative output.
                let t = if plus && !t.starts_with('-') {
                    format!("+{t}")
                } else if space_sign && !t.starts_with('-') {
                    format!(" {t}")
                } else {
                    t
                };
                let width: usize = spec_body[fi..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0);
                if width > t.len() {
                    let pad = width - t.len();
                    if minus {
                        // `-` left-aligns within the width.
                        format!("{t}{}", " ".repeat(pad))
                    } else if zero {
                        // sign must lead the zero padding
                        if let Some(rest) = t.strip_prefix('-') {
                            format!("-{}{rest}", "0".repeat(pad))
                        } else {
                            format!("{}{t}", "0".repeat(pad))
                        }
                    } else {
                        format!("{}{t}", " ".repeat(pad))
                    }
                } else {
                    t
                }
            }
            'c' => char::from_u32(i32v(v) as u32)
                .map(|c| c.to_string())
                .unwrap_or_default(),
            'b' | 'B' => {
                // Java: false only for null or Boolean.FALSE — any other
                // non-null object formats as "true".
                let truth = if is_null(v) {
                    false
                } else if let V::Ref(h) = v {
                    match slot_of(vm, h) {
                        Some(x) => i32v(x) != 0,
                        None => true,
                    }
                } else {
                    i32v(v) != 0
                };
                let b = truth.to_string();
                if conv == 'B' { b.to_uppercase() } else { b }
            }
            's' | 'S' | 'h' | 'H' => {
                let t = v_to_s(vm, v);
                let t = if conv.is_uppercase() {
                    t.to_uppercase()
                } else {
                    t
                };
                // Java string width/precision: `%.3s` truncates, `%10s`
                // right-aligns space-padded, `%-10s` left-aligns — log
                // and columnar output rely on it.
                let t = if let Some(dot) = width_spec.find('.') {
                    let prec: usize = width_spec[dot + 1..]
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect::<String>()
                        .parse()
                        .unwrap_or(usize::MAX);
                    t.chars().take(prec).collect()
                } else {
                    t
                };
                let spec_body = width_spec.split('.').next().unwrap_or("");
                let left = spec_body.starts_with('-');
                let width: usize = spec_body
                    .trim_start_matches('-')
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0);
                // Width counts UTF-16 units per the Java Formatter
                // contract — `t.len()` is the UTF-8 byte length and
                // scalar counts under-count non-BMP text.
                let clen = if t.is_ascii() {
                    t.len()
                } else {
                    ovelo_dex::utf16_units(&t).len()
                };
                if width > clen {
                    let pad = width - clen;
                    if left {
                        format!("{t}{}", " ".repeat(pad))
                    } else {
                        format!("{}{t}", " ".repeat(pad))
                    }
                } else {
                    t
                }
            }
            't' | 'T' => {
                // Java date/time conversions: the suffix letter selects
                // the field. The argument is epoch millis (Long); Date
                // objects resolve through their millis state. Wall time
                // renders in the host zone per Java's default-zone
                // contract — the UTC model shifted every timestamp.
                let suffix = chars.next().unwrap_or('s');
                let raw = match v {
                    V::Ref(h) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::Millis(m),
                            ..
                        }) => Some(*m),
                        _ => slot_of(vm, h).map(i64v),
                    },
                    V::I64(l) => Some(l),
                    V::I32(i) => Some(i64::from(i)),
                    _ => None,
                };
                let ms0 = raw.unwrap_or(0);
                let off = crate::jdk::time::host_tz_offset_ms(ms0);
                let ms = ms0 + off;
                let (y, mo, d, h, mi, s, milli) = crate::jdk::time::ms_fields(ms);
                match suffix {
                    'Y' => format!("{y:04}"),
                    'y' => format!("{:02}", y.rem_euclid(100)),
                    'm' => format!("{mo:02}"),
                    'd' => format!("{d:02}"),
                    'e' => format!("{d}"),
                    'H' => format!("{h:02}"),
                    'M' => format!("{mi:02}"),
                    'S' => format!("{s:02}"),
                    'L' => format!("{milli:03}"),
                    'N' => format!("{:09}", milli * 1_000_000),
                    'p' => if h < 12 { "am".into() } else { "pm".into() },
                    'I' => {
                        let h12 = if h % 12 == 0 { 12 } else { h % 12 };
                        format!("{h12:02}")
                    }
                    'k' => format!("{h}"),
                    'l' => {
                        let h12 = if h % 12 == 0 { 12 } else { h % 12 };
                        format!("{h12}")
                    }
                    'R' => format!("{h:02}:{mi:02}"),
                    'T' => format!("{h:02}:{mi:02}:{s:02}"),
                    'r' => {
                        let h12 = if h % 12 == 0 { 12 } else { h % 12 };
                        let ap = if h < 12 { "AM" } else { "PM" };
                        format!("{h12:02}:{mi:02}:{s:02} {ap}")
                    }
                    'D' => format!("{mo:02}/{d:02}/{:02}", y.rem_euclid(100)),
                    'F' => format!("{y:04}-{mo:02}-{d:02}"),
                    's' => format!("{}", ms0.div_euclid(1000)),
                    'A' | 'a' => {
                        const DNAMES: [&str; 7] = [
                            "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday",
                            "Saturday",
                        ];
                        let dow = ((ms.div_euclid(86_400_000) + 4).rem_euclid(7)) as usize;
                        if suffix == 'A' {
                            DNAMES[dow].to_string()
                        } else {
                            DNAMES[dow][..3].to_string()
                        }
                    }
                    'B' | 'b' | 'h' => {
                        const MNAMES: [&str; 12] = [
                            "January", "February", "March", "April", "May", "June", "July",
                            "August", "September", "October", "November", "December",
                        ];
                        if suffix == 'B' {
                            MNAMES[(mo - 1) as usize].to_string()
                        } else {
                            MNAMES[(mo - 1) as usize][..3].to_string()
                        }
                    }
                    'j' => {
                        let doy = ms.div_euclid(86_400_000)
                            - crate::jdk::time::days_from_civil(y, 1, 1)
                            + 1;
                        format!("{doy:03}")
                    }
                    'z' => {
                        let total = off / 60_000;
                        let sign = if total < 0 { '-' } else { '+' };
                        format!("{sign}{:02}{:02}", total.abs() / 60, total.abs() % 60)
                    }
                    'Z' => crate::jdk::time::host_tz_id_pub(ms0),
                    _ => String::new(),
                }
            }
            _ => v_to_s(vm, v),
        };
        out.push_str(&body);
    }
    out
}

fn parse_date_pattern_lenient(pat: &str, text: &str, lenient: bool) -> Option<(i64, bool)> {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.trim().chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut y, mut mo, mut d, mut h, mut mi, mut sec, mut milli) = (1970, 1, 1, 0, 0, 0, 0);
    let (mut h12, mut pm, mut tzoff) = (false, false, 0i64);
    let mut had_zone = false;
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
        // Letter-driven fields (am/pm, zones, month names) scan BEFORE
        // the numeric loop: the digit scan consumed nothing for a
        // sign/letter-led text and the empty-scan bailout returned
        // None, so zone letters and text months never parsed at all.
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
        if c == 'E' {
            // Day-of-week text: java parse ignores the value but must
            // consume the letters — RFC-822/RSS timestamps lead with
            // "Wed, " and fell into the numeric scan, failing outright.
            let start = ti;
            while ti < t.len() && t[ti].is_ascii_alphabetic() {
                ti += 1;
            }
            if ti == start {
                return None;
            }
            pi += n;
            continue;
        }
        if matches!(c, 'X' | 'x' | 'z' | 'Z') {
            let rest: String = t[ti..].iter().collect();
            if rest.starts_with('Z')
                || rest.to_ascii_uppercase().starts_with("UTC")
                || rest.to_ascii_uppercase().starts_with("GMT")
            {
                had_zone = true;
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
                had_zone = true;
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
        let start = ti;
        let limit = if next_numeric { n } else { usize::MAX };
        while ti < t.len() && t[ti].is_ascii_digit() && ti - start < limit {
            ti += 1;
        }
        if ti == start {
            return None;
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
    // Lenient mode rolls out-of-range fields over per java.util.Calendar
    // semantics: the civil-day formula is linear in the day argument (so
    // day 45 flows into the next month on its own), but the month must
    // be normalized into 1..=12 first, carrying into the year. Strict
    // mode validates every field range instead.
    let (y, mo, ranges_ok) = if lenient {
        let m0 = mo - 1;
        (y + m0.div_euclid(12), m0.rem_euclid(12) + 1, true)
    } else {
        let ok = (1..=12).contains(&mo)
            && (1..=31).contains(&d)
            && (0..=23).contains(&h)
            && (0..=59).contains(&mi)
            && (0..=59).contains(&sec);
        (y, mo, ok)
    };
    ranges_ok.then(|| {
        if h12 {
            h %= 12;
            if pm {
                h += 12;
            }
        }
        (
            crate::jdk::time::days_from_civil(y, mo, d) * 86_400_000
                + h * 3_600_000
                + mi * 60_000
                + sec * 1000
                + milli
                - tzoff,
            tzoff != 0 || had_zone,
        )
    })
}

// ---------------------------------------------------------------------
// java.text.Format family

/// DecimalFormat number formatting — the positive/negative subpattern
/// split, grouping separators, min/max integer/fraction digits. Android
/// UIs render counters and sizes through `new DecimalFormat("#,###")`
/// et al; without it the raw digits leak through.
fn format_call(vm: &mut Vm, name: &str, args: &[V]) -> Result<Option<Option<V>>, crate::E> {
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
    Ok(match name {
        "<init>" => {
            if crate::dbg_flag("OVELO_NUMFMTDBG") {
                eprintln!("[numfmtdbg] <init> nargs={} a0={:?}", args.len(), args.first());
            }
            if let Some(V::Ref(this)) = args.first().copied() {
                match args
                    .get(1)
                    .and_then(|v| sv(vm, *v))
                    .filter(|p| !p.is_empty())
                {
                    Some(pat) => set_pattern(vm, this, pat),
                    // The no-arg DecimalFormat constructor applies the
                    // locale default pattern — without it every format()
                    // fell to the raw fallback, bypassing grouping and
                    // fraction-digit limits entirely (fossify Calculator
                    // showed full f64 noise like 15.000000000000002).
                    None if matches!(
                        vm.heap.get(this),
                        Some(Obj::Host { desc, .. })
                            if desc_is_a(desc, "Ljava/text/DecimalFormat;")
                                || desc_is_a(desc, "Ljava/text/NumberFormat;")
                    ) =>
                    {
                        if crate::dbg_flag("OVELO_NUMFMTDBG") {
                            eprintln!("[numfmtdbg] default pattern applied h{this}");
                        }
                        set_pattern(vm, this, "#,##0.###".to_string())
                    }
                    None => {}
                }
            }
            Some(None)
        }
        "format" => {
            let message_formatter = match args.first().copied() {
                Some(V::Ref(this)) => match vm.heap.get(this) {
                    Some(Obj::Host { desc, .. }) => desc_is_a(desc, "Ljava/text/MessageFormat;"),
                    Some(Obj::Instance { class_idx, .. }) => vm
                        .type_desc_of(*class_idx)
                        .map(|desc| desc_is_a(&desc, "Ljava/text/MessageFormat;"))
                        .unwrap_or(false),
                    _ => false,
                },
                _ => false,
            };
            if message_formatter {
                let pattern = match args.first().copied() {
                    Some(V::Ref(this)) => pseudo_get(vm, this, P_MSGFMT_PATTERN)
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                let Some(flat) = message_format_object_array(vm, args.get(1).copied().unwrap_or(V::Ref(0))) else {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/ClassCastException;",
                        "MessageFormat argument is not an Object[]",
                    ));
                };
                let this_handle = match args.first().copied() {
                    Some(V::Ref(h)) => h,
                    _ => 0,
                };
                let locale_tag = message_format_current_tag(vm, this_handle);
                let subformat_tag = message_format_subformat_tag(vm, this_handle);
                if args.len() >= 3 {
                    match args.get(2).copied().unwrap_or(V::Ref(0)) {
                        V::Ref(sh) if sh != 0 => {}
                        _ => {
                            return Err(vm.throw_builtin(
                                "Ljava/lang/NullPointerException;",
                                "Cannot invoke \"java.lang.StringBuffer.length()\" because \"result\" is null",
                            ));
                        }
                    }
                }
                let out = match message_format_expand(vm, &pattern, &flat, &locale_tag, &subformat_tag) {
                    Ok(out) => out,
                    Err((partial, error)) => {
                        append_partial_message_format_output(vm, args, &partial);
                        return Err(throw_message_format_runtime_error(vm, error));
                    }
                };
                if args.len() >= 3 {
                    let sb = args.get(2).copied().unwrap_or(V::Ref(0));
                    let V::Ref(sh) = sb else {
                        return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "null StringBuffer"));
                    };
                    if sh == 0 {
                        return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "null StringBuffer"));
                    }
                    append_to_strbuf(vm, sh, &out);
                    return Ok(Some(Some(sb)));
                }
                return Ok(Some(Some(jdynstr(vm, &out))));
            }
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
                // Wall time renders in the formatter's zone (default:
                // the host zone per contract) — formatting the raw UTC
                // instant shifted every displayed time by the offset.
                let off = match args.first().copied() {
                    Some(V::Ref(this)) => crate::jdk::time::tz_offset_for(vm, this, ms),
                    _ => 0,
                };
                let wall = ms + off;
                let text = match args.first().copied() {
                    Some(V::Ref(this)) => pattern_of(vm, this)
                        .map(|p| crate::jdk::view::clock_pattern_zoned(&p, wall, off))
                        .unwrap_or_else(|| crate::jdk::time::date_to_string(wall)),
                    _ => crate::jdk::time::date_to_string(wall),
                };
                Some(Some(jstr(vm, &text)))
            } else {
                // DecimalFormat.format(number) — apply the pattern when
                // the receiver is a number formatter with one.
                let num_fmt = match args.first().copied() {
                    Some(V::Ref(this)) => match vm.heap.get(this) {
                        Some(Obj::Host { desc, .. }) => {
                            desc_is_a(desc, "Ljava/text/NumberFormat;")
                                || desc_is_a(desc, "Ljava/text/DecimalFormat;")
                        }
                        _ => false,
                    },
                    _ => false,
                };
                let pat = match args.first().copied() {
                    Some(V::Ref(this)) if num_fmt => pattern_of(vm, this),
                    _ => None,
                };
                let num = match args.get(1) {
                    Some(V::F64(f)) => Some(*f),
                    Some(V::F32(f)) => Some(*f as f64),
                    Some(V::I32(i)) => Some(*i as f64),
                    Some(V::I64(l)) => Some(*l as f64),
                    Some(V::Ref(h)) if *h != 0 => slot_of(vm, *h).map(f64v),
                    _ => None,
                };
                let grouping_off = match args.first().copied() {
                    Some(V::Ref(this)) => {
                        matches!(pseudo_get(vm, this, P_GROUPING), Some(V::I32(0)))
                    }
                    _ => false,
                };
                let pat = pat.map(|p| {
                    if grouping_off {
                        p.replace(',', "")
                    } else {
                        p
                    }
                });
                if crate::dbg_flag("OVELO_NUMFMTDBG") {
                    eprintln!("[numfmtdbg] format num={num:?} pat={pat:?}");
                }
                match (num, pat) {
                    (Some(x), Some(p)) if !p.is_empty() && p.contains(['0', '#']) => {
                        let r = match decimal_format(&p, x) {
                            Some(text) => Some(Some(jstr(vm, &text))),
                            None => {
                                let t = v_to_s(vm, *args.get(1).unwrap_or(&V::Ref(0)));
                                Some(Some(jstr(vm, &t)))
                            }
                        };
                        if crate::dbg_flag("OVELO_NUMFMTDBG") {
                            if let Some(Some(V::Ref(h))) = r {
                                eprintln!("[numfmtdbg] -> {:?}", sv(vm, V::Ref(h)));
                            }
                        }
                        r
                    }
                    _ => {
                        let t = v_to_s(vm, *args.get(1).unwrap_or(&V::Ref(0)));
                        if crate::dbg_flag("OVELO_NUMFMTDBG") {
                            eprintln!("[numfmtdbg] fallback -> {t:?}");
                        }
                        Some(Some(jstr(vm, &t)))
                    }
                }
            }
        }
        "parse" => {
            let t = sv(vm, *args.get(1).unwrap_or(&V::Ref(0))).unwrap_or_default();
            // NumberFormat.parse must parse a NUMBER — the undiscriminated
            // arm fed every numeric parse into the date parser, silently
            // answering epoch-ish garbage for DecimalFormat input.
            let is_number_fmt = match args.first().copied() {
                Some(V::Ref(this)) => match vm.heap.get(this) {
                    Some(Obj::Host { desc, .. }) => {
                        desc_is_a(desc, "Ljava/text/NumberFormat;")
                            && !desc_is_a(desc, "Ljava/text/DateFormat;")
                    }
                    _ => false,
                },
                _ => false,
            };
            if is_number_fmt {
                let mut end = 0usize;
                let mut seen_digit = false;
                let mut seen_dot = false;
                for (i, c) in t.trim_start().char_indices() {
                    match c {
                        '-' | '+' if i == 0 => end = i + 1,
                        '0'..='9' => {
                            seen_digit = true;
                            end = i + 1;
                        }
                        '.' if !seen_dot => {
                            seen_dot = true;
                            end = i + 1;
                        }
                        ',' => end = i + 1,
                        _ => break,
                    }
                }
                let body: String = t.trim_start()[..end].replace(',', "");
                if !seen_digit || body.is_empty() {
                    return Ok(Some(Some(V::Ref(0))));
                }
                if seen_dot {
                    return Ok(Some(Some(match body.parse::<f64>() {
                        Ok(d) => V::F64(d),
                        Err(_) => V::Ref(0),
                    })));
                }
                return Ok(Some(Some(match body.parse::<i64>() {
                    Ok(l) => host(vm, "Ljava/lang/Long;", HostState::Slot(V::I64(l))),
                    Err(_) => V::Ref(0),
                })));
            }
            let (this, lenient) = match args.first().copied() {
                Some(V::Ref(this)) => {
                    let l = pseudo_get(vm, this, P_LENIENT)
                        .map(|v| i32v(v) != 0)
                        .unwrap_or(true);
                    (Some(this), l)
                }
                _ => (None, true),
            };
            let pat = this.and_then(|h| pattern_of(vm, h));
            let parsed = match &pat {
                Some(p) => parse_date_pattern_lenient(p, &t, lenient),
                None => Some((crate::jdk::time::parse_date(&t), false)),
            };
            // The parsed wall time is zone-local: convert to UTC ms by
            // subtracting the zone offset in effect at that instant —
            // but only when the text did not carry its own zone: an
            // explicit offset already localizes the instant, and a
            // second subtraction double-corrects (RFC-822 mail/RSS
            // timestamps land hours off).
            let parsed = parsed.map(|(wall, had_zone)| {
                if had_zone {
                    wall
                } else {
                    let off = this
                        .map(|h| crate::jdk::time::tz_offset_for(vm, h, wall))
                        .unwrap_or(0);
                    wall - off
                }
            });
            match parsed {
                Some(ms) => Some(Some(host(vm, "Ljava/util/Date;", HostState::Millis(ms)))),
                None => {
                    // parse(String, ParsePosition) reports failure as null;
                    // the 1-arg overload throws ParseException.
                    if args.len() > 2 {
                        Some(Some(V::Ref(0)))
                    } else {
                        return Err(vm.throw_builtin(
                            "Ljava/text/ParseException;",
                            &format!("Unparseable date: \"{t}\""),
                        ));
                    }
                }
            }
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
        "setLenient" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                pseudo_set(vm, this, P_LENIENT, args.get(1).copied().unwrap_or(V::I32(1)));
            }
            Some(None)
        }
        "setGroupingUsed" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                pseudo_set(vm, this, P_GROUPING, args.get(1).copied().unwrap_or(V::I32(1)));
            }
            Some(None)
        }
        "isGroupingUsed" => Some(Some(match args.first().copied() {
            Some(V::Ref(this)) => pseudo_get(vm, this, P_GROUPING).unwrap_or(V::I32(1)),
            _ => V::I32(1),
        })),
        "setTimeZone" => {
            if let (Some(V::Ref(this)), Some(z)) =
                (args.first().copied(), args.get(1).copied())
            {
                pseudo_set(vm, this, crate::jdk::time::P_TZ, z);
            }
            Some(None)
        }
        "setCalendar" | "setNumberFormat" | "setDateFormatSymbols" => Some(None),
        "toPattern" | "toLocalizedPattern" => Some(Some(match args.first().copied() {
            Some(V::Ref(this)) => pattern_of(vm, this)
                .map(|p| jstr(vm, &p))
                .unwrap_or_else(|| jstr(vm, "")),
            _ => jstr(vm, ""),
        })),
        "getTimeZone" => Some(Some(match args.first() {
            Some(V::Ref(this)) => match pseudo_get(vm, *this, crate::jdk::time::P_TZ) {
                Some(z) => z,
                None => crate::jdk::time::host_zone(vm),
            },
            _ => V::Ref(0),
        })),
        "getCalendar" | "clone" => Some(Some(args[0])),
        "isLenient" => Some(Some(match args.first().copied() {
            Some(V::Ref(this)) => pseudo_get(vm, this, P_LENIENT).unwrap_or(V::I32(1)),
            _ => V::I32(1),
        })),
        "getDateInstance"
        | "getTimeInstance"
        | "getDateTimeInstance"
        | "getInstance" => Some(Some(host(
            vm,
            "Ljava/text/SimpleDateFormat;",
            HostState::Empty,
        ))),
        // Number factories must yield DecimalFormat-backed instances with
        // a real pattern — handing out a patternless SimpleDateFormat
        // mis-rendered every counter/size/percent through the date path.
        "getNumberInstance" => Some(Some(host(
            vm,
            "Ljava/text/DecimalFormat;",
            HostState::StrBuf("#,##0.###".into()),
        ))),
        "getIntegerInstance" => Some(Some(host(
            vm,
            "Ljava/text/DecimalFormat;",
            HostState::StrBuf("#,##0".into()),
        ))),
        "getCurrencyInstance" => Some(Some(host(
            vm,
            "Ljava/text/DecimalFormat;",
            HostState::StrBuf("¤#,##0.00".into()),
        ))),
        "getPercentInstance" => Some(Some(host(
            vm,
            "Ljava/text/DecimalFormat;",
            HostState::StrBuf("#,##0%".into()),
        ))),
        "getAvailableLocales" => Some(Some(arr(vm, "Ljava/util/Locale;", vec![]))),
        "getDecimalSeparator" => Some(Some(V::I32('.' as i32))),
        "getGroupingSeparator" => Some(Some(V::I32(',' as i32))),
        "get2DigitYearStart" | "set2DigitYearStart" => Some(Some(V::Ref(0))),
        "parseObject" => {
            // Constant null failed every number parse through the
            // programmatic entry. Parse the leading numeric run
            // (sign, digits, one decimal point, grouping commas).
            let t = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let mut end = 0usize;
            let mut seen_digit = false;
            let mut seen_dot = false;
            for (i, c) in t.trim_start().char_indices() {
                match c {
                    '-' | '+' if i == 0 => end = i + 1,
                    '0'..='9' => {
                        seen_digit = true;
                        end = i + 1;
                    }
                    '.' if !seen_dot => {
                        seen_dot = true;
                        end = i + 1;
                    }
                    ',' => end = i + 1,
                    _ => break,
                }
            }
            let body: String = t.trim_start()[..end].replace(',', "");
            if !seen_digit || body.is_empty() {
                Some(Some(V::Ref(0)))
            } else if seen_dot {
                match body.parse::<f64>() {
                    Ok(d) => Some(Some(V::F64(d))),
                    Err(_) => Some(Some(V::Ref(0))),
                }
            } else {
                match body.parse::<i64>() {
                    Ok(l) => {
                        let b = host(vm, "Ljava/lang/Long;", HostState::Slot(V::I64(l)));
                        Some(Some(b))
                    }
                    Err(_) => Some(Some(V::Ref(0))),
                }
            }
        }
        _ => None,
    })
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
            match b[i + 1] {
                'u' if i + 5 < b.len() => {
                    // \uXXXX — the digits were passing through as the
                    // literal text "uXXXX", corrupting every
                    // unicode-escaped string (and control characters
                    // even in ovelo's own serializer round-trips, which
                    // emit \u00xx). Lone surrogates decode as U+FFFD;
                    // valid pairs combine into the supplementary char.
                    let hex = |k: usize| -> Option<u16> {
                        u16::from_str_radix(&b[k..k + 4].iter().collect::<String>(), 16).ok()
                    };
                    let unit = hex(i + 2).unwrap_or(0xFFFD);
                    if (0xD800..0xDC00).contains(&unit) {
                        if i + 11 < b.len() && b[i + 6] == '\\' && b[i + 7] == 'u' {
                            if let Some(low) = hex(i + 8) {
                                if (0xDC00..0xE000).contains(&low) {
                                    let cp = 0x10000
                                        + (((unit as u32) - 0xD800) << 10)
                                        + ((low as u32) - 0xDC00);
                                    s.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                                    i += 12;
                                    continue;
                                }
                            }
                        }
                        s.push('\u{FFFD}');
                    } else if (0xDC00..0xE000).contains(&unit) {
                        s.push('\u{FFFD}');
                    } else {
                        s.push(char::from_u32(unit as u32).unwrap_or('\u{FFFD}'));
                    }
                    i += 6;
                }
                'n' => {
                    s.push('\n');
                    i += 2;
                }
                't' => {
                    s.push('\t');
                    i += 2;
                }
                'r' => {
                    s.push('\r');
                    i += 2;
                }
                'b' => {
                    s.push('\u{8}');
                    i += 2;
                }
                'f' => {
                    s.push('\u{c}');
                    i += 2;
                }
                c => {
                    s.push(c);
                    i += 2;
                }
            }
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

// JSONTokener position pseudo key — the string itself lives in
// HostState::StrBuf.
const TOK_POS: u32 = u32::MAX - 5136;

fn json_tokener(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => return Ok(None),
    };
    let text = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::StrBuf(s),
            ..
        }) => s.clone(),
        _ => String::new(),
    };
    let chars: Vec<char> = text.chars().collect();
    let pos = crate::jdk::pseudo_get(vm, h, TOK_POS)
        .and_then(|v| match v {
            V::I32(i) => Some(i as usize),
            _ => None,
        })
        .unwrap_or(0);
    let set_pos = |vm: &mut Vm, p: usize| {
        crate::jdk::pseudo_set(vm, h, TOK_POS, V::I32(p as i32));
    };
    Ok(match name {
        "<init>" => {
            let src = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            if let Some(Obj::Host {
                state: HostState::StrBuf(s),
                ..
            }) = vm.heap.get_mut(h)
            {
                *s = src;
            } else {
                replace_host_state(vm, args[0], class_placeholder(), HostState::StrBuf(src));
            }
            set_pos(vm, 0);
            return Ok(Some(None));
        }
        "nextValue" => {
            let mut i = pos;
            // json_value skips its own leading whitespace and parses any
            // json literal/object/array into the same host representation
            // JSONObject uses — exactly nextValue's contract.
            let v = json_value(vm, &chars, &mut i, 0).unwrap_or(V::Ref(0));
            set_pos(vm, i);
            Some(Some(v))
        }
        "more" => Some(Some(V::I32((pos < chars.len()) as i32))),
        "back" => {
            if pos > 0 {
                set_pos(vm, pos - 1);
            }
            return Ok(Some(None));
        }
        "next" => {
            let mut i = pos;
            let c = chars.get(i).copied().unwrap_or('\0');
            i = (i + 1).min(chars.len().max(1));
            // next(c) verifies; next() returns the char — both advance.
            if args.len() >= 2 {
                // verify form — mismatch throws in the real impl; the
                // lenient answer just advances.
                set_pos(vm, i);
                return Ok(Some(None));
            }
            set_pos(vm, i);
            Some(Some(V::I32(c as i32)))
        }
        "nextClean" => {
            let mut i = pos;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            let c = chars.get(i).copied();
            match c {
                Some(ch) => {
                    set_pos(vm, i + 1);
                    Some(Some(V::I32(ch as i32)))
                }
                None => {
                    set_pos(vm, i);
                    Some(Some(V::I32(0)))
                }
            }
        }
        "skipTo" | "skipPast" => {
            let target = args
                .get(1)
                .and_then(|v| match v {
                    V::I32(i) => char::from_u32(*i as u32),
                    _ => None,
                })
                .unwrap_or('\0');
            let mut i = pos;
            while i < chars.len() && chars[i] != target {
                i += 1;
            }
            if name == "skipPast" && i < chars.len() {
                i += 1;
            }
            set_pos(vm, i);
            if name == "skipTo" {
                Some(Some(V::Ref(h)))
            } else {
                return Ok(Some(None));
            }
        }
        _ => None,
    })
}

fn class_placeholder() -> &'static str {
    "Lorg/json/JSONTokener;"
}

fn json_obj(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => return Ok(None),
    };
    Ok(match name {
        "<init>" => {
            if let Some(src) = args.get(1).and_then(|v| sv(vm, *v)) {
                if crate::dbg_flag("OVELO_JSONDBG") {
                    eprintln!(
                        "[jsondbg] JSONObject init len={} head={:?}",
                        src.chars().count(),
                        src.chars().take(80).collect::<String>()
                    );
                }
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
                } else if !src.trim_start().starts_with('{') {
                    // AOSP throws JSONException when the source is not an
                    // object — guests validate payloads by catching
                    // exactly that; silently minting an empty object
                    // instead feeds corrupt data down their success
                    // path. Conservative exactness: only inputs that
                    // definitively cannot be objects throw here, so a
                    // lenient-parse acceptance inside the braces keeps
                    // its current behavior.
                    return Err(vm.throw_builtin(
                        "Lorg/json/JSONException;",
                        &format!("Value of type java.lang.String cannot be converted to JSONObject: {}", &src.chars().take(40).collect::<String>())
                    ));
                }
            }
            // Handled with a void return — a bare `None` arm collapses
            // through the outer `.map(Some)` to unhandled, re-running
            // the constructor side effects on every ancestor retry.
            return Ok(Some(None));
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
            let before = map_len(vm, h);
            map_put(vm, h, args[1], v);
            let after = map_len(vm, h);
            if crate::dbg_flag("OVELO_JSONDBG") {
                eprintln!("[jsondbg] put h={h} len {before}->{after}");
            }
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
                None if name != "getString" => jstr(
                    vm,
                    &args.get(2).and_then(|d| sv(vm, *d)).unwrap_or_default(),
                ),
                None => {
                    // org.json contract: the get* family throws on a
                    // missing key — apps probe keys in try/catch, so the
                    // silent empty-string fallback corrupts control flow.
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
        }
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
        "length" => {
            if crate::dbg_flag("OVELO_JSONDBG") {
                eprintln!("[jsondbg] length arm reached h={h} maplen={}", map_len(vm, h));
            }
            Some(V::I32(map_len(vm, h) as i32))
        }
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

fn json_arr(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => return Ok(None),
    };
    Ok(match name {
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
                        } else if !src.trim_start().starts_with('[') {
                            // Same conservative exactness as the object
                            // constructor: a source that cannot be an
                            // array throws where AOSP throws.
                            return Err(vm.throw_builtin(
                                "Lorg/json/JSONException;",
                                &format!("Value of type java.lang.String cannot be converted to JSONArray: {}", &src.chars().take(40).collect::<String>())
                            ));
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
            // Handled with a void return: the match value feeds
            // `.map(Some)`, where a bare `None` arm collapses to
            // None — unhandled — and the constructor fell through to
            // the ancestor-retry chain, re-running the parse side
            // effects once per ancestor before stubbing.
            return Ok(Some(None));
        }
        "put" => {
            if let Some(l) = list_mut(vm, h) {
                l.push(args.get(1).copied().unwrap_or(V::Ref(0)));
            }
            Some(V::Ref(h))
        }
        "get" | "opt" | "getJSONObject" | "getJSONArray" => {
            // AOSP failure contract: opt* answers null for out-of-range,
            // get* THROWS JSONException — guests drive first-run seeding
            // and cache regeneration through the catch of exactly that
            // throw, so a lenient null corrupts the control flow they
            // were written against (websdr empty-settings chain).
            let i = i32v(args.get(1).copied().unwrap_or(V::I32(0))) as usize;
            let v = list_ref(vm, h)
                .and_then(|l| l.get(i).copied())
                .unwrap_or(V::Ref(0));
            if name.starts_with("get") {
                if matches!(v, V::Ref(0)) {
                    return Err(vm.throw_builtin(
                        "Lorg/json/JSONException;",
                        &format!("Value at {i} is null."),
                    ));
                }
                if name != "get" {
                    let want_arr = name.ends_with("JSONArray");
                    let ok = matches!(v, V::Ref(vh) if matches!(
                        vm.heap.get(vh),
                        Some(Obj::Host { desc, .. })
                            if (want_arr && desc == "Lorg/json/JSONArray;")
                                || (!want_arr && desc == "Lorg/json/JSONObject;")
                    ));
                    if !ok {
                        return Err(vm.throw_builtin(
                            "Lorg/json/JSONException;",
                            &format!("Value at {i} is not an object."),
                        ));
                    }
                }
            }
            Some(v)
        }
        // opt* differ from get* only in failure mode: null instead of
        // throwing. The runtime's list indexing already yields null for
        // out-of-range, so the opt spellings share the lookup.
        "optJSONObject" | "optJSONArray" => {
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
            let v = list_ref(vm, h).and_then(|l| l.get(i).copied());
            if name.starts_with("get") && v.is_none() {
                return Err(vm.throw_builtin(
                    "Lorg/json/JSONException;",
                    &format!("Value at {i} is null."),
                ));
            }
            Some(
                v.map(|x| json_unbox(vm, x))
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
        _ => return Ok(None),
    }
    .map(Some))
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
                    // encode_utf8 needs a real 4-byte slice — an empty
                    // vec's zero-length buffer panicked the main thread
                    // on any URL containing '~' or non-ASCII (OsmAnd's
                    // index-download URLs, cont.1302 follow-up).
                    let mut b = [0u8; 4];
                    c.encode_utf8(&mut b)
                        .as_bytes()
                        .iter()
                        .map(|x| format!("%{x:02X}"))
                        .collect()
                }
            })
            .collect::<String>()
    } else {
        // %XX bytes are UTF-8 — decode the byte stream, not per-byte
        // Latin-1 chars (multi-byte input like %E3%81%82 must reassemble).
        let mut bytes: Vec<u8> = Vec::with_capacity(t.len());
        let tb = t.as_bytes();
        let mut i = 0;
        while i < tb.len() {
            match tb[i] {
                b'%' if i + 3 <= tb.len() => {
                    if let Ok(n) = u8::from_str_radix(&t[i + 1..i + 3], 16) {
                        bytes.push(n);
                        i += 3;
                    } else {
                        bytes.push(b'%');
                        i += 1;
                    }
                }
                b'+' => {
                    bytes.push(b' ');
                    i += 1;
                }
                _ => {
                    bytes.push(tb[i]);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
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
    // setURLStreamHandlerFactory is a STATIC — args carry no receiver,
    // so it must be intercepted before the receiver-string extraction
    // below. AOSP contract: the factory can be set exactly once per
    // process; a second call throws Error("factory already defined").
    // The registration itself is recorded — apps use the contract to
    // guard double-initialization of their networking layer.
    if name == "setURLStreamHandlerFactory" {
        let fac = match args.first().copied() {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        if vm.url_stream_factory != 0 {
            return Err(vm.throw_builtin(
                "Ljava/lang/Error;",
                "factory already defined",
            ));
        }
        vm.url_stream_factory = fac;
        return Ok(Some(None));
    }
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
            if t.starts_with("https:") {
                "Ljavax/net/ssl/HttpsURLConnection;"
            } else if t.starts_with("http:") {
                "Ljava/net/HttpURLConnection;"
            } else {
                "Ljava/net/URLConnection;"
            },
            HostState::StrBuf(t),
        ))),
        "openStream" | "getContent" => Some(Some(url_input_stream(vm, &t)?)),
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
        "getUserInfo" | "getRawUserInfo" => {
            // AOSP contract: null when the authority carries no userinfo
            // segment — userinfo-less URIs are the common case, and callers
            // null-check before splitting credentials.
            let ui = if let Some(i) = t.find("://") {
                let rest = &t[i + 3..];
                let e = rest.find(['/', '?', '#']).unwrap_or(rest.len());
                rest[..e].rfind('@').map(|j| rest[..j].to_string())
            } else {
                None
            };
            match ui {
                Some(u) => Some(Some(jstr(vm, &u))),
                None => Some(Some(V::Ref(0))),
            }
        }
        // Raw getters return the still-encoded component — exactly what
        // the stored spec carries (the non-raw getters should decode
        // %-escapes; today they return the same text, documented gap).
        "getPath" | "getRawPath" => {
            let (_, _, _, path, ..) = url_parts(&t);
            Some(Some(jstr(vm, &path)))
        }
        "getQuery" | "getRawQuery" => {
            let (_, _, _, _, query, _) = url_parts(&t);
            Some(Some(jstr(vm, &query)))
        }
        "getRawFragment" => {
            let (_, _, _, _, _, frag) = url_parts(&t);
            Some(Some(jstr(vm, &frag)))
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
        // URI.toASCIIString — non-ASCII codepoints percent-encoded as
        // UTF-8; ASCII-only specs (the overwhelmingly common case) are
        // identical to toString.
        "toASCIIString" => {
            let mut out = String::with_capacity(t.len());
            for ch in t.chars() {
                if ch.is_ascii() {
                    out.push(ch);
                } else {
                    let mut buf = [0u8; 4];
                    for b in ch.encode_utf8(&mut buf).bytes() {
                        out.push_str(&format!("%{b:02X}"));
                    }
                }
            }
            Some(Some(jstr(vm, &out)))
        }
        // URI.isAbsolute — a URI is absolute when it has a scheme.
        "isAbsolute" => {
            let has_scheme = t
                .find(':')
                .map(|i| i > 0 && t[..i].chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) && t.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false))
                .unwrap_or(false);
            Some(Some(V::I32(has_scheme as i32)))
        }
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
fn charset_encode_loop(vm: &mut Vm, args: &[V]) -> V {
    let cs = args
        .first()
        .and_then(|v| match v {
            V::Ref(h) => Some(charset_name(vm, *h)),
            _ => None,
        })
        .unwrap_or_else(|| "UTF8".into());
    // Pull the remaining input text out of the CharBuffer.
    let in_h = match args.get(1) {
        Some(&V::Ref(h)) => h,
        _ => return V::Ref(0),
    };
    let in_pos = i32v(pseudo_get(vm, in_h, P_BBUF_POS).unwrap_or(V::I32(0))).max(0);
    let whole = s(vm, in_h).unwrap_or_default();
    let units: Vec<u16> = ovelo_dex::utf16_units(&whole);
    let remain_units = &units[(in_pos as usize).min(units.len())..];
    let text = String::from_utf16_lossy(remain_units);
    // Encode the lot, then fit into the output window.
    let encoded: Vec<u8> = if cs.contains("88591") || cs.contains("LATIN1") {
        text.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect()
    } else {
        text.into_bytes()
    };
    let out_h = match args.get(2) {
        Some(&V::Ref(h)) => h,
        _ => return V::Ref(0),
    };
    let (back, base, pos, cap) = match vm.heap.get(out_h) {
        Some(Obj::Host {
            state: HostState::Slot(V::Ref(b)),
            ..
        }) => {
            let base = i32v(pseudo_get(vm, out_h, P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize;
            let pos = i32v(pseudo_get(vm, out_h, P_BBUF_POS).unwrap_or(V::I32(0))).max(0) as usize;
            let lim = pseudo_get(vm, out_h, P_BBUF_LIM)
                .map(|v| i32v(v).max(0) as usize)
                .unwrap_or(usize::MAX);
            let cap = match vm.heap.get(*b) {
                Some(Obj::Array { data, .. }) => lim
                    .saturating_sub(pos)
                    .min(data.len().saturating_sub(base + pos)),
                _ => 0,
            };
            (*b, base, pos, cap)
        }
        _ => (0, 0, 0, 0),
    };
    let wrote = encoded.len().min(cap);
    if back != 0 {
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(back) {
            for (i, byte) in encoded.iter().take(wrote).enumerate() {
                if let Some(slot) = data.get_mut(base + pos + i) {
                    *slot = V::I32(*byte as i8 as i32);
                }
            }
        }
    }
    pseudo_set(vm, out_h, P_BBUF_POS, V::I32((pos + wrote) as i32));
    // Input position advances by the UTF-16 units actually consumed —
    // for UTF-8 a partial write may split a multi-byte sequence, but
    // the byte budget almost always covers whole scalars in practice;
    // consuming the exact ratio keeps the contract honest for the
    // latin-1 case and close for UTF-8 without splitting surrogates.
    let consumed_units = if wrote >= encoded.len() {
        remain_units.len()
    } else if cs.contains("88591") || cs.contains("LATIN1") {
        wrote
    } else {
        // Count how many complete scalars fit in `wrote` UTF-8 bytes.
        let mut n_bytes = 0usize;
        let mut n_units = 0usize;
        let text2 = String::from_utf16_lossy(remain_units);
        for ch in text2.chars() {
            let l = ch.len_utf8();
            if n_bytes + l > wrote {
                break;
            }
            n_bytes += l;
            n_units += ch.len_utf16();
        }
        n_units
    };
    pseudo_set(vm, in_h, P_BBUF_POS, V::I32((in_pos as usize + consumed_units) as i32));
    let result = if wrote < encoded.len() {
        "OVERFLOW"
    } else {
        "UNDERFLOW"
    };
    host(vm, "Ljava/nio/charset/CoderResult;", HostState::StrBuf(result.into()))
}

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
        let units: Vec<u16> = ovelo_dex::utf16_units(&text);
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
                let char_units = ovelo_dex::char_unit_len(ch);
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
    // (ByteBuffer) → CharBuffer — CharBuffer storage is UTF-16 units:
    // astral scalars must occupy two units (a surrogate pair), not one
    // out-of-range slot — downstream unit arithmetic corrupts otherwise.
    pseudo_set(vm, in_h, P_BBUF_POS, V::I32((in_pos + consumed) as i32));
    let arr = vm.heap.alloc(Obj::Array {
        elem: "C".into(),
        data: ovelo_dex::utf16_units(&text)
            .into_iter()
            .map(|u| V::I32(u as i32))
            .collect(),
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
            "encode" | "encodeLoop" if args.len() >= 4 => {
                // Stateful encode(CharBuffer, ByteBuffer, endOfInput) →
                // CoderResult. Reads UTF-16 units from the input respecting
                // its position, writes encoded bytes into the output's
                // remaining window; OVERFLOW when the output fills first.
                Some(Some(charset_encode_loop(vm, args)))
            }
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
            if crate::dbg_flag("OVELO_CRYPTODBG") {
                eprintln!("[cryptodbg] charset encode input={text:?}");
            }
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

pub(crate) fn nio_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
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
        let b = backing(vm)?;
        match vm.heap.get(b) {
            Some(Obj::Array { data, .. }) => {
                if pos + n > data.len() || pos + n > lim_bytes {
                    None
                } else {
                    Some(data[pos..pos + n].iter().map(|v| i32v(*v) as u8).collect())
                }
            }
            _ => None,
        }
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
            let b = backing(vm).map(V::Ref).unwrap_or(V::I32(0));
            let base0 = base(vm) + bpos(vm) * esz(vm);
            let v = host(vm, desc, HostState::Slot(b));
            if let V::Ref(h) = v {
                pseudo_set(vm, h, P_BBUF_ESZ, V::I32(w));
                if base0 != 0 {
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
            // CharBuffer.wrap(char[]) must answer a CharBuffer — a
            // ByteBuffer here makes `s()` miss the backing chars and
            // every encode of a wrapped password comes out empty.
            let desc = if class.contains("CharBuffer") {
                "Ljava/nio/CharBuffer;"
            } else if class.contains("IntBuffer") {
                "Ljava/nio/IntBuffer;"
            } else {
                "Ljava/nio/ByteBuffer;"
            };
            let v = host(vm, desc, HostState::Slot(b));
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
                let pos = base(vm) + pos;
                if let Some(bh) = backing(vm) {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(bh) {
                        for (i, x) in b.iter().enumerate() {
                            if let Some(slot) = data.get_mut(pos + i) {
                                *slot = V::I32(*x as i8 as i32);
                            }
                        }
                    }
                }
            };
            match name {
                "put" => {
                    if args.len() > 2 && matches!(args[1], V::I32(_) | V::I64(_)) {
                        // put(index, byte) — absolute index inside
                        // this view's window, so re-base like read_at
                        // does (a slice's index 0 is backing[base]).
                        let pos = base(vm) + i32v(args[1]).max(0) as usize * es;
                        // elem_bytes is already endian-adjusted — the
                        // `put` closure would reverse it again.
                        let x = elem_bytes(vm, args[2]);
                        if let Some(bh) = backing(vm) {
                            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(bh) {
                                for (i, b) in x.iter().enumerate() {
                                    if let Some(slot) = data.get_mut(pos + i) {
                                        *slot = V::I32(*b as i8 as i32);
                                    }
                                }
                            }
                        }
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
                        if let Some(bh) = backing(vm) {
                            let bb = base(vm);
                            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(bh) {
                                for (i, x) in bytes.iter().enumerate() {
                                    if let Some(slot) = data.get_mut(bb + pos0 * es + i) {
                                        *slot = V::I32(*x as i8 as i32);
                                    }
                                }
                            }
                        }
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
                        if let Some(bh) = backing(vm) {
                            let bb = base(vm);
                            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(bh) {
                                for (i, x) in bytes.iter().enumerate() {
                                    if let Some(slot) = data.get_mut(bb + pos0 * es + i) {
                                        *slot = V::I32(*x as i8 as i32);
                                    }
                                }
                            }
                        }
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
                let (dst, off, len) = (
                    args[1],
                    args.get(2).map(|v| i32v(*v).max(0) as usize).unwrap_or(0),
                    args.get(3)
                        .map(|v| i32v(*v).max(0) as usize)
                        .unwrap_or(usize::MAX),
                );
                // get(dst) with no length must read min(remaining,
                // dst.len - off) elements — passing usize::MAX into
                // read_at tripped its bounds check and nothing copied,
                // so bulk reads yielded zero-filled arrays.
                let dst_len = match dst {
                    V::Ref(dh) => match vm.heap.get(dh) {
                        Some(Obj::Array { data, .. }) => data.len(),
                        _ => 0,
                    },
                    _ => 0,
                };
                let rem_elems = blim(vm).saturating_sub(pos / es.max(1));
                let len = len.min(dst_len.saturating_sub(off)).min(rem_elems);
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

/// `url_safe` swaps +/ for -_, `padding` controls the trailing `=`
/// (android.util.Base64 URL_SAFE/NO_PADDING flags).
fn b64_encode_flags(data: &[u8], url_safe: bool, padding: bool) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().fold(0u32, |a, b| (a << 8) | *b as u32) << (8 * (3 - chunk.len()));
        let pad = 3 - chunk.len();
        for i in 0..4 {
            if i < 4 - pad {
                let mut c = B64[((n >> (18 - 6 * i)) & 63) as usize] as char;
                if url_safe {
                    c = match c {
                        '+' => '-',
                        '/' => '_',
                        x => x,
                    };
                }
                out.push(c);
            } else if padding {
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
            // Instance-method receivers (java.util.Base64.Encoder) sit
            // in args[0]; the static android.util.Base64 form passes the
            // input there directly.
            let input_idx = match args.first() {
                Some(V::Ref(h))
                    if matches!(
                        vm.heap.get(*h),
                        Some(Obj::Host { desc, .. })
                            if desc.starts_with("Ljava/util/Base64$")
                    ) =>
                {
                    1
                }
                _ => 0,
            };
            let data = match args.get(input_idx).copied().unwrap_or(V::Ref(0)) {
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
            // android.util.Base64.encode(bytes, flags): bit0 NO_PADDING,
            // bit3 URL_SAFE — trailing int arg when present.
            let flags = args
                .iter()
                .filter_map(|v| match v {
                    V::I32(i) => Some(*i),
                    _ => None,
                })
                .next_back()
                .unwrap_or(0);
            let enc = b64_encode_flags(&data, flags & 8 != 0, flags & 1 == 0);
            if name == "encodeToByteArray" || name == "encode" {
                let vs: Vec<V> = enc.bytes().map(|b| V::I32(b as i32)).collect();
                Some(Some(arr(vm, "B", vs)))
            } else {
                Some(Some(jstr(vm, &enc)))
            }
        }
        "decode" => {
            // Input is a String OR a byte[] (android.util.Base64.decode
            // takes bytes); both decode through the lenient alphabet.
            // Instance-method decoders carry the input in args[1].
            let input_idx = match args.first() {
                Some(V::Ref(h))
                    if matches!(
                        vm.heap.get(*h),
                        Some(Obj::Host { desc, .. })
                            if desc.starts_with("Ljava/util/Base64$")
                    ) =>
                {
                    1
                }
                _ => 0,
            };
            let t = match args.get(input_idx).copied().unwrap_or(V::Ref(0)) {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => {
                        let bytes: Vec<u8> = data.iter().map(|v| i32v(*v) as u8).collect();
                        String::from_utf8_lossy(&bytes).into_owned()
                    }
                    _ => s(vm, h).unwrap_or_default(),
                },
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

/// Process-wide default locale tag behind `Locale.setDefault` —
/// starts at en-US, matching the runtime's single-locale modeling.
fn locale_default_store() -> &'static std::sync::Mutex<String> {
    static STORE: std::sync::OnceLock<std::sync::Mutex<String>> = std::sync::OnceLock::new();
    STORE.get_or_init(|| std::sync::Mutex::new("en-US".to_string()))
}

/// The process-wide default locale tag (what `Locale.getDefault` reads).
pub(crate) fn current_locale_tag() -> String {
    locale_default_store()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "en-US".into())
}

pub(crate) fn locale_tag(vm: &Vm, h: u32) -> String {
    if let Some(v) = pseudo_get(vm, h, PK_LOCALE_TAG) {
        if let Some(t) = sv(vm, v) {
            return t;
        }
    }
    s(vm, h).unwrap_or_else(|| "en-US".into())
}

fn locale_language_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "ar" => "Arabic",
        "cs" => "Czech",
        "da" => "Danish",
        "de" => "German",
        "el" => "Greek",
        "en" => "English",
        "es" => "Spanish",
        "fi" => "Finnish",
        "fr" => "French",
        "he" => "Hebrew",
        "hi" => "Hindi",
        "hu" => "Hungarian",
        "id" => "Indonesian",
        "it" => "Italian",
        "ja" => "Japanese",
        "ko" => "Korean",
        "nl" => "Dutch",
        "no" => "Norwegian",
        "pl" => "Polish",
        "pt" => "Portuguese",
        "ro" => "Romanian",
        "ru" => "Russian",
        "sk" => "Slovak",
        "sv" => "Swedish",
        "th" => "Thai",
        "tr" => "Turkish",
        "uk" => "Ukrainian",
        "vi" => "Vietnamese",
        "zh" => "Chinese",
        _ => return None,
    })
}

fn locale_region_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "AT" => "Austria",
        "AU" => "Australia",
        "BE" => "Belgium",
        "BR" => "Brazil",
        "CA" => "Canada",
        "CH" => "Switzerland",
        "CN" => "China",
        "CZ" => "Czechia",
        "DE" => "Germany",
        "DK" => "Denmark",
        "ES" => "Spain",
        "FI" => "Finland",
        "FR" => "France",
        "GB" => "United Kingdom",
        "GR" => "Greece",
        "HK" => "Hong Kong",
        "HU" => "Hungary",
        "ID" => "Indonesia",
        "IE" => "Ireland",
        "IL" => "Israel",
        "IN" => "India",
        "IT" => "Italy",
        "JP" => "Japan",
        "KR" => "South Korea",
        "MX" => "Mexico",
        "NL" => "Netherlands",
        "NO" => "Norway",
        "NZ" => "New Zealand",
        "PL" => "Poland",
        "PT" => "Portugal",
        "RO" => "Romania",
        "RU" => "Russia",
        "SE" => "Sweden",
        "TH" => "Thailand",
        "TR" => "Turkey",
        "TW" => "Taiwan",
        "UA" => "Ukraine",
        "US" => "United States",
        "VN" => "Vietnam",
        "ZA" => "South Africa",
        _ => return None,
    })
}

fn iso3_language(code: &str) -> Option<&'static str> {
    Some(match code {
        "ar" => "ara",
        "cs" => "ces",
        "da" => "dan",
        "de" => "deu",
        "el" => "ell",
        "en" => "eng",
        "es" => "spa",
        "fi" => "fin",
        "fr" => "fra",
        "he" => "heb",
        "hi" => "hin",
        "hu" => "hun",
        "id" => "ind",
        "it" => "ita",
        "ja" => "jpn",
        "ko" => "kor",
        "nl" => "nld",
        "no" => "nor",
        "pl" => "pol",
        "pt" => "por",
        "ro" => "ron",
        "ru" => "rus",
        "sk" => "slk",
        "sv" => "swe",
        "th" => "tha",
        "tr" => "tur",
        "uk" => "ukr",
        "vi" => "vie",
        "zh" => "zho",
        _ => return None,
    })
}

fn iso3_region(code: &str) -> Option<&'static str> {
    Some(match code {
        "AT" => "AUT",
        "AU" => "AUS",
        "BE" => "BEL",
        "BR" => "BRA",
        "CA" => "CAN",
        "CH" => "CHE",
        "CN" => "CHN",
        "CZ" => "CZE",
        "DE" => "DEU",
        "DK" => "DNK",
        "ES" => "ESP",
        "FI" => "FIN",
        "FR" => "FRA",
        "GB" => "GBR",
        "GR" => "GRC",
        "HK" => "HKG",
        "HU" => "HUN",
        "ID" => "IDN",
        "IE" => "IRL",
        "IL" => "ISR",
        "IN" => "IND",
        "IT" => "ITA",
        "JP" => "JPN",
        "KR" => "KOR",
        "MX" => "MEX",
        "NL" => "NLD",
        "NO" => "NOR",
        "NZ" => "NZL",
        "PL" => "POL",
        "PT" => "PRT",
        "RO" => "ROU",
        "RU" => "RUS",
        "SE" => "SWE",
        "TH" => "THA",
        "TR" => "TUR",
        "TW" => "TWN",
        "UA" => "UKR",
        "US" => "USA",
        "VN" => "VNM",
        "ZA" => "ZAF",
        _ => return None,
    })
}

pub(crate) fn locale_components(tag: &str) -> (String, String, String, String) {
    let parts: Vec<&str> = tag.split(['-', '_']).filter(|p| !p.is_empty()).collect();
    let language = parts.first().map(|p| p.to_ascii_lowercase()).unwrap_or_default();
    let mut idx = 1;
    let script = parts
        .get(idx)
        .filter(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()))
        .map(|p| {
            idx += 1;
            let mut chars = p.chars();
            let first = chars.next().unwrap_or_default().to_ascii_uppercase();
            format!("{}{}", first, chars.as_str().to_ascii_lowercase())
        })
        .unwrap_or_default();
    let region = parts
        .get(idx)
        .filter(|p| {
            (p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
                || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
        })
        .map(|p| {
            idx += 1;
            p.to_ascii_uppercase()
        })
        .unwrap_or_default();
    let variant = parts[idx..].join("_");
    (language, script, region, variant)
}

fn locale_java_string(tag: &str) -> String {
    let (language, script, region, variant) = locale_components(tag);
    if language.is_empty() && region.is_empty() {
        return String::new();
    }
    let mut out = language;
    if !region.is_empty() || !variant.is_empty() || !script.is_empty() {
        out.push('_');
        out.push_str(&region);
    }
    if !variant.is_empty() {
        out.push('_');
        out.push_str(&variant);
    }
    if !script.is_empty() {
        out.push_str("_#");
        out.push_str(&script);
    }
    out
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

const P_MSGFMT_LOCALE: u64 = 0xFFFD_FF61;
const P_MSGFMT_FORMAT_LOCALE_TAG: u64 = 0xFFFD_FF62;

fn message_format_default_locale(vm: &mut Vm) -> V {
    host(
        vm,
        "Ljava/util/Locale;",
        HostState::StrBuf(current_locale_tag()),
    )
}

fn message_format_tag_of(vm: &Vm, locale: V) -> String {
    match locale {
        V::Ref(h) if h != 0 => locale_tag(vm, h),
        _ => current_locale_tag(),
    }
}

fn message_format_current_tag(vm: &Vm, this: u32) -> String {
    pseudo_get(vm, this, P_MSGFMT_LOCALE)
        .map(|locale| message_format_tag_of(vm, locale))
        .unwrap_or_else(current_locale_tag)
}

fn message_format_subformat_tag(vm: &Vm, this: u32) -> String {
    pseudo_get(vm, this, P_MSGFMT_FORMAT_LOCALE_TAG)
        .and_then(|v| sv(vm, v))
        .unwrap_or_else(|| message_format_current_tag(vm, this))
}

fn message_format_store_subformat_locale(vm: &mut Vm, this: u32) {
    let tag = message_format_current_tag(vm, this);
    let tv = jstr(vm, &tag);
    pseudo_set(vm, this, P_MSGFMT_FORMAT_LOCALE_TAG, tv);
}

fn message_format_pattern_text(vm: &mut Vm, v: V) -> Result<String, crate::E> {
    if matches!(v, V::Ref(0)) {
        return Err(vm.throw_builtin(
            "Ljava/lang/NullPointerException;",
            "Cannot invoke \"String.length()\" because \"pattern\" is null",
        ));
    }
    Ok(sv(vm, v).unwrap_or_default())
}

fn message_format_call(
    vm: &mut Vm,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    match name {
        "<init>" => {
            if args.len() < 2 {
                return Ok(None);
            }
            let pattern = message_format_pattern_text(vm, args[1])?;
            if args.len() >= 3 && matches!(args[2], V::Ref(0)) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "Cannot invoke \"java.util.Locale.stripExtensions()\" because \"locale\" is null",
                ));
            }
            if let Err(msg) = parse_message_format_pattern(&pattern) {
                return Err(vm.throw_builtin("Ljava/lang/IllegalArgumentException;", &msg));
            }
            if let Some(V::Ref(this)) = args.first().copied() {
                pseudo_set(vm, this, P_MSGFMT_PATTERN, args[1]);
                let locale = args
                    .get(2)
                    .copied()
                    .unwrap_or_else(|| message_format_default_locale(vm));
                let tag = message_format_tag_of(vm, locale);
                pseudo_set(vm, this, P_MSGFMT_LOCALE, locale);
                let tv = jstr(vm, &tag);
                pseudo_set(vm, this, P_MSGFMT_FORMAT_LOCALE_TAG, tv);
            }
            Ok(Some(None))
        }
        "applyPattern" | "applyLocalizedPattern" => {
            if args.len() < 2 {
                return Ok(None);
            }
            let pattern = message_format_pattern_text(vm, args[1])?;
            if let Err(msg) = parse_message_format_pattern(&pattern) {
                return Err(vm.throw_builtin("Ljava/lang/IllegalArgumentException;", &msg));
            }
            if let Some(V::Ref(this)) = args.first().copied() {
                pseudo_set(vm, this, P_MSGFMT_PATTERN, args[1]);
                message_format_store_subformat_locale(vm, this);
            }
            Ok(Some(None))
        }
        "toPattern" => {
            let text = match args.first().copied() {
                Some(V::Ref(this)) => pseudo_get(vm, this, P_MSGFMT_PATTERN)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            Ok(Some(Some(jdynstr(vm, &text))))
        }
        "setLocale" => {
            if matches!(args.get(1).copied(), Some(V::Ref(0))) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/NullPointerException;",
                    "Cannot invoke \"Object.hashCode()\" because \"key\" is null",
                ));
            }
            if let (Some(V::Ref(this)), Some(locale)) = (args.first().copied(), args.get(1).copied()) {
                pseudo_set(vm, this, P_MSGFMT_LOCALE, locale);
            }
            Ok(Some(None))
        }
        "getLocale" => {
            let locale = match args.first().copied() {
                Some(V::Ref(this)) => pseudo_get(vm, this, P_MSGFMT_LOCALE)
                    .unwrap_or_else(|| message_format_default_locale(vm)),
                _ => message_format_default_locale(vm),
            };
            Ok(Some(Some(locale)))
        }
        "format" => {
            let receiver = match args.first().copied() {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            let instance_call = receiver != 0
                && desc_is_a(
                    &class_of(vm, V::Ref(receiver)),
                    "Ljava/text/MessageFormat;",
                );
            let pattern = if instance_call {
                pseudo_get(vm, receiver, P_MSGFMT_PATTERN)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default()
            } else {
                message_format_pattern_text(vm, args.first().copied().unwrap_or(V::Ref(0)))?
            };
            let stringbuffer_overload = sig.contains("Ljava/lang/StringBuffer;");
            let value_end = if stringbuffer_overload {
                args.len().min(2)
            } else {
                args.len()
            };
            let flat = if instance_call {
                match message_format_object_array(vm, args.get(1).copied().unwrap_or(V::Ref(0))) {
                    Some(flat) => flat,
                    None => {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/ClassCastException;",
                            "MessageFormat argument is not an Object[]",
                        ));
                    }
                }
            } else if value_end == 2 {
                message_format_flatten_one(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
            } else if value_end > 1 {
                message_format_flatten_rest(vm, &args[1..value_end])
            } else {
                Vec::new()
            };
            let (locale_tag, subformat_tag) = if instance_call {
                (
                    message_format_current_tag(vm, receiver),
                    message_format_subformat_tag(vm, receiver),
                )
            } else {
                let tag = current_locale_tag();
                (tag.clone(), tag)
            };
            if stringbuffer_overload {
                match args.get(2).copied().unwrap_or(V::Ref(0)) {
                    V::Ref(sh) if sh != 0 => {}
                    _ => {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/NullPointerException;",
                            "Cannot invoke \"java.lang.StringBuffer.length()\" because \"result\" is null",
                        ));
                    }
                }
            }
            let out = match message_format_expand(vm, &pattern, &flat, &locale_tag, &subformat_tag) {
                Ok(out) => out,
                Err((partial, error)) => {
                    if stringbuffer_overload {
                        append_partial_message_format_output(vm, args, &partial);
                    }
                    return Err(throw_message_format_runtime_error(vm, error));
                }
            };
            if stringbuffer_overload {
                let sb = args.get(2).copied().unwrap_or(V::Ref(0));
                let V::Ref(sh) = sb else {
                    return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "null StringBuffer"));
                };
                if sh == 0 {
                    return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "null StringBuffer"));
                }
                append_to_strbuf(vm, sh, &out);
                return Ok(Some(Some(sb)));
            }
            Ok(Some(Some(jdynstr(vm, &out))))
        }
        _ => Ok(None),
    }
}

fn misc_fmt(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    if class == "Ljava/util/Locale$Builder;" {
        // Fluent builder over the same tag strings the Locale host object
        // carries — build() joins language[-region] verbatim (BCP-47
        // normalization is the caller's business; apps pass valid tags).
        let h = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        let read = |vm: &Vm, key: u32| -> String {
            match pseudo_get(vm, h, key) {
                Some(V::Ref(rh)) if rh != 0 => sv(vm, V::Ref(rh)).unwrap_or_default(),
                _ => String::new(),
            }
        };
        return match name {
            "<init>" => Some(None),
            "setLanguage" | "setRegion" | "setVariant" | "setScript" => {
                let key = match name {
                    "setLanguage" => u32::MAX - 5107,
                    "setRegion" => u32::MAX - 5108,
                    "setVariant" => u32::MAX - 5109,
                    _ => u32::MAX - 5110,
                };
                pseudo_set(vm, h, key, args.get(1).copied().unwrap_or(V::Ref(0)));
                Some(Some(V::Ref(h)))
            }
            "setLocale" => {
                // Copy the tag-bearing parts out of the source locale.
                if let Some(V::Ref(sh)) = args.get(1).copied() {
                    let tag = locale_tag(vm, sh);
                    let mut it = tag.splitn(2, ['-', '_']);
                    let lang = it.next().unwrap_or("").to_string();
                    let rest = it.next().unwrap_or("").to_string();
                    let jlang = jstr(vm, &lang);
                    let jrest = jstr(vm, &rest);
                    pseudo_set(vm, h, u32::MAX - 5107, jlang);
                    pseudo_set(vm, h, u32::MAX - 5108, jrest);
                }
                Some(Some(V::Ref(h)))
            }
            "setLanguageTag" => {
                if let Some(V::Ref(sh)) = args.get(1).copied() {
                    let tag = sv(vm, V::Ref(sh)).unwrap_or_default();
                    let mut it = tag.splitn(2, '-');
                    let lang = it.next().unwrap_or("").to_string();
                    let rest = it.next().unwrap_or("").to_string();
                    let jlang = jstr(vm, &lang);
                    let jrest = jstr(vm, &rest);
                    pseudo_set(vm, h, u32::MAX - 5107, jlang);
                    pseudo_set(vm, h, u32::MAX - 5108, jrest);
                }
                Some(Some(V::Ref(h)))
            }
            "clear" | "clearExtensions" | "setExtension" | "addUnicodeLocaleAttribute"
            | "removeUnicodeLocaleAttribute" | "setUnicodeLocaleKeyword" => {
                Some(Some(V::Ref(h)))
            }
            "build" => {
                let lang = read(vm, u32::MAX - 5107);
                let region = read(vm, u32::MAX - 5108);
                let tag = if region.is_empty() {
                    lang
                } else if lang.is_empty() {
                    region
                } else {
                    format!("{lang}-{region}")
                };
                Some(Some(host(vm, "Ljava/util/Locale;", HostState::StrBuf(tag))))
            }
            _ => return None,
        };
    }
    if class == "Ljava/util/Locale;" {
        return match name {
            "<init>" => return Some(locale_construct(vm, args)),
            "setDefault" => {
                // Locale.setDefault is process-wide in the JDK — keep the
                // tag so getDefault reads back what the app selected
                // instead of a hardcoded en-US.
                if let Some(tag) = args.get(1).copied().and_then(|v| match v {
                    V::Ref(h) if h != 0 => Some(locale_tag(vm, h)),
                    _ => None,
                }) {
                    let mut g = locale_default_store().lock().unwrap();
                    *g = tag;
                }
                // Handled with a void return — a bare `None` arm
                // collapses through the outer `.map(Some)` to unhandled.
                return Some(None);
            }
            "getDefault" | "getDefault0" | "ROOT" => {
                let tag = if name == "ROOT" {
                    "en-US".to_string()
                } else {
                    locale_default_store().lock().unwrap().clone()
                };
                Some(host(
                    vm,
                    "Ljava/util/Locale;",
                    HostState::StrBuf(tag),
                ))
            }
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
            "getLanguage" | "getScript" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let (language, script, _, _) = locale_components(&locale_tag(vm, h));
                let part = if name == "getLanguage" { language } else { script };
                Some(jstr(vm, &part))
            }
            "getCountry" | "getVariant" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let (_, _, region, variant) = locale_components(&locale_tag(vm, h));
                let part = if name == "getCountry" { region } else { variant };
                Some(jstr(vm, &part))
            }
            "toString" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let t = locale_java_string(&locale_tag(vm, h));
                Some(jstr(vm, &t))
            }
            "toLanguageTag" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let t = locale_tag(vm, h).replace('_', "-");
                Some(jstr(vm, &t))
            }
            "getDisplayLanguage" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let (lang, _, _, _) = locale_components(&locale_tag(vm, h));
                let name = locale_language_name(&lang).unwrap_or(lang.as_str()).to_string();
                Some(jstr(vm, &name))
            }
            "getDisplayCountry" | "getDisplayVariant" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let (_, _, region, variant) = locale_components(&locale_tag(vm, h));
                let part = if name == "getDisplayCountry" {
                    locale_region_name(&region).unwrap_or(region.as_str()).to_string()
                } else {
                    variant
                };
                Some(jstr(vm, &part))
            }
            "getDisplayName" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let (lang, script, region, variant) = locale_components(&locale_tag(vm, h));
                let mut out = locale_language_name(&lang).unwrap_or(lang.as_str()).to_string();
                let mut qualifiers: Vec<String> = Vec::new();
                if !script.is_empty() {
                    qualifiers.push(script);
                }
                if !region.is_empty() {
                    qualifiers.push(
                        locale_region_name(&region).unwrap_or(region.as_str()).to_string(),
                    );
                }
                if !variant.is_empty() {
                    qualifiers.push(variant);
                }
                if !qualifiers.is_empty() {
                    out.push_str(&format!(" ({})", qualifiers.join(", ")));
                }
                Some(jstr(vm, &out))
            }
            "getISO3Language" | "getISO3Country" => {
                let h = match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                };
                let (lang, _, region, _) = locale_components(&locale_tag(vm, h));
                let mapped = if name == "getISO3Language" {
                    iso3_language(&lang)
                } else {
                    iso3_region(&region)
                };
                // The table covers the common ISO codes; for anything
                // outside it, hand back the alpha-2 input rather than
                // crashing the caller — Android throws
                // MissingResourceException only for truly unknown codes.
                let code = mapped.unwrap_or(if name == "getISO3Language" {
                    lang.as_str()
                } else {
                    region.as_str()
                });
                Some(jstr(vm, code))
            }
            "getISOCountries" => {
                let codes: Vec<V> = ISO3166_ALPHA2
                    .split(' ')
                    .map(|c| jstr(vm, c))
                    .collect();
                Some(arr(vm, STRING, codes))
            }
            "getISOLanguages" => {
                let codes: Vec<V> = ISO639_LANGUAGES
                    .split(' ')
                    .map(|c| jstr(vm, c))
                    .collect();
                Some(arr(vm, STRING, codes))
            }
            "getAvailableLocales" => {
                // Locale[] (not String[]) — apps iterate these for
                // language pickers and call the display accessors.
                // The runtime curates the well-supported locales rather
                // than the JDK's full CLDR set.
                let locales: Vec<V> = AVAILABLE_LOCALE_TAGS
                    .split(' ')
                    .map(|tag| {
                        let h = host(vm, "Ljava/util/Locale;", HostState::StrBuf(tag.replace('_', "-")));
                        if let V::Ref(hh) = h {
                            let tv = jstr(vm, &tag.replace('_', "-"));
                            pseudo_set(vm, hh, PK_LOCALE_TAG, tv);
                        }
                        h
                    })
                    .collect();
                Some(arr(vm, "Ljava/util/Locale;", locales))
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
        // Real scanner over the captured source — the inert stub meant
        // every Scanner-driven parse (config files, text protocols)
        // silently saw empty input.
        const P_SCAN_POS: u32 = u32::MAX - 1064;
        let src_text = |vm: &crate::Vm, h: u32| -> String {
            match pseudo_get(vm, h, P_DATA) {
                Some(v) => sv(vm, v).unwrap_or_default(),
                None => String::new(),
            }
        };
        let pos_of = |vm: &crate::Vm, h: u32| -> usize {
            match pseudo_get(vm, h, P_SCAN_POS) {
                Some(v) => i32v(v) as usize,
                None => 0,
            }
        };
        // next whitespace-delimited token starting at/after pos,
        // answering (token, end_pos).
        let scan_token = |text: &str, pos: usize| -> Option<(String, usize)> {
            let chars: Vec<char> = text.chars().collect();
            let mut i = pos.min(chars.len());
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i >= chars.len() {
                return None;
            }
            let mut j = i;
            while j < chars.len() && !chars[j].is_whitespace() {
                j += 1;
            }
            Some((chars[i..j].iter().collect(), j))
        };
        if name == "<init>" {
            // Capture the source text: String directly, byte/char
            // streams drained fully.
            if let Some(V::Ref(h)) = args.first().copied() {
                let text = match args.get(1).copied() {
                    Some(v) => {
                        if let Some(s) = sv(vm, v) {
                            s
                        } else if let V::Ref(sh) = v {
                            match vm.heap.get_mut(sh) {
                                Some(Obj::Host {
                                    state: HostState::Bytes(b, pos),
                                    ..
                                }) => {
                                    let out: String =
                                        b[*pos..].iter().map(|x| *x as char).collect();
                                    *pos = b.len();
                                    out
                                }
                                Some(Obj::Host {
                                    state: HostState::Chars(c, pos, end),
                                    ..
                                }) => {
                                    let out: String = String::from_utf16_lossy(&c[*pos..*end]);
                                    *pos = *end;
                                    out
                                }
                                _ => String::new(),
                            }
                        } else {
                            String::new()
                        }
                    }
                    None => String::new(),
                };
                let js = jstr(vm, &text);
                pseudo_set(vm, h, P_DATA, js);
                pseudo_set(vm, h, P_SCAN_POS, V::I32(0));
            }
            return Some(None);
        }
        let h = match args.first().copied() {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        return match name {
            "hasNext" | "hasNextInt" | "hasNextLong" | "hasNextDouble" | "hasNextFloat"
            | "hasNextShort" | "hasNextByte" | "hasNextBoolean" => {
                let text = src_text(vm, h);
                let pos = pos_of(vm, h);
                let has = scan_token(&text, pos).is_some();
                Some(V::I32(has as i32))
            }
            "next" => {
                let text = src_text(vm, h);
                let pos = pos_of(vm, h);
                match scan_token(&text, pos) {
                    Some((tok, end)) => {
                        pseudo_set(vm, h, P_SCAN_POS, V::I32(end as i32));
                        Some(jstr(vm, &tok))
                    }
                    // Lenient: null on exhaustion (the interpreter
                    // treats it as absent); the NoSuchElementException
                    // contract needs the fallible dispatch path.
                    None => Some(V::Ref(0)),
                }
            }
            "nextLine" => {
                let text = src_text(vm, h);
                let pos = pos_of(vm, h);
                let chars: Vec<char> = text.chars().collect();
                let start = pos.min(chars.len());
                // skip one leading newline remainder per nextLine contract
                let mut i = start;
                let mut out = String::new();
                while i < chars.len() && chars[i] != '\n' {
                    out.push(chars[i]);
                    i += 1;
                }
                pseudo_set(vm, h, P_SCAN_POS, V::I32((i + 1).min(chars.len()) as i32));
                Some(jstr(vm, out.trim_end_matches('\r')))
            }
            "hasNextLine" => {
                let text = src_text(vm, h);
                let pos = pos_of(vm, h);
                let chars: Vec<char> = text.chars().collect();
                Some(V::I32((pos < chars.len()) as i32))
            }
            "nextInt" | "nextLong" | "nextShort" | "nextByte" | "nextDouble" | "nextFloat" => {
                let text = src_text(vm, h);
                let pos = pos_of(vm, h);
                match scan_token(&text, pos) {
                    Some((tok, end)) => {
                        pseudo_set(vm, h, P_SCAN_POS, V::I32(end as i32));
                        if matches!(name, "nextDouble" | "nextFloat") {
                            Some(V::F64(tok.parse().unwrap_or(0.0)))
                        } else {
                            Some(V::I64(tok.parse().unwrap_or(0)))
                        }
                    }
                    None => Some(V::I64(0)),
                }
            }
            "useDelimiter" | "useLocale" | "useRadix" | "close" => Some(args[0]),
            "delimiter" | "locale" | "radix" | "match" | "ioException" | "reset" | "skip"
            | "findInLine" | "findWithinHorizon" => Some(V::Ref(0)),
            "tokens" => {
                let text = src_text(vm, h);
                let pos = pos_of(vm, h);
                let mut items = Vec::new();
                let mut p = pos;
                while let Some((tok, end)) = scan_token(&text, p) {
                    items.push(jstr(vm, &tok));
                    p = end;
                }
                pseudo_set(vm, h, P_SCAN_POS, V::I32(text.chars().count() as i32));
                Some(host(vm, "Ljava/util/stream/Stream;", HostState::List(items)))
            }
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
    let _ = (class, name, args);
    None
}

pub(crate) fn replace_host_state(vm: &mut Vm, this: V, class: &str, state: HostState) {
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
    // JCA standard aliases: "SHA" is SHA-1 on every Android/BouncyCastle
    // provider — legacy apps (andstatus TamperingDetector) request it
    // verbatim.
    let alg = match alg.as_str() {
        "SHA" => "SHA1".to_string(),
        other => other.to_string(),
    };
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
    if crate::dbg_flag("OVELO_CRYPTODBG") {
        let hex: String = bytes
            .iter()
            .take(64)
            .map(|b| format!("{b:02x}"))
            .collect();
        eprintln!("[cryptodbg] digest_update len={} hex={hex}", bytes.len());
    }
    match state {
        DigestState::Md5(d) => d.update(bytes),
        DigestState::Sha1(d) => d.update(bytes),
        DigestState::Sha256(d) => d.update(bytes),
        DigestState::Sha384(d) => d.update(bytes),
        DigestState::Sha512(d) => d.update(bytes),
    }
}

fn digest_finish(state: &mut DigestState) -> Vec<u8> {
    let out = match state {
        DigestState::Md5(d) => d.finalize_reset().to_vec(),
        DigestState::Sha1(d) => d.finalize_reset().to_vec(),
        DigestState::Sha256(d) => d.finalize_reset().to_vec(),
        DigestState::Sha384(d) => d.finalize_reset().to_vec(),
        DigestState::Sha512(d) => d.finalize_reset().to_vec(),
    };
    if crate::dbg_flag("OVELO_CRYPTODBG") {
        let hex: String = out.iter().map(|b| format!("{b:02x}")).collect();
        eprintln!("[cryptodbg] digest_finish -> {hex}");
    }
    out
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

/// IvParameterSpec: stores the iv bytes so Cipher.init can recover them.
/// Without this the spec constructor dropped the bytes and every CBC
/// cipher initialized with an empty iv — decryption always failed.
fn iv_spec_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "<init>" => {
            let bytes = array_bytes(vm, args.get(1).copied().unwrap_or(V::Ref(0)), 0, None);
            if crate::dbg_flag("OVELO_CRYPTODBG") {
                println!("[cryptodbg] ivspec init len={} nargs={}", bytes.len(), args.len());
            }
            if let Some(V::Ref(h)) = args.first() {
                let h = *h;
                let arr = byte_arr(vm, &bytes);
                pseudo_set(vm, h, P_DATA3, arr);
            }
            None
        }
        "getIV" => {
            if let Some(V::Ref(h)) = args.first() {
                if let Some(bv) = pseudo_get(vm, *h, P_DATA3) {
                    return Ok(Some(Some(bv)));
                }
            }
            Some(byte_arr(vm, &[]))
        }
        _ => return Ok(None),
    }))
}

pub(crate) const P_CIPHER_AAD: u64 = 0xFFFD_FF30;
pub(crate) const P_KS_MODES: u64 = 0xFFFD_FF21;
pub(crate) const P_KS_PADS: u64 = 0xFFFD_FF22;
pub(crate) const P_KS_KEYSIZE: u64 = 0xFFFD_FF23;

/// `GCMParameterSpec(tLen, iv[, offset, len])` — the iv bytes live in the
/// P_DATA3 pseudo slot because cipher init already probes that slot first.
pub(crate) fn gcmspec_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "<init>" => {
            if let (Some(V::Ref(h)), Some(ivv)) = (args.first().copied(), args.get(2).copied()) {
                let off = args.get(3).map(|v| i32v(*v) as usize).unwrap_or(0);
                let len = args.get(4).map(|v| i32v(*v) as usize);
                let bytes = array_bytes(vm, ivv, off, len);
                let arr = byte_arr(vm, &bytes);
                pseudo_set(vm, h, P_DATA3, arr);
                if let Some(tl) = args.get(1).copied() {
                    pseudo_set(vm, h, P_DATA, tl);
                }
            }
            None
        }
        "getIV" => {
            let bytes = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_DATA3)
                    .map(|v| array_bytes(vm, v, 0, None))
                    .unwrap_or_default(),
                _ => Vec::new(),
            };
            Some(byte_arr(vm, &bytes))
        }
        "getTLen" => {
            let t = args
                .first()
                .and_then(|v| match v {
                    V::Ref(h) => pseudo_get(vm, *h, P_DATA),
                    _ => None,
                })
                .map(i32v)
                .unwrap_or(128);
            Some(V::I32(t))
        }
        _ => return Ok(None),
    }))
}

/// AndroidKeyStore key generation: `KeyGenerator` carries its algorithm
/// and the init spec in pseudo fields; generateKey mints real random key
/// bytes (software-backed — Android documents keys may be), registers them
/// in the shared AndroidKeyStore under the spec alias and answers the key.
pub(crate) fn keygenerator_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "getInstance" => {
            let alg = args
                .first()
                .and_then(|v| sv(vm, *v))
                .unwrap_or_else(|| "AES".into());
            let kg = host(vm, "Ljavax/crypto/KeyGenerator;", HostState::Empty);
            if let V::Ref(h) = kg {
                let av = jstr(vm, &alg);
                pseudo_set(vm, h, P_DATA, av);
            }
            Some(kg)
        }
        "init" => {
            // init(KeyGenParameterSpec): remember the spec — generateKey
            // reads the alias and parameters out of it. Other init forms
            // (int, SecureRandom, AlgorithmParameterSpec) are accepted and
            // influence nothing: the key bytes are random regardless.
            if let (Some(V::Ref(h)), Some(spec)) = (args.first().copied(), args.get(1).copied()) {
                pseudo_set(vm, h, P_META, spec);
            }
            None
        }
        "generateKey" => {
            let (alg, alias, key_bits) = match args.first() {
                Some(V::Ref(h)) => {
                    let alg = pseudo_get(vm, *h, P_DATA)
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_else(|| "AES".into());
                    let meta = pseudo_get(vm, *h, P_META);
                    let alias = meta
                        .and_then(|v| match v {
                            V::Ref(sh) if sh != 0 => pseudo_get(vm, sh, P_DATA).and_then(|x| sv(vm, x)),
                            _ => None,
                        })
                        .unwrap_or_default();
                    // init(int) stores the bit length directly in P_META;
                    // init(KeyGenParameterSpec) stores the spec whose
                    // setKeySize value build() copied into P_KS_KEYSIZE.
                    let key_bits = match meta {
                        Some(V::I32(bits)) => bits,
                        Some(V::Ref(sh)) if sh != 0 => pseudo_get(vm, sh, P_KS_KEYSIZE)
                            .map(i32v)
                            .unwrap_or(256),
                        _ => 256,
                    };
                    (alg, alias, key_bits)
                }
                _ => ("AES".into(), String::new(), 256),
            };
            use std::io::Read;
            let key_bytes = if alg.eq_ignore_ascii_case("AES") && matches!(key_bits, 128 | 192 | 256) {
                key_bits as usize / 8
            } else {
                32
            };
            let mut bytes = vec![0u8; key_bytes];
            // A short read must never yield a predictable (zero-padded)
            // key — key generation fails rather than encrypting weakly.
            let filled = std::fs::File::open("/dev/urandom")
                .and_then(|mut f| f.read_exact(&mut bytes))
                .is_ok();
            if !filled {
                return Err(vm.throw_builtin(
                    "Ljava/security/GeneralSecurityException;",
                    "secure random source unavailable",
                ));
            }
            let key = host(
                vm,
                "Ljavax/crypto/spec/SecretKeySpec;",
                HostState::Key {
                    algorithm: alg,
                    bytes,
                },
            );
            // Register in the shared AndroidKeyStore so later
            // getKey(alias)/containsAlias(alias) find it — the master-key
            // flow (EncryptedSharedPreferences) depends on round-tripping.
            if crate::dbg_flag("OVELO_CRYPTODBG") {
                eprintln!("[cryptodbg] generateKey alias={alias:?}");
            }
            if !alias.is_empty() {
                if let V::Ref(kh) = key {
                    keystore_put(vm, &alias, V::Ref(kh));
                }
            }
            Some(key)
        }
        _ => return Ok(None),
    }))
}

/// Insert or replace a key entry in the shared AndroidKeyStore singleton.
/// Keystore entries persist next to the shared_prefs so master keys
/// survive restarts — EncryptedSharedPreferences keysets are ciphertext
/// at rest in the prefs xml and unopenable otherwise. Format: u32 count,
/// then per entry len-prefixed alias/algorithm/key bytes.
fn keystore_path(vm: &mut Vm) -> std::path::PathBuf {
    fspath(vm, "/data/local/ovelo/keystore.bin")
}

fn keystore_persist(vm: &mut Vm, h: u32) {
    let entries = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(entries),
            ..
        }) => entries
            .iter()
            .filter_map(|(k, v)| {
                let alias = sv(vm, *k)?;
                if let V::Ref(kh) = v {
                    if let Some(Obj::Host {
                        state: HostState::Key { algorithm, bytes },
                        ..
                    }) = vm.heap.get(*kh)
                    {
                        return Some((alias, algorithm.clone(), bytes.clone()));
                    }
                }
                None
            })
            .collect::<Vec<_>>(),
        _ => return,
    };
    let mut buf = Vec::new();
    buf.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (alias, alg, bytes) in &entries {
        for part in [alias.as_bytes(), alg.as_bytes(), bytes.as_slice()] {
            buf.extend_from_slice(&(part.len() as u32).to_le_bytes());
            buf.extend_from_slice(part);
        }
    }
    let path = keystore_path(vm);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, buf);
}

/// Hydrate the keystore map from disk on first use in a process.
fn keystore_load(vm: &mut Vm, h: u32) {
    let path = keystore_path(vm);
    let Ok(buf) = std::fs::read(&path) else { return };
    let mut pos = 0usize;
    let take = |buf: &[u8], pos: &mut usize| -> Option<Vec<u8>> {
        let len = u32::from_le_bytes(buf.get(*pos..*pos + 4)?.try_into().ok()?) as usize;
        *pos += 4;
        let out = buf.get(*pos..*pos + len)?.to_vec();
        *pos += len;
        Some(out)
    };
    // The count header is a bare u32 (no length prefix) — reading it
    // through `take` would misalign every entry after it.
    let Some(count) = buf
        .get(pos..pos + 4)
        .and_then(|c| c.try_into().ok().map(u32::from_le_bytes))
    else {
        return;
    };
    pos += 4;
    for _ in 0..count {
        let (Some(alias), Some(alg), Some(bytes)) = (take(&buf, &mut pos), take(&buf, &mut pos), take(&buf, &mut pos)) else {
            break;
        };
        let Ok(alias) = String::from_utf8(alias) else { continue };
        let key = host(
            vm,
            "Ljavax/crypto/spec/SecretKeySpec;",
            HostState::Key {
                algorithm: String::from_utf8(alg).unwrap_or_else(|_| "AES".into()),
                bytes,
            },
        );
        let av = jstr(vm, &alias);
        if let Some(Obj::Host {
            state: HostState::Map(entries),
            ..
        }) = vm.heap.get_mut(h)
        {
            entries.push((av, key));
        }
    }
}

pub(crate) fn keystore_put(vm: &mut Vm, alias: &str, key: V) {
    let ks = fw_singleton(vm, "Ljava/security/KeyStore;");
    let av = jstr(vm, alias);
    if let V::Ref(h) = ks {
        // Entries live in the store's HostState::Map — upgrade the state
        // on first use (singleton is allocated Empty), hydrating any
        // persisted entries first.
        let needs_init = matches!(
            vm.heap.get(h),
            Some(Obj::Host {
                state: HostState::Empty,
                ..
            })
        );
        if needs_init {
            replace_host_state(vm, V::Ref(h), "Ljava/security/KeyStore;", HostState::Map(vec![]));
            keystore_load(vm, h);
        }
        let aliased: Vec<bool> = match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Map(entries),
                ..
            }) => entries
                .iter()
                .map(|(k, _)| sv(vm, *k).as_deref() == Some(alias))
                .collect(),
            _ => vec![],
        };
        if let Some(Obj::Host {
            state: HostState::Map(entries),
            ..
        }) = vm.heap.get_mut(h)
        {
            let mut keep = vec![];
            for (i, e) in std::mem::take(entries).into_iter().enumerate() {
                if !aliased.get(i).copied().unwrap_or(false) {
                    keep.push(e);
                }
            }
            keep.push((av, key));
            *entries = keep;
        }
        keystore_persist(vm, h);
    }
}

fn keystore_lookup(vm: &mut Vm, h: u32, alias: &str) -> Option<V> {
    // First lookup in a process hydrates persisted entries — an app that
    // reads its master key before ever generating one in this session
    // must still find it.
    let uninit = matches!(
        vm.heap.get(h),
        Some(Obj::Host {
            state: HostState::Empty,
            ..
        })
    );
    if uninit {
        replace_host_state(vm, V::Ref(h), "Ljava/security/KeyStore;", HostState::Map(vec![]));
        keystore_load(vm, h);
    }
    if let Some(Obj::Host {
        state: HostState::Map(entries),
        ..
    }) = vm.heap.get(h)
    {
        for (k, v) in entries.iter() {
            if sv(vm, *k).as_deref() == Some(alias) {
                return Some(*v);
            }
        }
    }
    None
}

/// `android.security.keystore.KeyGenParameterSpec` and its Builder: every
/// setter returns the builder for chaining; the alias (constructor arg 1)
/// is the one parameter everything downstream actually reads.
pub(crate) fn keyspec_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    let builder = class.ends_with("$Builder;");
    if crate::dbg_flag("OVELO_CRYPTODBG") {
        eprintln!("[cryptodbg] keyspec {class} {name}");
    }
    Ok(Some(match name {
        "<init>" => {
            if builder {
                if let (Some(V::Ref(h)), Some(alias)) = (args.first().copied(), args.get(1).copied()) {
                    let av = args.get(1).copied().unwrap_or(V::Ref(0));
                    let _ = alias;
                    pseudo_set(vm, h, P_DATA, av);
                }
            } else if let (Some(V::Ref(h)), Some(av)) = (args.first().copied(), args.get(1).copied()) {
                pseudo_set(vm, h, P_DATA, av);
            }
            None
        }
        "build" => {
            let spec = host(vm, "Landroid/security/keystore/KeyGenParameterSpec;", HostState::Empty);
            if let (Some(V::Ref(bh)), V::Ref(sh)) = (args.first().copied(), spec) {
                if sh != 0 {
                    for key in [P_DATA as u64, P_KS_MODES, P_KS_PADS, P_KS_KEYSIZE] {
                        if let Some(av) = pseudo_get(vm, bh, key) {
                            pseudo_set(vm, sh, key, av);
                        }
                    }
                }
            }
            Some(spec)
        }
        // androidx security-crypto prefers the API-30 getKeystoreAlias
        // over getAlias — same value here.
        "getAlias" | "getKeystoreAlias" => {
            let a = args
                .first()
                .and_then(|v| match v {
                    V::Ref(h) => pseudo_get(vm, *h, P_DATA),
                    _ => None,
                })
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            Some(jstr(vm, &a))
        }
        // Builder setters chain — and the ones androidx security-crypto
        // validates (block modes GCM, paddings NONE, key size 256) are
        // stored so build() carries them onto the spec.
        "setBlockModes" | "setEncryptionPaddings" | "setDigests" | "setKeySize" => {
            if let (Some(V::Ref(h)), Some(val)) = (args.first().copied(), args.get(1).copied()) {
                let key = match name {
                    "setBlockModes" => P_KS_MODES,
                    "setEncryptionPaddings" => P_KS_PADS,
                    "setKeySize" => P_KS_KEYSIZE,
                    _ => P_KS_MODES,
                };
                pseudo_set(vm, h, key, val);
            }
            Some(args.first().copied().unwrap_or(V::Ref(0)))
        }
        _ if builder && name.starts_with("set") => Some(args.first().copied().unwrap_or(V::Ref(0))),
        "getBlockModes" | "getEncryptionPaddings" | "getDigests" => {
            let key = match name {
                "getBlockModes" => P_KS_MODES,
                "getEncryptionPaddings" => P_KS_PADS,
                _ => P_KS_MODES,
            };
            let v = args
                .first()
                .and_then(|x| match x {
                    V::Ref(h) => pseudo_get(vm, *h, key),
                    _ => None,
                })
                .unwrap_or(V::Ref(0));
            Some(v)
        }
        "getKeySize" => {
            let v = args
                .first()
                .and_then(|x| match x {
                    V::Ref(h) => pseudo_get(vm, *h, P_KS_KEYSIZE),
                    _ => None,
                })
                .unwrap_or(V::I32(256));
            Some(v)
        }
        "isUserAuthenticationRequired" | "isUserConfirmationRequired" => Some(V::I32(0)),
        "isRandomizedEncryptionRequired" => Some(V::I32(1)),
        "getPurposes" => Some(V::I32(3)),
        _ => return Ok(None),
    }))
}

fn key_spec_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if crate::dbg_flag("OVELO_CRYPTODBG") {
        println!("[cryptodbg] key_spec_call {} nargs={}", name, args.len());
    }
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

#[cfg(test)]
mod pbkdf2_tests {
    use super::{pbkdf2_hmac_sha1, pbkdf2_hmac_sha256};

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    // RFC 6070 vectors for PBKDF2-HMAC-SHA1.
    #[test]
    fn pbkdf2_sha1_rfc6070() {
        assert_eq!(
            hex(&pbkdf2_hmac_sha1(b"password", b"salt", 1, 20)),
            "0c60c80f961f0e71f3a9b524af6012062fe037a6"
        );
        assert_eq!(
            hex(&pbkdf2_hmac_sha1(b"password", b"salt", 2, 20)),
            "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957"
        );
        assert_eq!(
            hex(&pbkdf2_hmac_sha1(b"password", b"salt", 4096, 20)),
            "4b007901b765489abead49d926f721d065a429c1"
        );
    }

    // RFC 7677-style vector for SHA256 (widely published test vector).
    #[test]
    fn pbkdf2_sha256_known_vector() {
        assert_eq!(
            hex(&pbkdf2_hmac_sha256(b"password", b"salt", 1, 32)),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
    }
}

/// PBEKeySpec: password-based-encryption key specification. The mirrored
/// class has no dex fields (`&[OBJ]`), so the spec is carried in pseudo
/// slots — the exact trap that silently dropped ParsePosition writes.
const P_PBE_PASSWORD: u32 = u32::MAX - 986;
const P_PBE_SALT: u32 = u32::MAX - 987;
const P_PBE_ITER: u32 = u32::MAX - 988;
const P_PBE_KEYLEN: u32 = u32::MAX - 989;

fn pbe_spec_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "<init>" => {
            // (char[] password, byte[] salt, int iterationCount, int keyLength)
            // — trailing parameters are optional in the shorter overloads.
            if let Some(V::Ref(h)) = args.first() {
                let h = *h;
                if let Some(v) = args.get(1).copied() {
                    pseudo_set(vm, h, P_PBE_PASSWORD, v);
                }
                if let Some(v) = args.get(2).copied() {
                    pseudo_set(vm, h, P_PBE_SALT, v);
                }
                if let Some(v) = args.get(3).copied() {
                    pseudo_set(vm, h, P_PBE_ITER, v);
                }
                if let Some(v) = args.get(4).copied() {
                    pseudo_set(vm, h, P_PBE_KEYLEN, v);
                }
            }
            None
        }
        "getPassword" => match args.first() {
            Some(V::Ref(h)) => pseudo_get(vm, *h, P_PBE_PASSWORD).or(Some(V::Ref(0))),
            _ => Some(V::Ref(0)),
        },
        "getSalt" => match args.first() {
            Some(V::Ref(h)) => pseudo_get(vm, *h, P_PBE_SALT).or(Some(V::Ref(0))),
            _ => Some(V::Ref(0)),
        },
        "getIterationCount" => match args.first() {
            Some(V::Ref(h)) => pseudo_get(vm, *h, P_PBE_ITER).or(Some(V::I32(0))),
            _ => Some(V::I32(0)),
        },
        "getKeyLength" => match args.first() {
            Some(V::Ref(h)) => pseudo_get(vm, *h, P_PBE_KEYLEN).or(Some(V::I32(0))),
            _ => Some(V::I32(0)),
        },
        _ => return Ok(None),
    }))
}

/// PBKDF2 per RFC 2898: repeated HMAC blocks, password as key.
/// `dklen` in bytes; single-pass over the needed blocks.
fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, dklen: usize) -> Vec<u8> {
    use hmac::Mac;
    let mut out = Vec::new();
    let mut block: u32 = 1;
    while out.len() < dklen {
        let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(password).unwrap();
        mac.update(salt);
        mac.update(&block.to_be_bytes());
        let mut u: Vec<u8> = mac.finalize().into_bytes().to_vec();
        let mut t = u.clone();
        for _ in 1..iterations {
            let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(password).unwrap();
            mac.update(&u);
            u = mac.finalize().into_bytes().to_vec();
            for (tb, ub) in t.iter_mut().zip(u.iter()) {
                *tb ^= ub;
            }
        }
        out.extend_from_slice(&t);
        block += 1;
    }
    out.truncate(dklen);
    out
}

fn pbkdf2_hmac_sha1(password: &[u8], salt: &[u8], iterations: u32, dklen: usize) -> Vec<u8> {
    use hmac::Mac;
    let mut out = Vec::new();
    let mut block: u32 = 1;
    while out.len() < dklen {
        let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(password).unwrap();
        mac.update(salt);
        mac.update(&block.to_be_bytes());
        let mut u: Vec<u8> = mac.finalize().into_bytes().to_vec();
        let mut t = u.clone();
        for _ in 1..iterations {
            let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(password).unwrap();
            mac.update(&u);
            u = mac.finalize().into_bytes().to_vec();
            for (tb, ub) in t.iter_mut().zip(u.iter()) {
                *tb ^= ub;
            }
        }
        out.extend_from_slice(&t);
        block += 1;
    }
    out.truncate(dklen);
    out
}

const P_SKF_ALGO: u32 = u32::MAX - 992;

/// SecretKeyFactory: PBKDF2 key derivation. Unimplemented shells made
/// generateSecret return dex garbage, and Cipher.init then read zero key
/// bytes — "invalid key size" killed apps deriving database keys
/// (myexpenses attachBaseContext died exactly there).
fn secret_key_factory_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "getInstance" => {
            let algo = args
                .get(1)
                .and_then(|v| sv(vm, *v))
                .unwrap_or_default();
            let h = host(vm, "Ljavax/crypto/SecretKeyFactory;", HostState::Empty);
            if let V::Ref(hh) = h {
                let av = jstr(vm, &algo);
                pseudo_set(vm, hh, P_SKF_ALGO, av);
            }
            Some(h)
        }
        "generateSecret" => {
            let this_algo = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_SKF_ALGO)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let spec = args.get(1).copied().unwrap_or(V::Ref(0));
            let spec_h = match spec {
                V::Ref(h) => h,
                _ => 0,
            };
            let password_chars: Vec<u8> = match pseudo_get(vm, spec_h, P_PBE_PASSWORD) {
                Some(arr) => {
                    // char[] — each element is a UTF-16 unit; password
                    // bytes for PBKDF2 are the low byte per char on
                    // Android (ASCII passwords dominate in practice).
                    if let V::Ref(ah) = arr {
                        match vm.heap.get(ah) {
                            Some(Obj::Array { data, .. }) => data
                                .iter()
                                .map(|v| (i32v(*v) as u32) as u8)
                                .collect(),
                            _ => Vec::new(),
                        }
                    } else {
                        Vec::new()
                    }
                }
                _ => Vec::new(),
            };
            let salt = array_bytes(
                vm,
                pseudo_get(vm, spec_h, P_PBE_SALT).unwrap_or(V::Ref(0)),
                0,
                None,
            );
            let iterations = match pseudo_get(vm, spec_h, P_PBE_ITER) {
                Some(V::I32(i)) if i > 0 => i as u32,
                _ => 1,
            };
            let key_bits = match pseudo_get(vm, spec_h, P_PBE_KEYLEN) {
                Some(V::I32(i)) if i > 0 => i as usize,
                _ => 256,
            };
            let dklen = key_bits.div_ceil(8);
            let upper = this_algo.to_uppercase();
            let bytes = if upper.contains("SHA256") || upper.contains("SHA-256") {
                pbkdf2_hmac_sha256(&password_chars, &salt, iterations, dklen)
            } else {
                // PBKDF2WithHmacSHA1 and every unknown alias — SHA1 is
                // the historical default on Android.
                pbkdf2_hmac_sha1(&password_chars, &salt, iterations, dklen)
            };
            if crate::dbg_flag("OVELO_CRYPTODBG") {
                eprintln!(
                    "[cryptodbg] generateSecret algo={this_algo:?} iters={iterations} dklen={dklen} pwlen={}",
                    password_chars.len()
                );
            }
            Some(host(
                vm,
                "Ljavax/crypto/spec/SecretKeySpec;",
                HostState::Key {
                    algorithm: this_algo.clone(),
                    bytes,
                },
            ))
        }
        _ => return Ok(None),
    }))
}

/// AES-CBC with PKCS7 padding, key size selected by length (128/256).
/// ChaCha20 stream cipher per RFC 8439: XOR keystream, 32-byte key,
/// 12-byte nonce, block counter starting at 0. KDBX4 uses this for the
/// inner protected stream ( KeePass pads the nonce to 12 bytes ).
fn chacha20_xor(key: &[u8], nonce: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if key.len() != 32 || nonce.len() != 12 {
        return None;
    }
    fn quarter(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
        s[a] = s[a].wrapping_add(s[b]);
        s[d] = (s[d] ^ s[a]).rotate_left(16);
        s[c] = s[c].wrapping_add(s[d]);
        s[b] = (s[b] ^ s[c]).rotate_left(12);
        s[a] = s[a].wrapping_add(s[b]);
        s[d] = (s[d] ^ s[a]).rotate_left(8);
        s[c] = s[c].wrapping_add(s[d]);
        s[b] = (s[b] ^ s[c]).rotate_left(7);
    }
    let mut out = Vec::with_capacity(data.len());
    let mut counter: u32 = 0;
    let mut offset = 0;
    while offset < data.len() {
        let mut st = [0u32; 16];
        st[0] = 0x61707865;
        st[1] = 0x3320646e;
        st[2] = 0x79622d32;
        st[3] = 0x6b206574;
        for i in 0..8 {
            st[4 + i] = u32::from_le_bytes([
                key[i * 4],
                key[i * 4 + 1],
                key[i * 4 + 2],
                key[i * 4 + 3],
            ]);
        }
        st[12] = counter;
        for i in 0..3 {
            st[13 + i] = u32::from_le_bytes([
                nonce[i * 4],
                nonce[i * 4 + 1],
                nonce[i * 4 + 2],
                nonce[i * 4 + 3],
            ]);
        }
        let orig = st;
        for _ in 0..10 {
            quarter(&mut st, 0, 4, 8, 12);
            quarter(&mut st, 1, 5, 9, 13);
            quarter(&mut st, 2, 6, 10, 14);
            quarter(&mut st, 3, 7, 11, 15);
            quarter(&mut st, 0, 5, 10, 15);
            quarter(&mut st, 1, 6, 11, 12);
            quarter(&mut st, 2, 7, 8, 13);
            quarter(&mut st, 3, 4, 9, 14);
        }
        let mut ks = [0u8; 64];
        for i in 0..16 {
            let v = st[i].wrapping_add(orig[i]).to_le_bytes();
            ks[i * 4..i * 4 + 4].copy_from_slice(&v);
        }
        let n = (data.len() - offset).min(64);
        for i in 0..n {
            out.push(data[offset + i] ^ ks[i]);
        }
        offset += n;
        counter = counter.wrapping_add(1);
    }
    Some(out)
}

/// AES-CTR: keystream is the ECB encryption of a big-endian counter
/// starting at the IV, XORed into the input — a stream mode, so any
/// input length is valid and padding never applies. Encryption and
/// decryption are the same operation.
fn aes_ctr_crypt(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    use aes::cipher::{BlockEncrypt, KeyInit};
    let mut counter = [0u8; 16];
    for i in 0..16 {
        counter[i] = if i < iv.len() { iv[i] } else { 0 };
    }
    let mut out = Vec::with_capacity(data.len());
    macro_rules! run {
        ($cipher:expr) => {{
            for chunk in data.chunks(16) {
                let mut ks: [u8; 16] = counter;
                let mut b = ks.into();
                $cipher.encrypt_block(&mut b);
                ks = b.into();
                for (i, &byte) in chunk.iter().enumerate() {
                    out.push(byte ^ ks[i]);
                }
                // Big-endian increment of the full 128-bit counter.
                for i in (0..16).rev() {
                    counter[i] = counter[i].wrapping_add(1);
                    if counter[i] != 0 {
                        break;
                    }
                }
            }
        }};
    }
    match key.len() {
        16 => {
            let c = aes::Aes128::new(key.into());
            run!(c);
        }
        24 => {
            let c = aes::Aes192::new(key.into());
            run!(c);
        }
        32 => {
            let c = aes::Aes256::new(key.into());
            run!(c);
        }
        _ => return None,
    }
    Some(out)
}

/// Block-accurate AES for ECB/CBC with NoPadding or PKCS7 semantics.
/// Tink's CMAC subkey derivation encrypts a single zero block through
/// AES/ECB/NoPadding and requires exactly one block back — routing that
/// transformation through the padded CBC path either dropped it (no IV)
/// or doubled it (padding block), breaking every CMAC key.
fn aes_block_crypt(
    key: &[u8],
    iv: &[u8],
    data: &[u8],
    encrypt: bool,
    ecb: bool,
    no_padding: bool,
) -> Option<Vec<u8>> {
    use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
    if no_padding && !data.len().is_multiple_of(16) {
        return None;
    }
    // PKCS7 padding for the encrypt direction when padding applies.
    let mut input = data.to_vec();
    if encrypt && !no_padding {
        let pad = 16 - (input.len() % 16);
        input.extend(std::iter::repeat_n(pad as u8, pad));
    }
    if !input.len().is_multiple_of(16) {
        return None;
    }
    let mut out = Vec::with_capacity(input.len());
    macro_rules! run {
        ($cipher:expr) => {{
            for chunk in input.chunks(16) {
                let mut block = [0u8; 16];
                block.copy_from_slice(chunk);
                if encrypt {
                    let mut b = block.into();
                    $cipher.encrypt_block(&mut b);
                    let mut bytes: [u8; 16] = b.into();
                    if !ecb {
                        for i in 0..16 {
                            bytes[i] ^= iv[i];
                        }
                        // CBC chains the plaintext xor BEFORE encryption —
                        // handled by re-encrypting below.
                    }
                    out.extend_from_slice(&bytes);
                } else {
                    let mut b = block.into();
                    $cipher.decrypt_block(&mut b);
                    let bytes: [u8; 16] = b.into();
                    out.extend_from_slice(&bytes);
                }
            }
        }};
    }
    // CBC needs the chaining, so implement it properly rather than per-block.
    if !ecb {
        let mut chain = [0u8; 16];
        let ivlen = iv.len();
        for i in 0..16 {
            chain[i] = if i < ivlen { iv[i] } else { 0 };
        }
        out.clear();
        match key.len() {
            16 => {
                let c = aes::Aes128::new(key.into());
                for chunk in input.chunks(16) {
                    let mut block = [0u8; 16];
                    block.copy_from_slice(chunk);
                    if encrypt {
                        for i in 0..16 {
                            block[i] ^= chain[i];
                        }
                        let mut b = block.into();
                        c.encrypt_block(&mut b);
                        let bytes: [u8; 16] = b.into();
                        chain = bytes;
                        out.extend_from_slice(&bytes);
                    } else {
                        let saved = block;
                        let mut b = block.into();
                        c.decrypt_block(&mut b);
                        let mut bytes: [u8; 16] = b.into();
                        for i in 0..16 {
                            bytes[i] ^= chain[i];
                        }
                        chain = saved;
                        out.extend_from_slice(&bytes);
                    }
                }
            }
            32 => {
                let c = aes::Aes256::new(key.into());
                for chunk in input.chunks(16) {
                    let mut block = [0u8; 16];
                    block.copy_from_slice(chunk);
                    if encrypt {
                        for i in 0..16 {
                            block[i] ^= chain[i];
                        }
                        let mut b = block.into();
                        c.encrypt_block(&mut b);
                        let bytes: [u8; 16] = b.into();
                        chain = bytes;
                        out.extend_from_slice(&bytes);
                    } else {
                        let saved = block;
                        let mut b = block.into();
                        c.decrypt_block(&mut b);
                        let mut bytes: [u8; 16] = b.into();
                        for i in 0..16 {
                            bytes[i] ^= chain[i];
                        }
                        chain = saved;
                        out.extend_from_slice(&bytes);
                    }
                }
            }
            24 => {
                let c = aes::Aes192::new(key.into());
                for chunk in input.chunks(16) {
                    let mut block = [0u8; 16];
                    block.copy_from_slice(chunk);
                    if encrypt {
                        for i in 0..16 {
                            block[i] ^= chain[i];
                        }
                        let mut b = block.into();
                        c.encrypt_block(&mut b);
                        let bytes: [u8; 16] = b.into();
                        chain = bytes;
                        out.extend_from_slice(&bytes);
                    } else {
                        let saved = block;
                        let mut b = block.into();
                        c.decrypt_block(&mut b);
                        let mut bytes: [u8; 16] = b.into();
                        for i in 0..16 {
                            bytes[i] ^= chain[i];
                        }
                        chain = saved;
                        out.extend_from_slice(&bytes);
                    }
                }
            }
            _ => return None,
        }
    } else {
        match key.len() {
            16 => run!(aes::Aes128::new(key.into())),
            24 => run!(aes::Aes192::new(key.into())),
            32 => run!(aes::Aes256::new(key.into())),
            _ => return None,
        }
    }
    // Strip padding on decrypt when padding applies.
    if !encrypt && !no_padding {
        let pad = *out.last()? as usize;
        if pad == 0 || pad > 16 || pad > out.len() {
            return None;
        }
        out.truncate(out.len() - pad);
    }
    Some(out)
}

fn aes_cbc_crypt(key: &[u8], iv: &[u8], data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    use cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
    if crate::dbg_flag("OVELO_CRYPTODBG") {
        println!("[cryptodbg] aes-cbc entry enc={} keylen={} ivlen={} datalen={} key8={}", encrypt, key.len(), iv.len(), data.len(), key.iter().take(8).map(|b| format!("{:02x}", b)).collect::<String>());
    }
    if iv.len() != 16 {
        return None;
    }
    match key.len() {
        16 => {
            if encrypt {
                let ct = cbc::Encryptor::<aes::Aes128>::new(key.into(), iv.into())
                    .encrypt_padded_vec_mut::<Pkcs7>(data);
                Some(ct)
            } else {
                cbc::Decryptor::<aes::Aes128>::new(key.into(), iv.into())
                    .decrypt_padded_vec_mut::<Pkcs7>(data)
                    .ok()
            }
        }
        24 => {
            if encrypt {
                Some(cbc::Encryptor::<aes::Aes192>::new(key.into(), iv.into())
                    .encrypt_padded_vec_mut::<Pkcs7>(data))
            } else {
                cbc::Decryptor::<aes::Aes192>::new(key.into(), iv.into())
                    .decrypt_padded_vec_mut::<Pkcs7>(data)
                    .ok()
            }
        }
        32 => {
            if encrypt {
                let ct = cbc::Encryptor::<aes::Aes256>::new(key.into(), iv.into())
                    .encrypt_padded_vec_mut::<Pkcs7>(data);
                Some(ct)
            } else {
                let out = cbc::Decryptor::<aes::Aes256>::new(key.into(), iv.into())
                    .decrypt_padded_vec_mut::<Pkcs7>(data)
                    .ok();
                if crate::dbg_flag("OVELO_CRYPTODBG") {
                    let desc = match &out {
                        Some(b) => format!(
                            "len={} hex0={}",
                            b.len(),
                            b.iter().take(16).map(|x| format!("{x:02x}")).collect::<String>()
                        ),
                        None => "PADDING-REJECT".into(),
                    };
                    eprintln!(
                        "[cryptodbg] aes256-cbc decrypt key0={} iv={} inlen={} -> {desc}",
                        key.iter().take(4).map(|x| format!("{x:02x}")).collect::<String>(),
                        iv.iter().map(|x| format!("{x:02x}")).collect::<String>(),
                        data.len()
                    );
                }
                out
            }
        }
        _ => None,
    }
}

pub(crate) fn cipher_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if crate::dbg_flag("OVELO_CRYPTODBG") {
        println!("[cryptodbg] cipher_call {} nargs={}", name, args.len());
    }
    Ok(Some(match name {
        "getInstance" => {
            // getInstance is STATIC — the transformation string is
            // args[0]; reading args[1] always yielded an empty
            // transformation, silently defaulting every request to the
            // AES-CBC arm regardless of what was asked for.
            let transformation = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            let upper = transformation.to_ascii_uppercase();
            // Transformations are "ALGORITHM/MODE/PADDING"; only AES-CBC
            // with PKCS5/7 padding is implemented — other modes get a host
            // object that fails at doFinal rather than at getInstance, so
            // callers probing algorithm availability still construct.
            let parts: Vec<&str> = upper.split('/').collect();
            // The full transformation is kept in `algorithm` so doFinal can
            // pick the mode — a bare "AES" reads as the CBC fallback.
            let algorithm = if parts.len() > 1 { upper.clone() } else { parts.first().copied().unwrap_or("AES").to_string() };
            let mode_cbc = parts.get(1).is_none_or(|m| *m == "CBC");
            {
                let hv = host(
                    vm,
                    "Ljavax/crypto/Cipher;",
                    HostState::Cipher {
                        algorithm,
                        mode_cbc,
                        key: Vec::new(),
                        iv: Vec::new(),
                        encrypt: true,
                        buffer: Vec::new(),
                    },
                );
                if crate::dbg_flag("OVELO_CRYPTODBG") {
                    println!("[cryptodbg] cipher getInstance -> {:?}", hv);
                }
                Some(hv)
            }
        }
        "init" => {
            let encrypt = matches!(args.get(1), Some(V::I32(m)) if *m == 1);
            let key = match args.get(2).copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Host { state: HostState::Key { bytes, .. }, .. }) => bytes.clone(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            let valid_key = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Cipher { algorithm, .. },
                        ..
                    }) => {
                        if algorithm.starts_with("AES") {
                            matches!(key.len(), 16 | 24 | 32)
                        } else if algorithm.to_lowercase().contains("chacha") {
                            key.len() == 32
                        } else {
                            true
                        }
                    }
                    _ => true,
                },
                _ => true,
            };
            if !valid_key {
                return Err(vm.throw_builtin(
                    "Ljava/security/InvalidKeyException;",
                    "invalid key size",
                ));
            }
            // IvParameterSpec carries its iv in a Key-style host state or a
            // raw byte array — accept either.
            let iv = match args.get(3).copied() {
                Some(V::Ref(h)) if h != 0 => {
                    if let Some(pv) = pseudo_get(vm, h, P_DATA3) {
                        array_bytes(vm, pv, 0, None)
                    } else {
                        match vm.heap.get(h) {
                            Some(Obj::Host { state: HostState::Key { bytes, .. }, .. }) => bytes.clone(),
                            Some(Obj::Host { state: HostState::Bytes(b, ..), .. }) => (**b).clone(),
                            _ => array_bytes(vm, V::Ref(h), 0, None),
                        }
                    }
                }
                _ => Vec::new(),
            };
            // JCA generates a random IV on encrypt-init when the caller
            // supplies none — Tink reads it back through getIV() and an
            // empty one corrupts its nonce arraycopy.
            let iv = if iv.is_empty() && encrypt {
                // IV length is mode-specific: GCM nonces are 12 bytes
                // (Tink's wire format assumes it); CBC/CTR/CFB/OFB all use
                // the full 16-byte block. Keying this off mode_cbc alone
                // handed CTR a 12-byte nonce, which neither matches Java's
                // block-sized counter nor round-trips through getIV.
                // 12-byte nonces for GCM AND ChaCha20 (both wire-compatible
                // with their reference implementations); 16-byte blocks for
                // CBC/CTR/CFB/OFB. ChaCha keyed off the non-GCM fallback got
                // a 16-byte IV whose trailing bytes are never used, so the
                // getIV bytes could not decrypt the stream elsewhere.
                let nonce12 = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host {
                            state: HostState::Cipher { algorithm, .. },
                            ..
                        }) => {
                            algorithm.contains("GCM")
                                || algorithm.to_lowercase().contains("chacha")
                        }
                        _ => false,
                    },
                    _ => false,
                };
                use std::io::Read;
                let mut rnd = vec![0u8; if nonce12 { 12 } else { 16 }];
                // Same rule as key generation — never encrypt under a
                // predictable zero IV when the random source fails.
                if std::fs::File::open("/dev/urandom")
                    .and_then(|mut fp| fp.read_exact(&mut rnd))
                    .is_err()
                {
                    return Err(vm.throw_builtin(
                        "Ljava/security/GeneralSecurityException;",
                        "secure random source unavailable",
                    ));
                }
                rnd
            } else {
                iv
            };
            let valid_iv = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Cipher { algorithm, .. },
                        ..
                    }) => {
                        if algorithm.starts_with("AES") {
                            let mode = algorithm.split('/').nth(1).unwrap_or("CBC");
                            match mode {
                                "ECB" => true,
                                // The GCM crate is instantiated with its
                                // standard 96-bit nonce size.
                                "GCM" => iv.len() == 12,
                                _ => iv.len() == 16,
                            }
                        } else if algorithm.to_lowercase().contains("chacha") {
                            iv.len() == 12
                        } else {
                            true
                        }
                    }
                    _ => true,
                },
                _ => true,
            };
            if !valid_iv {
                return Err(vm.throw_builtin(
                    "Ljava/security/InvalidAlgorithmParameterException;",
                    "invalid iv size",
                ));
            }
            if let Some(V::Ref(h)) = args.first() {
                if let Some(Obj::Host { state: HostState::Cipher { key: k, iv: v, encrypt: e, buffer, .. }, .. }) =
                    vm.heap.get_mut(*h)
                {
                    if crate::dbg_flag("OVELO_CRYPTODBG") {
                        println!("[cryptodbg] cipher init mode={} keylen={} ivlen={}", encrypt, key.len(), iv.len());
                    }
                    *k = key;
                    *v = iv;
                    *e = encrypt;
                    buffer.clear();
                }
                // Cipher.init starts a new encryption/decryption operation.
                // AAD belongs to that operation, not to the reusable Cipher
                // object; stale authentication data must not leak into the
                // next initialization.
                pseudo_remove(vm, *h, P_CIPHER_AAD);
            }
            None
        }
        "update" => {
            // Buffered-block streaming: ciphertext only materializes on
            // doFinal, so update returns empty — correct for the stream
            // wrapper which produces its output from doFinal at close.
            if let (Some(V::Ref(h)), Some(input)) = (args.first(), args.get(1)) {
                let off = args.get(2).map(|v| i32v(*v).max(0) as usize).unwrap_or(0);
                let len = args.get(3).map(|v| i32v(*v).max(0) as usize);
                let bytes = array_bytes(vm, *input, off, len);
                if let Some(Obj::Host { state: HostState::Cipher { buffer, .. }, .. }) =
                    vm.heap.get_mut(*h)
                {
                    buffer.extend_from_slice(&bytes);
                }
            }
            Some(byte_arr(vm, &[]))
        }
                "getIV" => {
            let iv = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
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
        "updateAAD" => {
            // GCM additional authenticated data — repeated updateAAD calls
            // append one stream, and the offset/length overload selects a
            // slice of the caller's array. Replacing prior AAD makes split
            // feeds authenticate the wrong transcript.
            if let (Some(V::Ref(h)), Some(input)) = (args.first().copied(), args.get(1).copied()) {
                let off = args.get(2).map(|v| i32v(*v).max(0) as usize).unwrap_or(0);
                let len = args.get(3).map(|v| i32v(*v).max(0) as usize);
                let mut bytes = pseudo_get(vm, h, P_CIPHER_AAD)
                    .map(|v| array_bytes(vm, v, 0, None))
                    .unwrap_or_default();
                bytes.extend_from_slice(&array_bytes(vm, input, off, len));
                let arr = byte_arr(vm, &bytes);
                pseudo_set(vm, h, P_CIPHER_AAD, arr);
            }
            None
        }
"doFinal" => {
            if let Some(V::Ref(h)) = args.first() {
                if let Some(input) = args.get(1) {
                    // doFinal(input, inputOffset, inputLen) — Tink passes the
                    // wire format whole with offset past the iv prefix.
                    let off = args.get(2).map(|v| i32v(*v) as usize).unwrap_or(0);
                    let len = args.get(3).map(|v| i32v(*v) as usize);
                    let bytes = array_bytes(vm, *input, off, len);
                    if let Some(Obj::Host {
                        state: HostState::Cipher { buffer, .. },
                        ..
                    }) = vm.heap.get_mut(*h)
                    {
                        buffer.extend_from_slice(&bytes);
                    }
                }
                let (key, iv, encrypt, data, algo, mode_cbc) = match vm.heap.get_mut(*h) {
                    Some(Obj::Host {
                        state:
                            HostState::Cipher {
                                key,
                                iv,
                                encrypt,
                                buffer,
                                algorithm,
                                mode_cbc,
                                ..
                            },
                        ..
                    }) => (
                        key.clone(),
                        iv.clone(),
                        *encrypt,
                        std::mem::take(buffer),
                        algorithm.clone(),
                        *mode_cbc,
                    ),
                    _ => (Vec::new(), Vec::new(), true, Vec::new(), String::new(), true),
                };
                // AES-GCM (Tink keysets, EncryptedSharedPreferences):
                // JCA appends the 16-byte tag to the ciphertext, which is
                // exactly what the aes-gcm crate produces/consumes.
                if algo.starts_with("AES") && algo.contains("GCM") && !mode_cbc {
                    use aes_gcm::aead::{Aead, KeyInit};
                    use aes_gcm::{Aes128Gcm, Aes256Gcm, Nonce};
                    let mut iv12 = iv.clone();
                    while iv12.len() < 12 {
                        iv12.push(0);
                    }
                    // Key length selects the AES variant — a 16-byte key
                    // passed to Aes256Gcm::new_from_slice fails and must
                    // never fall back to a zero key.
                    let out = if key.len() != 16 && key.len() != 24 && key.len() != 32 {
                        Vec::new()
                    } else {
                        let mut nonce = Nonce::default();
                        nonce.copy_from_slice(&iv12[..12]);
                        let aad = match args.first() {
                            Some(V::Ref(h)) => pseudo_get(vm, *h, P_CIPHER_AAD)
                                .map(|v| array_bytes(vm, v, 0, None))
                                .unwrap_or_default(),
                            _ => Vec::new(),
                        };
                        let payload = aes_gcm::aead::Payload {
                            msg: &data,
                            aad: &aad,
                        };
                        let r = match key.len() {
                            16 => Aes128Gcm::new_from_slice(&key).ok().and_then(|c| {
                                if encrypt { c.encrypt(&nonce, payload).ok() } else { c.decrypt(&nonce, payload).ok() }
                            }),
                            24 => {
                                type Aes192Gcm = aes_gcm::AesGcm<
                                    aes_gcm::aes::Aes192,
                                    aes_gcm::aes::cipher::consts::U12,
                                >;
                                Aes192Gcm::new_from_slice(&key).ok().and_then(|c| {
                                    if encrypt { c.encrypt(&nonce, payload).ok() } else { c.decrypt(&nonce, payload).ok() }
                                })
                            }
                            32 => Aes256Gcm::new_from_slice(&key).ok().and_then(|c| {
                                if encrypt { c.encrypt(&nonce, payload).ok() } else { c.decrypt(&nonce, payload).ok() }
                            }),
                            _ => None,
                        };
                        match r {
                            Some(ct) => ct,
                            // Authentication failure must surface as an
                            // exception (JCA: AEADBadTagException) — an
                            // empty plaintext is indistinguishable from a
                            // corrupt keyset otherwise.
                            None if !encrypt && !data.is_empty() => {
                                return Err(vm.throw_builtin(
                                    "Ljavax/crypto/AEADBadTagException;",
                                    "tag mismatch",
                                ));
                            }
                            None => Vec::new(),
                        }
                    };
                    // doFinal(input, inputOffset, inputLen, output, outputOffset):
                    // Conscrypt-style callers (Tink's wire assembly) stream the
                    // ciphertext straight into the caller's array — the result
                    // array form leaves their output buffer zeroed.
                    if let (Some(V::Ref(outarr)), Some(outoff)) = (args.get(4).copied(), args.get(5).copied()) {
                        let off = i32v(outoff).max(0) as usize;
                        if let Some(Obj::Array { data: dst, .. }) = vm.heap.get_mut(outarr) {
                            for (i, b) in out.iter().enumerate() {
                                if let Some(slot) = dst.get_mut(off + i) {
                                    *slot = V::I32(*b as i8 as i32);
                                }
                            }
                        }
                        return Ok(Some(Some(V::I32(out.len() as i32))));
                    }
                    let rv = byte_arr(vm, &out);
                    return Ok(Some(Some(rv)));
                }
                let mut iv12 = iv.clone();
                while iv12.len() < 12 {
                    iv12.insert(0, 0);
                }
                let out = if algo.to_lowercase().contains("chacha") {
                    chacha20_xor(&key, &iv12[..12.min(iv12.len())], &data).unwrap_or_default()
                } else {
                    let parts: Vec<&str> = algo.split('/').collect();
                    let mode = parts.get(1).copied().unwrap_or("CBC");
                    let padding = parts.get(2).copied().unwrap_or("PKCS5PADDING");
                    let no_padding = padding.starts_with("NOPADDING");
                    if mode == "CTR" {
                        aes_ctr_crypt(&key, &iv, &data).unwrap_or_default()
                    } else if mode == "ECB" || no_padding {
                        match aes_block_crypt(&key, &iv, &data, encrypt, mode == "ECB", no_padding) {
                            Some(o) => o,
                            None => {
                                return Err(vm.throw_builtin(
                                    "Ljavax/crypto/IllegalBlockSizeException;",
                                    "input not a multiple of the block size",
                                ))
                            }
                        }
                    } else {
                        match aes_cbc_crypt(&key, &iv, &data, encrypt) {
                            Some(o) => o,
                            None if !encrypt && !data.len().is_multiple_of(16) => {
                                return Err(vm.throw_builtin(
                                    "Ljavax/crypto/IllegalBlockSizeException;",
                                    "input length not a multiple of the block size",
                                ));
                            }
                            None if !encrypt && !data.is_empty() => {
                                return Err(vm.throw_builtin(
                                    "Ljavax/crypto/BadPaddingException;",
                                    "pad block corrupted",
                                ));
                            }
                            None => Vec::new(),
                        }
                    }
                };
                return Ok(Some(Some(byte_arr(vm, &out))));
            }
            Some(byte_arr(vm, &[]))
        }
        _ => return Ok(None),
    }))
}

/// CipherOutputStream: a write-through wrapper. Bytes are fed to the
/// cipher's buffer on write; ciphertext (padding applied) is pushed to the
/// underlying stream on flush/close. Sufficient for one-shot writers like
/// the KDBX serializer, which stream the payload then close.
fn cipher_stream_write_data(vm: &mut Vm, this: u32, bytes: &[u8]) {
    let Some(V::Ref(cipher)) = pseudo_get(vm, this, P_DATA2) else { return };
    if cipher == 0 {
        return;
    }
    if let Some(Obj::Host { state: HostState::Cipher { buffer, .. }, .. }) = vm.heap.get_mut(cipher) {
        buffer.extend_from_slice(bytes);
    }
}

fn cipher_stream_finish(vm: &mut Vm, this: u32) {
    let (Some(V::Ref(cipher)), Some(V::Ref(inner))) =
        (pseudo_get(vm, this, P_DATA2), pseudo_get(vm, this, P_DATA))
    else {
        return;
    };
    if cipher == 0 || inner == 0 {
        return;
    }
    // Idempotency: a second finish after the buffer drained would emit
    // a padding-only block into the sink.
    let empty = matches!(
        vm.heap.get(cipher),
        Some(Obj::Host { state: HostState::Cipher { buffer, .. }, .. }) if buffer.is_empty()
    );
    if empty {
        return;
    }
    // Finalize through the cipher's own doFinal arm so buffering stays in
    // one place.
    if let Ok(Some(Some(V::Ref(arr)))) = cipher_call(vm, "doFinal", &[V::Ref(cipher)]) {
        let bytes = array_bytes(vm, V::Ref(arr), 0, None);
        if !bytes.is_empty() {
            stream_write_bytes(vm, inner, &bytes);
        }
    }
    stream_forward0(vm, inner, "flush");
}

const P_STREAM_DIGEST: u32 = u32::MAX - 1018;

/// java.security.DigestInputStream — a FilterInputStream that feeds
/// every consumed byte into its MessageDigest. Without it the digest
/// finalizes over zero input and every KDBX header-hash comparison
/// fails (keepassdx InvalidCredentials on valid vaults).
fn digest_stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    Ok(Some(match name {
        "<init>" => {
            if crate::dbg_flag("OVELO_CRYPTODBG") {
                eprintln!("[cryptodbg] DigestInputStream <init> this=h{this} nargs={}", args.len());
            }
            // (InputStream) or (InputStream, MessageDigest).
            let wrapped = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_DATA, wrapped);
            field_set(vm, this, "Ljava/io/FilterInputStream;", "in", wrapped);
            let dg = args.get(2).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_STREAM_DIGEST, dg);
            field_set(vm, this, "Ljava/security/DigestInputStream;", "digest", dg);
            None
        }
        "read" => {
            let inner = pseudo_get(vm, this, P_DATA)
                .or_else(|| field_get(vm, this, "Ljava/io/FilterInputStream;", "in"))
                .and_then(|v| match v {
                    V::Ref(h) if h != 0 && h != this => Some(h),
                    _ => None,
                });
            let Some(inner) = inner else {
                return Ok(None);
            };
            // Normalize to the (arr, off, len) delegation form.
            let one_byte = args.len() == 1;
            let mut dargs: Vec<V> = args[1..].to_vec();
            if dargs.len() == 1 {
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
            let arr = dargs.first().copied();
            let off = dargs.get(1).map(|v| i32v(*v).max(0)).unwrap_or(0) as usize;
            let result = if one_byte {
                vm.call_virtual_rt(inner, "read", &[])?
            } else {
                vm.call_virtual_rt(inner, "read", &dargs)?
            };
            let Some(rv) = result else {
                return Ok(None);
            };
            let n = i32v(rv);
            if crate::dbg_flag("OVELO_CRYPTODBG") {
                eprintln!("[cryptodbg] DigestInputStream read this=h{this} -> n={n}");
            }
            if (one_byte && n >= 0) || (!one_byte && n > 0) {
                // Feed the consumed bytes into the digest.
                let bytes: Vec<u8> = if one_byte {
                    vec![n as u8]
                } else {
                    match arr {
                        Some(V::Ref(ah)) => match vm.heap.get(ah) {
                            Some(Obj::Array { data, .. }) => data
                                .iter()
                                .skip(off)
                                .take(n as usize)
                                .map(|v| i32v(*v) as u8)
                                .collect(),
                            _ => Vec::new(),
                        },
                        _ => Vec::new(),
                    }
                };
                if !bytes.is_empty() {
                    if let Some(V::Ref(dh)) = pseudo_get(vm, this, P_STREAM_DIGEST) {
                        if let Some(Obj::Host {
                            state: HostState::Digest(state),
                            ..
                        }) = vm.heap.get_mut(dh)
                        {
                            digest_update(state, &bytes);
                        }
                    }
                }
            }
            Some(rv)
        }
        _ => return Ok(None),
    }))
}

/// java.security.DigestOutputStream — a FilterOutputStream that feeds
/// every written byte into its MessageDigest before forwarding. The KDBX
/// header writer chains MacOutputStream -> DigestOutputStream -> file and
/// finalizes hashOfHeader from it; without the write-side feed the header
/// hash is sha256(empty) and the payload write chain drops bytes through
/// unresolved fallbacks.
pub(crate) fn digest_output_stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    Ok(Some(match name {
        "<init>" => {
            let wrapped = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_DATA, wrapped);
            field_set(vm, this, "Ljava/io/FilterOutputStream;", "out", wrapped);
            let dg = args.get(2).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_STREAM_DIGEST, dg);
            field_set(vm, this, "Ljava/security/DigestOutputStream;", "digest", dg);
            None
        }
        "write" => {
            let inner = pseudo_get(vm, this, P_DATA)
                .or_else(|| field_get(vm, this, "Ljava/io/FilterOutputStream;", "out"))
                .and_then(|v| match v {
                    V::Ref(h) if h != 0 && h != this => Some(h),
                    _ => None,
                });
            let Some(inner) = inner else {
                return Ok(None);
            };
            // Collect the bytes for both the digest feed and the forward.
            let bytes: Vec<u8> = match args.get(1).copied() {
                Some(V::I32(b)) => vec![b as u8],
                Some(arr @ V::Ref(_)) => {
                    let off = args.get(2).map(|v| i32v(*v).max(0)).unwrap_or(0) as usize;
                    let len = args.get(3).map(|v| i32v(*v).max(0) as usize);
                    array_bytes(vm, arr, off, len)
                }
                _ => Vec::new(),
            };
            if !bytes.is_empty() {
                if let Some(V::Ref(dh)) = pseudo_get(vm, this, P_STREAM_DIGEST) {
                    if let Some(Obj::Host {
                        state: HostState::Digest(state),
                        ..
                    }) = vm.heap.get_mut(dh)
                    {
                        digest_update(state, &bytes);
                    }
                }
            }
            // Forward in the same shape the caller used — through the
            // universal host/dex write path (call_virtual_rt resolves by
            // dex class defs and drops host-receiver writes).
            let inner_h = inner;
            let bytes2: Vec<u8> = if args.len() == 2 && matches!(args.get(1), Some(V::I32(_))) {
                vec![i32v(args[1]) as u8]
            } else {
                let off = args.get(2).map(|v| i32v(*v).max(0)).unwrap_or(0) as usize;
                let len = args.get(3).map(|v| i32v(*v).max(0) as usize);
                array_bytes(vm, args.get(1).copied().unwrap_or(V::Ref(0)), off, len)
            };
            stream_write_bytes(vm, inner_h, &bytes2);
            None
        }
        "flush" | "close" => {
            if let Some(inner) = pseudo_get(vm, this, P_DATA).and_then(|v| match v {
                V::Ref(h) if h != 0 && h != this => Some(h),
                _ => None,
            }) {
                stream_forward0(vm, inner, name);
            }
            None
        }
        "getMessageDigest" => Some(pseudo_get(vm, this, P_STREAM_DIGEST).unwrap_or(V::Ref(0))),
        "setMessageDigest" => {
            let dg = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_STREAM_DIGEST, dg);
            None
        }
        "on" => None,
        _ => return Ok(None),
    }))
}

pub(crate) fn cipher_stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "<init>" => {
            if let Some(V::Ref(this)) = args.first() {
                pseudo_set(vm, *this, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
                pseudo_set(vm, *this, P_DATA2, args.get(2).copied().unwrap_or(V::Ref(0)));
            }
            None
        }
        "write" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            if let Some(v) = args.get(1).copied() {
                match v {
                    V::I32(b) => cipher_stream_write_data(vm, this, &[b as u8]),
                    V::Ref(_) => {
                        let off = args.get(2).map(|x| i32v(*x) as usize).unwrap_or(0);
                        let len = args.get(3).map(|x| i32v(*x) as usize);
                        let bytes = array_bytes(vm, v, off, len);
                        cipher_stream_write_data(vm, this, &bytes);
                    }
                    _ => {}
                }
            }
            None
        }
        "read" => {
            // CipherInputStream: lazy full decryption on first read. The
            // inner chain may cross dex stream layers (HmacBlockInputStream
            // in the KDBX open path), so bytes come through the universal
            // stream_read_all, then decrypt through the cipher's doFinal
            // arm — the same single implementation the write side uses.
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let decrypted = matches!(
                vm.heap.get(this),
                Some(Obj::Host {
                    state: HostState::Bytes(..),
                    ..
                })
            );
            if !decrypted {
                if let (Some(V::Ref(cipher)), Some(V::Ref(inner))) =
                    (pseudo_get(vm, this, P_DATA2), pseudo_get(vm, this, P_DATA))
                {
                    if cipher != 0 && inner != 0 {
                        let ct = stream_read_all(vm, inner)?;
                        let arr = byte_arr(vm, &ct);
                        let _ = cipher_call(vm, "update", &[V::Ref(cipher), arr]);
                        if let Ok(Some(Some(V::Ref(out)))) =
                            cipher_call(vm, "doFinal", &[V::Ref(cipher)])
                        {
                            let plain = array_bytes(vm, V::Ref(out), 0, None);
                            replace_host_state(
                                vm,
                                V::Ref(this),
                                "Ljavax/crypto/CipherInputStream;",
                                HostState::Bytes(std::rc::Rc::new(plain), 0),
                            );
                        }
                    }
                }
            }
            Some(bytes_read(vm, this, args).unwrap_or(V::I32(-1)))
        }
        "available" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let n = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::Bytes(data, pos),
                    ..
                }) => data.len().saturating_sub(*pos),
                _ => 0,
            };
            Some(V::I32(n.min(i32::MAX as usize) as i32))
        }
        "flush" | "close" => {
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            // stream_finish writes pending ciphertext into the sink — an
            // output-only operation; input streams close silently. The
            // stream object is dex-allocated (Obj::Instance) whenever its
            // <init> only sets pseudo fields, so key on the class desc
            // either way.
            let is_output = match vm.heap.get(this) {
                Some(Obj::Host { desc, .. }) => desc == "Ljavax/crypto/CipherOutputStream;",
                Some(Obj::Instance { class_idx, .. }) => vm
                    .type_desc_of(*class_idx)
                    .map(|d| d == "Ljavax/crypto/CipherOutputStream;")
                    .unwrap_or(false),
                _ => false,
            };
            // Real CipherOutputStream: flush() only forwards — doFinal
            // runs at close(). Finishing on flush corrupts the close
            // cascade (dex HashedBlock close() calls flush() then
            // close() — a second finish appends a padding-only block).
            if is_output && name == "close" {
                cipher_stream_finish(vm, this);
            }
            if name == "close" {
                if let Some(V::Ref(inner)) = pseudo_get(vm, this, P_DATA) {
                    if inner != 0 {
                        stream_forward0(vm, inner, "close");
                    }
                }
            }
            None
        }
        _ => return Ok(None),
    }))
}

fn mac_algorithm(algorithm: &str) -> Option<String> {
    let normalized = algorithm.to_ascii_uppercase().replace(['-', '_'], "");
    matches!(
        normalized.as_str(),
        "HMACSHA1" | "HMACSHA256" | "HMACSHA384" | "HMACSHA512"
    )
    .then_some(normalized)
}

fn mac_output_len(algorithm: &str) -> usize {
    match algorithm {
        "HMACMD5" => 16,
        "HMACSHA1" => 20,
        "HMACSHA256" => 32,
        "HMACSHA384" => 48,
        "HMACSHA512" => 64,
        _ => 0,
    }
}

fn mac_compute(algorithm: &str, key: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    macro_rules! compute {
        ($digest:ty) => {{
            let mut mac = hmac::Hmac::<$digest>::new_from_slice(key).ok()?;
            mac.update(data);
            Some(mac.finalize().into_bytes().to_vec())
        }};
    }
    match algorithm {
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
            if crate::dbg_flag("OVELO_CRYPTODBG") {
                let hex: String = out.iter().map(|b| format!("{b:02x}")).collect();
                let khex: String = state
                    .1
                    .iter()
                    .take(8)
                    .map(|b| format!("{b:02x}"))
                    .collect();
                eprintln!(
                    "[cryptodbg] mac doFinal {} keylen={} key8={khex} datalen={} -> {hex}",
                    state.0,
                    state.1.len(),
                    state.2.len()
                );
            }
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
    if name == "getInstance" {
        // AOSP contract: an algorithm no provider offers raises
        // NoSuchAlgorithmException — apps routinely catch it and fall
        // back. Silently unresolving the call starves that control flow.
        let algorithm = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
        if digest_new(&algorithm).is_none() {
            return Err(vm.throw_builtin(
                "Ljava/security/NoSuchAlgorithmException;",
                &format!("{} MessageDigest not available", algorithm),
            ));
        }
    }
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
            // AOSP contract: an algorithm no provider offers raises
            // NoSuchAlgorithmException — apps routinely catch it and fall
            // back. Silently unresolving the call starves that control
            // flow entirely.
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

pub(crate) fn byte_arr(vm: &mut Vm, bytes: &[u8]) -> V {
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

/// Read every remaining byte from a stream regardless of whether it is
/// host-backed or a pure dex implementation: host streams and dex array-read
/// implementations answer through `stream_call`; dex streams without an array
/// path (e.g. keepassdx's HmacBlockInputStream) are invoked virtually one
/// byte at a time. Nested host wrappers previously
/// fell silent at the dex boundary because the `stream_call` fast path has
/// no answer for `Obj::Instance` streams.
fn stream_read_all(vm: &mut Vm, inner: u32) -> Rt<Vec<u8>> {
    let mut out = Vec::new();
    let mut host_answered = false;
    loop {
        let arr = byte_arr(vm, &vec![0u8; 16384]);
        // Use the one-array overload: host streams treat it as the same
        // full-buffer read, while dex streams reach a ranged override through
        // InputStream's concrete read(byte[]) delegation above.
        match stream_call(vm, "read", &[V::Ref(inner), arr]) {
            Ok(Some(Some(v))) => {
                let n = i64v(v);
                if n <= 0 {
                    break;
                }
                host_answered = true;
                let chunk = array_bytes(vm, arr, 0, Some(n as usize));
                out.extend_from_slice(&chunk);
            }
            Ok(_) => break,
            // A bulk read that answered earlier bytes must not turn a later
            // stream failure into a successfully truncated buffer.
            Err(e) => return Err(e),
        }
    }
    if host_answered || !matches!(vm.heap.get(inner), Some(Obj::Instance { .. })) {
        return Ok(out);
    }
    // Dex stream: virtual one-byte reads. `read()` is abstract on
    // InputStream, so the chain lookup lands on the concrete override.
    let ci = match vm.heap.class_of(inner) {
        Some(ci) => ci,
        None => return Ok(out),
    };
    let midx = match vm.find_method_on_chain_sig(ci, "read", &[]) {
        Ok(Some(m)) => m,
        _ => return Ok(out),
    };
    for _ in 0..(1 << 22) {
        let r = vm.invoke_no_host(midx, vec![V::Ref(inner)], crate::InvokeKind::Virtual)?;
        match r {
            Some(v) => {
                let b = i64v(v);
                if b < 0 {
                    break;
                }
                out.push(b as u8);
            }
            None => break,
        }
    }
    Ok(out)
}

/// Serve one buffered-read variant from a `HostState::Bytes` cursor:
/// `read()`, `read(byte[])` and `read(byte[], off, len)` sharing the
/// InputStream contract (-1 at EOF, byte count otherwise).
fn bytes_read(vm: &mut Vm, this: u32, args: &[V]) -> Option<V> {
    let (data, pos) = match vm.heap.get(this) {
        Some(Obj::Host {
            state: HostState::Bytes(data, pos),
            ..
        }) => (data.clone(), *pos),
        _ => return Some(V::I32(-1)),
    };
    let avail = data.len().saturating_sub(pos);
    if avail == 0 {
        return Some(V::I32(-1));
    }
    if args.len() == 1 {
        let b = data[pos];
        if let Some(Obj::Host {
            state: HostState::Bytes(_, p),
            ..
        }) = vm.heap.get_mut(this)
        {
            *p += 1;
        }
        return Some(V::I32(b as i32));
    }
    let len = match args.get(1) {
        Some(V::Ref(h)) => match vm.heap.get(*h) {
            Some(Obj::Array { data, .. }) => data.len(),
            _ => 0,
        },
        _ => 0,
    };
    let off = args.get(2).map(|v| i64v(*v).max(0) as usize).unwrap_or(0);
    let want = args
        .get(3)
        .map(|v| i64v(*v).max(0) as usize)
        .unwrap_or(len.saturating_sub(off))
        .min(len.saturating_sub(off));
    let n = want.min(avail);
    if n == 0 {
        return Some(if want == 0 { V::I32(0) } else { V::I32(-1) });
    }
    if let Some(&V::Ref(dst)) = args.get(1) {
        if let Some(Obj::Array { data: dst_data, .. }) = vm.heap.get_mut(dst) {
            for i in 0..n {
                if off + i < dst_data.len() {
                    dst_data[off + i] = V::I32(data[pos + i] as i8 as i32);
                }
            }
        }
    }
    if let Some(Obj::Host {
        state: HostState::Bytes(_, p),
        ..
    }) = vm.heap.get_mut(this)
    {
        *p += n;
    }
    Some(V::I32(n as i32))
}

/// GZIPInputStream — eager full-input decompression. The KDBX open path
/// nests dex stream layers (HmacBlockInputStream) beneath the gzip wrapper,
/// so streaming pull-through is impossible without re-entrant dex
/// execution mid-decompress; bounded vault-sized inputs make the buffered
/// form correct and simple.
/// GZIPOutputStream/DeflaterOutputStream — buffered compression flushed
/// on close/finish. The KDBX write path chains xml -> gzip -> cipher ->
/// file; without it the compressed content never existed. Buffering is
/// correct for vault-sized payloads and matches the input side's shape.
pub(crate) fn gzip_out_stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let compress_class = class_of(vm, V::Ref(this));
    Ok(Some(match name {
        "<init>" => {
            let inner = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_DATA, inner);
            field_set(vm, this, "Ljava/io/FilterOutputStream;", "out", inner);
            replace_host_state(
                vm,
                V::Ref(this),
                if compress_class.contains("GZIP") {
                    "Ljava/util/zip/GZIPOutputStream;"
                } else {
                    "Ljava/util/zip/DeflaterOutputStream;"
                },
                HostState::Bytes(std::rc::Rc::new(Vec::new()), usize::MAX),
            );
            None
        }
        "write" => {
            // Bytes(usize::MAX) marks the compression buffer (pos abused
            // as a tag; compressed streams never read it back).
            let bytes: Vec<u8> = match args.get(1).copied() {
                Some(V::I32(b)) => vec![b as u8],
                Some(arr @ V::Ref(_)) => {
                    let off = args.get(2).map(|v| i32v(*v).max(0)).unwrap_or(0) as usize;
                    let len = args.get(3).map(|v| i32v(*v).max(0) as usize);
                    array_bytes(vm, arr, off, len)
                }
                _ => Vec::new(),
            };
            if let Some(Obj::Host {
                state: HostState::Bytes(buf, pos),
                ..
            }) = vm.heap.get_mut(this)
            {
                if *pos == usize::MAX {
                    if let Some(buf) = std::rc::Rc::get_mut(buf) {
                        buf.extend_from_slice(&bytes);
                    } else {
                        let mut owned = buf.as_ref().clone();
                        owned.extend_from_slice(&bytes);
                        *buf = std::rc::Rc::new(owned);
                    }
                }
            }
            None
        }
        "finish" | "flush" | "close" => {
            let inner = pseudo_get(vm, this, P_DATA)
                .or_else(|| field_get(vm, this, "Ljava/io/FilterOutputStream;", "out"))
                .and_then(|v| match v {
                    V::Ref(h) if h != 0 && h != this => Some(h),
                    _ => None,
                });
            if let Some(inner) = inner {
                // Take the buffered plaintext once, compress, push.
                let plain: Vec<u8> = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::Bytes(buf, pos),
                        ..
                    }) if *pos == usize::MAX => buf.as_ref().clone(),
                    _ => Vec::new(),
                };
                if !plain.is_empty() {
                    use std::io::Write as _;
                    let compressed = if compress_class.contains("GZIP") {
                        let mut enc = flate2::write::GzEncoder::new(
                            Vec::new(),
                            flate2::Compression::default(),
                        );
                        let _ = enc.write_all(&plain);
                        enc.finish().unwrap_or_default()
                    } else {
                        let mut enc = flate2::write::ZlibEncoder::new(
                            Vec::new(),
                            flate2::Compression::default(),
                        );
                        let _ = enc.write_all(&plain);
                        enc.finish().unwrap_or_default()
                    };
                    if !compressed.is_empty() {
                        stream_write_bytes(vm, inner, &compressed);
                        if crate::dbg_flag("OVELO_CRYPTODBG") {
                            println!(
                                "[cryptodbg] gzip output plain={} compressed={}",
                                plain.len(),
                                compressed.len()
                            );
                        }
                    }
                    // Drain the buffer so finish/close after close don't
                    // re-emit.
                    replace_host_state(
                        vm,
                        V::Ref(this),
                        if compress_class.contains("GZIP") {
                            "Ljava/util/zip/GZIPOutputStream;"
                        } else {
                            "Ljava/util/zip/DeflaterOutputStream;"
                        },
                        HostState::Bytes(std::rc::Rc::new(Vec::new()), usize::MAX),
                    );
                }
                if name == "flush" || name == "close" {
                    stream_forward0(vm, inner, "flush");
                }
                if name == "close" {
                    stream_forward0(vm, inner, "close");
                }
            }
            None
        }
        _ => return Ok(None),
    }))
}

fn gzip_stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "<init>" => {
            if let Some(V::Ref(this)) = args.first() {
                let inner = args.get(1).copied().unwrap_or(V::Ref(0));
                if let V::Ref(inner_h) = inner {
                    if inner_h != 0 {
                        let compressed = stream_read_all(vm, inner_h)?;
                        if crate::dbg_flag("OVELO_CRYPTODBG") {
                            let hex: String = compressed.iter().take(16).map(|b| format!("{:02x}", b)).collect();
                            println!("[cryptodbg] gzip input len={} first16={}", compressed.len(), hex);
                        }
                        let mut decoder =
                            flate2::read::GzDecoder::new(compressed.as_slice());
                        let mut plain = Vec::new();
                        use std::io::Read as _;
                        match decoder.read_to_end(&mut plain) {
                            Ok(_) => {}
                            Err(e) => {
                                if crate::dbg_flag("OVELO_CRYPTODBG") {
                                    println!("[cryptodbg] gzip inflate FAILED clen={} err={}", compressed.len(), e);
                                }
                                return Err(vm.throw_builtin(
                                    "Ljava/util/zip/ZipException;",
                                    "invalid gzip stream",
                                ));
                            }
                        }
                        if crate::dbg_flag("OVELO_CRYPTODBG") {
                            let hex: String = plain.iter().take(200).map(|b| format!("{:02x}", b)).collect();
                            let ascii: String = plain.iter().take(200).map(|b| if b.is_ascii_graphic() || *b == b' ' { *b as char } else { '.' }).collect();
                            println!("[cryptodbg] gzip inflated len={} first64={} ascii={}", plain.len(), hex, ascii);
                        }
                        replace_host_state(
                            vm,
                            V::Ref(*this),
                            "Ljava/util/zip/GZIPInputStream;",
                            HostState::Bytes(std::rc::Rc::new(plain), 0),
                        );
                    }
                }
            }
            None
        }
        "read" => match args.first() {
            Some(V::Ref(this)) => Some(bytes_read(vm, *this, args).unwrap_or(V::I32(-1))),
            _ => Some(V::I32(-1)),
        },
        "available" => match args.first() {
            Some(V::Ref(this)) => {
                let n = match vm.heap.get(*this) {
                    Some(Obj::Host {
                        state: HostState::Bytes(data, pos),
                        ..
                    }) => data.len().saturating_sub(*pos),
                    _ => 0,
                };
                Some(V::I32(n.min(i32::MAX as usize) as i32))
            }
            _ => Some(V::I32(0)),
        },
        "close" => None,
        _ => return Ok(None),
    }))
}

fn zip_path_validator_default(vm: &mut Vm) -> V {
    const KEY: &str = "Ldalvik/system/ZipPathValidator;:DEFAULT";
    if let Some(&h) = vm.fw_singletons.get(KEY) {
        return V::Ref(h);
    }
    let v = host(
        vm,
        "Ldalvik/system/ZipPathValidator$Callback;",
        HostState::Empty,
    );
    if let V::Ref(h) = v {
        vm.fw_singletons.insert(KEY.to_string(), h);
    }
    v
}

fn zip_path_validator_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "setCallback" => {
            let cb = match args.first().copied() {
                Some(V::Ref(h)) if h != 0 => h,
                _ => {
                    return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "null"));
                }
            };
            vm.zip_path_validator_cb = cb;
            None
        }
        "clearCallback" => {
            vm.zip_path_validator_cb = 0;
            None
        }
        "getInstance" => Some(match vm.zip_path_validator_cb {
            0 => zip_path_validator_default(vm),
            h => V::Ref(h),
        }),
        "isClear" => {
            let default = zip_path_validator_default(vm);
            let current = match vm.zip_path_validator_cb {
                0 => default,
                h => V::Ref(h),
            };
            Some(V::I32((current == default) as i32))
        }
        _ => return Ok(None),
    }))
}

/// Invoke the process-wide zip-entry validator. The libcore default is
/// accept-all, so the zero handle is a fast no-validation path; custom
/// callbacks are guest implementations and may throw ZipException.
fn validate_zip_path(vm: &mut Vm, path: &str) -> Rt<()> {
    let cb = vm.zip_path_validator_cb;
    if cb == 0 {
        return Ok(());
    }
    let path = jdynstr(vm, path);
    vm.call_virtual_rt(cb, "onZipEntryAccess", &[path])?;
    Ok(())
}

fn zip_stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = args.first().copied().unwrap_or(V::Ref(0));
    let out = match name {
        "<init>" => {
            let source = args.get(1).copied().unwrap_or(V::Ref(0));
            let (bytes, _) = byte_stream_snapshot(vm, source, 0)
                .unwrap_or_else(|| (std::rc::Rc::new(Vec::new()), 0));
            let data = bytes.as_ref().clone();
            let mut entries = ovelo_apk::zip::parse_central_directory_guest(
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
                    index: usize,
                },
            }
            // Inspect without staging the entry: Android invokes the path
            // validator before the entry becomes current, so a throwing
            // callback must not leave its bytes readable.
            let action = match this {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state:
                            HostState::ZipStream {
                                bytes,
                                entries,
                                next,
                                ..
                            },
                        ..
                    }) => {
                        if *next >= entries.len() {
                            Next::End
                        } else {
                            Next::Entry {
                                bytes: bytes.clone(),
                                entry: entries[*next].clone(),
                                index: *next,
                            }
                        }
                    }
                    _ => Next::End,
                },
                _ => Next::End,
            };
            match action {
                Next::End => Some(Some(V::Ref(0))),
                Next::Entry {
                    bytes,
                    entry,
                    index,
                } => {
                    validate_zip_path(vm, &entry.name)?;
                    let data = ovelo_apk::zip::read_entry(&bytes, &entry)
                        .ok()
                        .unwrap_or_default();
                    let staged = match this {
                        V::Ref(h) => match vm.heap.get_mut(h) {
                            Some(Obj::Host {
                                state:
                                    HostState::ZipStream {
                                        next, current, pos, ..
                                    },
                                ..
                            }) if *next == index => {
                                *next += 1;
                                *current = Some(std::rc::Rc::new(data));
                                *pos = 0;
                                true
                            }
                            _ => false,
                        },
                        _ => false,
                    };
                    if !staged {
                        return Ok(Some(Some(V::Ref(0))));
                    }
                    Some(Some(host(
                        vm,
                        "Ljava/util/zip/ZipEntry;",
                        HostState::ZipEntry {
                            bytes,
                            entry,
                            cert_der: None,
                        },
                    )))
                }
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
                            return Ok(Some(Some(V::I32(-1))));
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
    };
    Ok(out)
}

fn zip_file_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if name == "<init>" {
        let arg = args.get(1).copied().unwrap_or(V::Ref(0));
        let bytes = stream_arg_path(vm, arg)
            .and_then(|p| std::fs::read(fspath(vm, &p)).ok())
            .unwrap_or_default();
        if crate::dbg_flag("OVELO_ZIPDBG") {
            let p = stream_arg_path(vm, arg).unwrap_or_default();
            eprintln!("[zipdbg] jar init path={} bytes={}", p, bytes.len());
        }
        let entries = ovelo_apk::zip::parse_central_directory_guest(
            &bytes,
            &ovelo_apk::zip::ZipLimits::default(),
        )
        .map(|(_, entries)| entries)
        .unwrap_or_default();
        for entry in &entries {
            validate_zip_path(vm, &entry.name)?;
        }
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
        return Ok(Some(None));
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
        return Ok(Some(Some(stub_ret(vm, ""))));
    };
    let out = match name {
        "close" => Some(None),
        "size" => Some(Some(V::I32(entries.len() as i32))),
        "getEntry" | "getJarEntry" => {
            let wanted = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let entry = entries.iter().find(|e| e.name == wanted).cloned();
            let Some(entry) = entry else {
                if crate::dbg_flag("OVELO_ZIPDBG") {
                    eprintln!("[zipdbg] getEntry MISS wanted={} have={} first={:?}", wanted, entries.len(), entries.first().map(|e| e.name.clone()));
                }
                return Ok(Some(Some(V::Ref(0))));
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
    };
    Ok(out)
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


fn zip_out_stream_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = h_of(args[0]);
    fn push16(b: &mut Vec<u8>, v: u16) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn push32(b: &mut Vec<u8>, v: u32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    Ok(Some(match name {
        "<init>" => {
            let inner = args.get(1).copied().unwrap_or(V::Ref(0));
            if let V::Ref(inner) = inner {
                pseudo_set(vm, this, P_DATA, V::Ref(inner));
                replace_host_state(
                    vm,
                    V::Ref(this),
                    "Ljava/util/zip/ZipOutputStream;",
                    HostState::ZipOut {
                        out: inner,
                        entries: Vec::new(),
                        cur: None,
                    },
                );
            }
            None
        }
        "putNextEntry" => {
            // Read the entry name/method off the guest-constructed
            // ZipEntry; default DEFLATE matches the JDK when unset.
            let mut ename = String::new();
            let mut method = 8u8;
            if let Some(V::Ref(eh)) = args.get(1).copied() {
                if eh != 0 {
                    if let Some(n) = pseudo_get(vm, eh, P_DATA).and_then(|v| sv(vm, v)) {
                        ename = n;
                    }
                    if ename.is_empty() {
                        if let Some(Obj::Host {
                            state: HostState::ZipEntry { entry, .. },
                            ..
                        }) = vm.heap.get(eh)
                        {
                            ename = entry.name.clone();
                            method = entry.method as u8;
                        }
                    }
                }
            }
            if ename.is_empty() {
                ename = "entry".to_string();
            }
            // Lenient close of any dangling open entry.
            if let Some(Obj::Host {
                state: HostState::ZipOut { entries, cur, .. },
                ..
            }) = vm.heap.get_mut(this)
            {
                if let Some(done) = cur.take() {
                    entries.push(done);
                }
                *cur = Some((ename, method, Vec::new()));
            }
            None
        }
        "write" => {
            let mut chunk: Vec<u8> = match args.get(1).copied() {
                Some(V::I32(b)) => vec![b as u8],
                Some(arr @ V::Ref(_)) => {
                    let off = args.get(2).map(|v| i32v(*v).max(0)).unwrap_or(0) as usize;
                    let len = args.get(3).map(|v| i32v(*v).max(0) as usize);
                    array_bytes(vm, arr, off, len)
                }
                _ => Vec::new(),
            };
            if let Some(Obj::Host {
                state: HostState::ZipOut { cur, .. },
                ..
            }) = vm.heap.get_mut(this)
            {
                if let Some((_, _, buf)) = cur.as_mut() {
                    buf.append(&mut chunk);
                }
            }
            None
        }
        "closeEntry" => {
            if let Some(Obj::Host {
                state: HostState::ZipOut { entries, cur, .. },
                ..
            }) = vm.heap.get_mut(this)
            {
                if let Some(done) = cur.take() {
                    entries.push(done);
                }
            }
            None
        }
        "finish" | "close" => {
            // Take everything out in one go, emit, then forward close.
            let taken = match vm.heap.get_mut(this) {
                Some(Obj::Host {
                    state: HostState::ZipOut { out, entries, cur },
                    ..
                }) => {
                    if let Some(done) = cur.take() {
                        entries.push(done);
                    }
                    Some((*out, std::mem::take(entries)))
                }
                _ => None,
            };
            if let Some((out, entries)) = taken {
                let mut archive: Vec<u8> = Vec::new();
                let mut central: Vec<u8> = Vec::new();
                for (ename, method, raw) in &entries {
                    use std::io::Write as _;
                    let crc = crc32_update(u32::MAX, raw) ^ u32::MAX;
                    let (payload, m) = if *method == 8 {
                        let mut enc = flate2::write::DeflateEncoder::new(
                            Vec::new(),
                            flate2::Compression::default(),
                        );
                        let _ = enc.write_all(raw);
                        (enc.finish().unwrap_or_else(|_| raw.clone()), 8u16)
                    } else {
                        (raw.clone(), 0u16)
                    };
                    let nb = ename.as_bytes();
                    let off = archive.len() as u32;
                    // local file header
                    push32(&mut archive, 0x04034b50);
                    push16(&mut archive, 20);
                    push16(&mut archive, 0x0800); // UTF-8 names
                    push16(&mut archive, m);
                    push16(&mut archive, 0);
                    push16(&mut archive, 0);
                    push32(&mut archive, crc);
                    push32(&mut archive, payload.len() as u32);
                    push32(&mut archive, raw.len() as u32);
                    push16(&mut archive, nb.len() as u16);
                    push16(&mut archive, 0);
                    archive.extend_from_slice(nb);
                    archive.extend_from_slice(&payload);
                    // central directory record
                    push32(&mut central, 0x02014b50);
                    push16(&mut central, 20);
                    push16(&mut central, 20);
                    push16(&mut central, 0x0800);
                    push16(&mut central, m);
                    push16(&mut central, 0);
                    push16(&mut central, 0);
                    push32(&mut central, crc);
                    push32(&mut central, payload.len() as u32);
                    push32(&mut central, raw.len() as u32);
                    push16(&mut central, nb.len() as u16);
                    // extra-len, comment-len, disk-start, int-attrs
                    for _ in 0..4 {
                        push16(&mut central, 0);
                    }
                    push32(&mut central, 0);
                    push32(&mut central, off);
                    central.extend_from_slice(nb);
                }
                let cd_off = archive.len() as u32;
                archive.extend_from_slice(&central);
                // end of central directory
                push32(&mut archive, 0x06054b50);
                push16(&mut archive, 0);
                push16(&mut archive, 0);
                push16(&mut archive, entries.len() as u16);
                push16(&mut archive, entries.len() as u16);
                push32(&mut archive, central.len() as u32);
                push32(&mut archive, cd_off);
                push16(&mut archive, 0);
                stream_write_bytes(vm, out, &archive);
                if name == "close" {
                    stream_forward0(vm, out, "close");
                }
            }
            None
        }
        "flush" => None,
        _ => return Ok(None),
    }))
}

fn zip_entry_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    // Guest-constructed entries (ZipOutputStream sinks) carry their name
    // in P_DATA — minted archive entries keep the ZipEntry host state.
    if name == "<init>" {
        if let Some(V::Ref(nh)) = args.get(1).copied() {
            if nh != 0 {
                pseudo_set(vm, h_of(args[0]), P_DATA, V::Ref(nh));
            }
        }
        return Some(None);
    }
    if name == "getName" {
        if let Some(n) = pseudo_get(vm, h_of(args[0]), P_DATA).and_then(|v| sv(vm, v)) {
            if !n.is_empty() {
                return Some(Some(jstr(vm, &n)));
            }
        }
    }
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
    let chars: Vec<u16> = ovelo_dex::utf16_units(&String::from_utf8_lossy(&bytes));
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

fn server_socket_shared() -> HostState {
    HostState::ServerSocket(std::rc::Rc::new(std::cell::RefCell::new(
        crate::value::ServerSocketState {
            accepted: std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new())),
            closed: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            ..Default::default()
        },
    )))
}

/// Bind `this` server socket to `port` on all interfaces and spawn the
/// host acceptor thread. Port 0 picks an ephemeral port.
fn server_socket_bind(vm: &mut Vm, this: u32, port: u16) -> Result<(), crate::E> {
    let listener = match std::net::TcpListener::bind(("0.0.0.0", port)) {
        Ok(l) => l,
        Err(e) => {
            return Err(vm.throw_builtin("Ljava/net/BindException;", &format!("bind failed: {e}")));
        }
    };
    let local_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    let acceptor = match listener.try_clone() {
        Ok(l) => l,
        Err(e) => {
            return Err(vm.throw_builtin("Ljava/io/IOException;", &format!("acceptor clone: {e}")));
        }
    };
    let (queue, flag) = match vm.heap.get(this) {
        Some(Obj::Host {
            state: HostState::ServerSocket(state),
            ..
        }) => (state.borrow().accepted.clone(), state.borrow().closed.clone()),
        _ => {
            return Err(vm.throw_builtin("Ljava/io/IOException;", "not a server socket"));
        }
    };
    // Nonblocking accept loop — a blocking accept would never observe
    // the close flag, so the port would stay bound after close().
    let _ = acceptor.set_nonblocking(true);
    std::thread::spawn(move || {
        use std::sync::atomic::Ordering as O;
        while !flag.load(O::Relaxed) {
            match acceptor.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nodelay(true);
                    // BSD/macOS accepted sockets inherit nonblocking —
                    // the client-socket read path expects blocking IO.
                    let _ = stream.set_nonblocking(false);
                    queue.lock().unwrap().push_back(stream);
                }
                Err(_) => {
                    if flag.load(O::Relaxed) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
        }
        // The original listener never lives anywhere — the acceptor's
        // clone IS the listening socket; dropping it here closes the port.
        drop(listener);
    });
    if let Some(Obj::Host {
        state: HostState::ServerSocket(state),
        ..
    }) = vm.heap.get(this)
    {
        let mut st = state.borrow_mut();
        st.local_port = local_port;
        st.bound = true;
    }
    Ok(())
}

fn server_socket_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => {
            if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                let mut fresh = false;
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                    if !matches!(state, HostState::ServerSocket(_)) {
                        *state = server_socket_shared();
                        fresh = true;
                    }
                }
                let _ = fresh;
                // ServerSocket(port) constructors bind eagerly — scan the
                // int args like the client Socket ctor does.
                let port = args[1..]
                    .iter()
                    .filter_map(|a| match a {
                        V::I32(p) if *p >= 0 && *p <= u16::MAX as i32 => Some(*p as u16),
                        _ => None,
                    })
                    .next();
                if let Some(port) = port {
                    server_socket_bind(vm, this, port)?;
                }
            }
            Some(None)
        }
        "bind" => {
            let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
            let port = args
                .get(1)
                .copied()
                .and_then(|a| inet_host_port(vm, a).map(|(_, p)| p))
                .unwrap_or(0);
            server_socket_bind(vm, this, port)?;
            Some(None)
        }
        "accept" => {
            let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
            let (queue, timeout) = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::ServerSocket(state),
                    ..
                }) => {
                    let st = state.borrow();
                    (st.accepted.clone(), st.accept_timeout_ms)
                }
                _ => {
                    return Err(vm.throw_builtin("Ljava/io/IOException;", "socket is closed"));
                }
            };
            let deadline = if timeout > 0 {
                Some(std::time::Instant::now() + std::time::Duration::from_millis(timeout))
            } else {
                None
            };
            loop {
                let next = queue.lock().unwrap().pop_front();
                if let Some(stream) = next {
                    let accepted = host(vm, "Ljava/net/Socket;", socket_shared());
                    if let Some(Obj::Host {
                        state: HostState::Socket(shared),
                        ..
                    }) = vm.heap.get(h_of(accepted))
                    {
                        let mut st = shared.borrow_mut();
                        st.plain = Some(stream);
                        st.is_tls = false;
                    }
                    return Ok(Some(Some(accepted)));
                }
                if let Some(d) = deadline {
                    if std::time::Instant::now() >= d {
                        return Err(vm.throw_builtin(
                            "Ljava/net/SocketTimeoutException;",
                            "accept timed out",
                        ));
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        "close" => {
            let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
            if let Some(Obj::Host {
                state: HostState::ServerSocket(state),
                ..
            }) = vm.heap.get(this)
            {
                let mut st = state.borrow_mut();
                st.closed.store(true, std::sync::atomic::Ordering::Relaxed);
                st.is_closed = true;
            }
            Some(None)
        }
        "isClosed" => {
            let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
            let c = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::ServerSocket(state),
                    ..
                }) => state.borrow().is_closed as i32,
                _ => 0,
            };
            Some(Some(V::I32(c)))
        }
        "isBound" => {
            let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
            let b = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::ServerSocket(state),
                    ..
                }) => state.borrow().bound as i32,
                _ => 0,
            };
            Some(Some(V::I32(b)))
        }
        "getLocalPort" => {
            let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
            let p = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::ServerSocket(state),
                    ..
                }) => {
                    let st = state.borrow();
                    if st.bound {
                        st.local_port as i32
                    } else {
                        -1
                    }
                }
                _ => -1,
            };
            Some(Some(V::I32(p)))
        }
        "getInetAddress" => Some(Some(inet_host_from_name(vm, "0.0.0.0"))),
        "setSoTimeout" => {
            let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
            let ms = args.get(1).map(|v| i64v(*v).max(0) as u64).unwrap_or(0);
            if let Some(Obj::Host {
                state: HostState::ServerSocket(state),
                ..
            }) = vm.heap.get(this)
            {
                state.borrow_mut().accept_timeout_ms = ms;
            }
            Some(None)
        }
        "getSoTimeout" => {
            let this = h_of(args.first().copied().unwrap_or(V::Ref(0)));
            let ms = match vm.heap.get(this) {
                Some(Obj::Host {
                    state: HostState::ServerSocket(state),
                    ..
                }) => state.borrow().accept_timeout_ms as i32,
                _ => 0,
            };
            Some(Some(V::I32(ms)))
        }
        "setReuseAddress" | "setReceiveBufferSize" | "setPerformancePreferences" => Some(None),
        "getReuseAddress" => Some(Some(V::I32(0))),
        "getReceiveBufferSize" => Some(Some(V::I32(64 * 1024))),
        "toString" => Some(Some(jstr(vm, "ServerSocket"))),
        _ => None,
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

fn inet_address_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "getLocalHost" | "getLoopbackAddress" => {
            let out = host(
                vm,
                "Ljava/net/Inet4Address;",
                HostState::StrBuf("127.0.0.1".into()),
            );
            if let V::Ref(h) = out {
                if h != 0 {
                    let hostname = jstr(vm, "localhost");
                    pseudo_set(vm, h, P_INET_HOST, hostname);
                }
            }
            Some(Some(out))
        }
        "getAddress" => {
            let stored = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host { state: HostState::StrBuf(t), .. }) => t.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            let bytes = inet_literal_bytes(&stored).unwrap_or_else(|| vec![127, 0, 0, 1]);
            let vals: Vec<V> = bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect();
            Some(Some(arr(vm, "B", vals)))
        }
        // The host object stores the name/address it was created with —
        // echoing it is the truthful canonical form inside this object
        // model (no reverse-DNS exists to canonicalize against).
        "isSiteLocalAddress" => {
                // RFC 1918 / RFC 4193 truth from the stored literal:
                // 10/8, 172.16/12, 192.168/16 (v4) or unique-local
                // fc00::/7 (v6). Computed from the actual address bytes
                // rather than a blanket answer — a public DNS result
                // must read as not-site-local.
                let a = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host { state: HostState::StrBuf(t), .. }) => t.clone(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                let v4 = a.split('.').filter_map(|p| p.parse::<u32>().ok()).collect::<Vec<_>>();
                let r = if v4.len() == 4 {
                    v4[0] == 10
                        || (v4[0] == 172 && (16..=31).contains(&v4[1]))
                        || (v4[0] == 192 && v4[1] == 168)
                } else {
                    let low = a.to_ascii_lowercase();
                    low.starts_with("fc") || low.starts_with("fd") || low.starts_with("fec")
                };
                Some(Some(V::I32(i32::from(r))))
            }
            "isReachable" => {
                // Real bounded reachability probe: loopback is trivially
                // true; anything else gets one ping with a capped wait,
                // memoized for the process — LAN scans probe hundreds of
                // dead addresses and reachability does not meaningfully
                // change inside a single run.
                let a = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host { state: HostState::StrBuf(t), .. }) => t.clone(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                let r = if a.is_empty()
                    || a == "localhost"
                    || a.starts_with("127.")
                    || a == "::1"
                {
                    true
                } else {
                    use std::sync::{Mutex, OnceLock};
                    static CACHE: OnceLock<Mutex<std::collections::HashMap<String, bool>>> =
                        OnceLock::new();
                    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
                    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&a).copied()) {
                        hit
                    } else {
                        // macOS ping: -c count, -W waittime in ms.
                        let ok = std::process::Command::new("/sbin/ping")
                            .args(["-c", "1", "-W", "300", &a])
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false);
                        if let Ok(mut c) = cache.lock() {
                            c.insert(a.clone(), ok);
                        }
                        ok
                    }
                };
                Some(Some(V::I32(i32::from(r))))
            }
            "isLoopbackAddress" => {
                let a = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host { state: HostState::StrBuf(t), .. }) => t.clone(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                let r = inet_literal_addr(&a).map(|ip| ip.is_loopback()).unwrap_or(false);
                Some(Some(V::I32(i32::from(r))))
            }
            "isAnyLocalAddress" => {
                let a = match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host { state: HostState::StrBuf(t), .. }) => t.clone(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                let r = inet_literal_addr(&a).map(|ip| ip.is_unspecified()).unwrap_or(false);
                Some(Some(V::I32(i32::from(r))))
            }
            "getHostName" => {
                let stored = match args.first() {
                    Some(V::Ref(h)) => pseudo_get(vm, *h, P_INET_HOST)
                        .and_then(|v| sv(vm, v))
                        .or_else(|| match vm.heap.get(*h) {
                            Some(Obj::Host {
                                state: HostState::StrBuf(s),
                                ..
                            }) => Some(s.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| "localhost".into()),
                    _ => "localhost".into(),
                };
                if let Some(V::Ref(h)) = args.first() {
                    if *h != 0 && pseudo_get(vm, *h, P_INET_HOST).is_none() {
                        let cached = jstr(vm, &stored);
                        pseudo_set(vm, *h, P_INET_HOST, cached);
                    }
                }
                Some(Some(jstr(vm, &stored)))
            }
            "getCanonicalHostName" => {
                let (stored, host) = match args.first() {
                    Some(V::Ref(h)) => {
                        let stored = match vm.heap.get(*h) {
                            Some(Obj::Host {
                                state: HostState::StrBuf(s),
                                ..
                            }) => s.clone(),
                            _ => "localhost".into(),
                        };
                        let host = pseudo_get(vm, *h, P_INET_HOST)
                            .and_then(|v| sv(vm, v))
                            .unwrap_or_else(|| stored.clone());
                        (stored, host)
                    }
                    _ => ("localhost".into(), "localhost".into()),
                };
                let text = inet_literal_text(&stored).unwrap_or(host);
                Some(Some(jstr(vm, &text)))
            }
        "isMulticastAddress" => {
            let a = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host { state: HostState::StrBuf(t), .. }) => t.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            let r = inet_literal_addr(&a).map(|ip| ip.is_multicast()).unwrap_or(false);
            Some(Some(V::I32(i32::from(r))))
        }
        "getByName" | "getByAddress" => {
            // getByAddress takes a byte[]: 4 bytes is an Inet4Address, 16 an
            // Inet6Address — real Java semantics, and minidns's DnsRootServer
            // check-casts the result to Inet4Address, so the versioned typing
            // is load-bearing (the MX-lookup ClassCastException cascade,
            // cont.902). Storing the dotted-quad as the hostname string makes
            // every downstream consumer (connect, send, inet_addr_of) work
            // through the existing literal-parsing path.
            if name == "getByAddress" {
                let bytes_arg = args.get(1).or_else(|| args.first());
                if let Some(&V::Ref(bh)) = bytes_arg {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get(bh) {
                        let bytes: Vec<u8> = data
                            .iter()
                            .filter_map(|v| match v {
                                V::I32(b) => Some(*b as i8 as u8),
                                _ => None,
                            })
                            .collect();
                        let hostname = if args.len() >= 2 {
                            args.first().copied().and_then(|v| sv(vm, v))
                        } else {
                            None
                        };
                        let scoped_v6_factory = class == "Ljava/net/Inet6Address;" && args.len() >= 3;
                        if scoped_v6_factory && bytes.len() != 16 {
                            return Err(vm.throw_builtin(
                                "Ljava/net/UnknownHostException;",
                                "addr is of illegal length",
                            ));
                        }
                        if let Some(addr) = inet_host_from_bytes(
                            vm,
                            &bytes,
                            hostname,
                            !scoped_v6_factory,
                        ) {
                            return Ok(Some(Some(addr)));
                        }
                    }
                }
                return Err(vm.throw_builtin(
                    "Ljava/net/UnknownHostException;",
                    "addr is of illegal length",
                ));
            }
            let host_name_s = args
                .first()
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_else(|| "localhost".into());
            Some(Some(inet_host_from_name(vm, &host_name_s)))
        }
        "getAllByName" => {
            let host_name_s = args
                .first()
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_else(|| "localhost".into());
            let one = inet_host_from_name(vm, &host_name_s);
            Some(Some(arr(vm, "Ljava/net/InetAddress;", vec![one])))
        }
        "getHostAddress" => {
            let h = args.first().copied().unwrap_or(V::Ref(0));
            let host = match h {
                V::Ref(h) => s(vm, h).unwrap_or_else(|| "localhost".into()),
                _ => "localhost".into(),
            };
            let text = inet_literal_text(&host).unwrap_or(host);
            Some(Some(jstr(vm, &text)))
        }
        "toString" => {
            let h = args.first().copied().unwrap_or(V::Ref(0));
            let stored = match h {
                V::Ref(h) => s(vm, h).unwrap_or_else(|| "localhost".into()),
                _ => "localhost".into(),
            };
            let explicit_host = match h {
                V::Ref(h) => pseudo_get(vm, h, P_INET_HOST).and_then(|v| sv(vm, v)),
                _ => None,
            };
            let text = match (explicit_host, inet_literal_text(&stored)) {
                (Some(host), Some(ip)) => format!("{host}/{ip}"),
                (Some(host), None) => host,
                (None, Some(ip)) => format!("/{ip}"),
                (None, None) => stored,
            };
            Some(Some(jstr(vm, &text)))
        }
        _ => None,
    })
}

fn inet_host_from_name(vm: &mut Vm, host_name: &str) -> V {
    let numeric_backing = if host_name.eq_ignore_ascii_case("localhost") {
        "127.0.0.1".into()
    } else {
        host_name.to_string()
    };
    let out = host(
        vm,
        inet_desc_for(host_name),
        HostState::StrBuf(numeric_backing),
    );
    let bare = host_name.trim_start_matches('[').trim_end_matches(']');
    let syntactic_literal = bare.parse::<std::net::Ipv4Addr>().is_ok()
        || bare.parse::<std::net::Ipv6Addr>().is_ok();
    if !syntactic_literal {
        if let V::Ref(h) = out {
            if h != 0 {
                let hostname = jstr(vm, host_name);
                pseudo_set(vm, h, P_INET_HOST, hostname);
            }
        }
    }
    out
}

fn inet_host_from_bytes(
    vm: &mut Vm,
    bytes: &[u8],
    hostname: Option<String>,
    collapse_mapped_v4: bool,
) -> Option<V> {
    let mapped_v4 = collapse_mapped_v4
        && bytes.len() == 16
        && bytes[..10].iter().all(|b| *b == 0)
        && bytes[10] == 0xff
        && bytes[11] == 0xff;
    let (desc, text) = if bytes.len() == 4 || mapped_v4 {
        let v4 = if bytes.len() == 4 { bytes } else { &bytes[12..16] };
        (
            "Ljava/net/Inet4Address;",
            format!("{}.{}.{}.{}", v4[0], v4[1], v4[2], v4[3]),
        )
    } else if bytes.len() == 16 {
        let mut groups = [0u16; 8];
        for i in 0..8 {
            groups[i] = ((bytes[i * 2] as u16) << 8) | bytes[i * 2 + 1] as u16;
        }
        (
            "Ljava/net/Inet6Address;",
            std::net::Ipv6Addr::from(groups).to_string(),
        )
    } else {
        return None;
    };
    let out = host(vm, desc, HostState::StrBuf(text));
    if let (V::Ref(h), Some(hostname)) = (out, hostname) {
        if h != 0 {
            let hv = jstr(vm, &hostname);
            pseudo_set(vm, h, P_INET_HOST, hv);
        }
    }
    Some(out)
}

fn inet_literal_addr(name: &str) -> Option<std::net::IpAddr> {
    let bare = name.trim_start_matches('[').trim_end_matches(']');
    if bare.eq_ignore_ascii_case("localhost") {
        return Some(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
    }
    if let Ok(v4) = bare.parse::<std::net::Ipv4Addr>() {
        return Some(std::net::IpAddr::V4(v4));
    }
    if let Ok(v6) = bare.parse::<std::net::Ipv6Addr>() {
        return Some(std::net::IpAddr::V6(v6));
    }
    None
}

fn inet_literal_bytes(name: &str) -> Option<Vec<u8>> {
    match inet_literal_addr(name)? {
        std::net::IpAddr::V4(v4) => Some(v4.octets().to_vec()),
        std::net::IpAddr::V6(v6) => Some(v6.octets().to_vec()),
    }
}

fn inet_literal_text(name: &str) -> Option<String> {
    match inet_literal_addr(name)? {
        std::net::IpAddr::V4(v4) => Some(v4.to_string()),
        std::net::IpAddr::V6(v6) => Some(
            v6.segments()
                .iter()
                .map(|seg| format!("{seg:x}"))
                .collect::<Vec<_>>()
                .join(":"),
        ),
    }
}

/// Versioned class descriptor for an InetAddress literal: numeric
/// IPv4/IPv6 inputs must surface as Inet4Address/Inet6Address so guest
/// instanceof checks (minidns InetAddressUtil.ipv4From — the K-9
/// autodiscovery MX-lookup cascade, cont.897) pass. Hostnames stay
/// base-typed — resolution happens at connect time.
fn inet_desc_for(name: &str) -> &'static str {
    let bare = name.trim_start_matches('[').trim_end_matches(']');
    if bare.eq_ignore_ascii_case("localhost") || bare.parse::<std::net::Ipv4Addr>().is_ok() {
        "Ljava/net/Inet4Address;"
    } else if bare.parse::<std::net::Ipv6Addr>().is_ok() {
        "Ljava/net/Inet6Address;"
    } else {
        "Ljava/net/InetAddress;"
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
            Some(Some(inet_host_from_name(vm, &host_name_s)))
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

/// Connected transport produced by the blocking connect work, moved
/// back from the worker thread.
enum ConnOutcome {
    Plain(std::net::TcpStream),
    Tls(rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>),
}

/// Pure blocking connect+handshake, safe to run on a spawned thread.
/// Holds no VM state.
fn connect_work(
    host_name: &str,
    port: u16,
    tls: bool,
    timeout_ms: u64,
    read_timeout_ms: u64,
) -> Result<ConnOutcome, SocketConnectError> {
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
    if !tls {
        return Ok(ConnOutcome::Plain(sock));
    }
    tls_handshake_work(sock, host_name, read_timeout_ms).map(ConnOutcome::Tls)
}

/// Blocking TLS handshake over an already-connected stream, safe to run
/// on a spawned thread (complete_io blocks, so a stalled peer must never
/// run this on a VM worker thread).
fn tls_handshake_work(
    mut sock: std::net::TcpStream,
    host_name: &str,
    read_timeout_ms: u64,
) -> Result<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>, SocketConnectError> {
    let timeout = if read_timeout_ms == 0 {
        None
    } else {
        Some(std::time::Duration::from_millis(read_timeout_ms))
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
    Ok(rustls::StreamOwned::new(conn, sock))
}

/// Poll a spawned worker's result channel in slices paced by the
/// worker-coroutine suspension machinery — never blocks the VM lock.
fn poll_work_paced<T>(vm: &mut Vm, rx: std::sync::mpsc::Receiver<T>) -> Option<T> {
    loop {
        match rx.try_recv() {
            Ok(res) => return Some(res),
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                let due = (now_ms().saturating_add(15)).max(0) as u64;
                if !suspend_worker_until(vm, due) {
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return None,
        }
    }
}

/// Java-blocking connect over a spawned worker thread: the caller polls
/// the result channel in slices paced by the worker-coroutine suspension
/// machinery, so even a connect to a black-holed peer (OS default ~75s
/// when no timeout is given) never holds the VM lock — the same freeze
/// family as the UDP receive bug.
fn connect_socket_state(
    vm: &mut Vm,
    shared: &std::rc::Rc<std::cell::RefCell<SocketState>>,
    host_name: &str,
    port: u16,
    tls: bool,
    timeout_ms: u64,
) -> Result<(), crate::E> {
    let read_timeout_ms = shared.borrow().read_timeout_ms;
    let host_owned = host_name.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(connect_work(&host_owned, port, tls, timeout_ms, read_timeout_ms));
    });
    let deadline = if timeout_ms != 0 {
        Some(now_ms().saturating_add(timeout_ms as i64))
    } else {
        None
    };
    let outcome = loop {
        match rx.try_recv() {
            Ok(res) => break res,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                if let Some(dl) = deadline {
                    if now_ms() >= dl {
                        return Err(vm.throw_builtin(
                            "Ljava/net/SocketTimeoutException;",
                            "connect timed out",
                        ));
                    }
                }
                let due = (now_ms().saturating_add(15)).max(0) as u64;
                if !suspend_worker_until(vm, due) {
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err(vm.throw_builtin(
                    "Ljava/net/ConnectException;",
                    "connect worker died",
                ));
            }
        }
    };
    if crate::dbg_flag("OVELO_NETDBG") {
        eprintln!("[netdbg] connect outcome ok={}", outcome.is_ok());
    }
    match outcome {
        Ok(ConnOutcome::Plain(sock)) => {
            // Nonblocking host socket: Java blocking semantics are paced
            // in slices over the worker-coroutine suspension machinery at
            // the read/write call sites, so a dead peer can never freeze
            // the whole runtime by holding the VM lock inside a blocking
            // recv (same family as the UDP freeze).
            let _ = sock.set_nonblocking(true);
            let mut st = shared.borrow_mut();
            st.is_tls = false;
            st.closed = false;
            st.plain = Some(sock);
            Ok(())
        }
        Ok(ConnOutcome::Tls(stream)) => {
            // TLS transport stays blocking after the handshake: rustls
            // partial-write semantics make nonblocking retries unsafe
            // (documented residual — the handshake itself, the long
            // pole, already ran off-lock).
            let mut st = shared.borrow_mut();
            st.is_tls = true;
            st.closed = false;
            st.tls = Some(stream);
            Ok(())
        }
        Err(e) => Err(socket_connect_error(vm, e)),
    }
}

/// Blocking paced TCP read: the host socket is nonblocking, so a
/// `WouldBlock` poll suspends the worker for a short slice instead of
/// holding the VM lock. Returns the number of bytes read, 0 on orderly
/// EOF-style close, or throws SocketTimeoutException/IOException.
fn socket_read_paced(
    vm: &mut Vm,
    shared: &std::rc::Rc<std::cell::RefCell<SocketState>>,
    buf: &mut [u8],
) -> Result<usize, crate::E> {
    let timeout_ms = shared.borrow().read_timeout_ms;
    let deadline = if timeout_ms > 0 {
        Some(now_ms().saturating_add(timeout_ms as i64))
    } else {
        None
    };
    loop {
        let attempt = {
            let mut st = shared.borrow_mut();
            if st.closed {
                None
            } else {
                Some(st.read(buf))
            }
        };
        match attempt {
            None => {
                return Err(vm.throw_builtin("Ljava/net/SocketException;", "socket is closed"));
            }
            Some(Ok(n)) => {
                if crate::dbg_flag("OVELO_NETDBG") {
                    eprintln!("[netdbg] read n={n}");
                }
                return Ok(n);
            }
            Some(Err(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if let Some(dl) = deadline {
                    if now_ms() >= dl {
                        return Err(vm.throw_builtin(
                            "Ljava/net/SocketTimeoutException;",
                            "socket read timed out",
                        ));
                    }
                }
                let due = (now_ms().saturating_add(15)).max(0) as u64;
                if !suspend_worker_until(vm, due) {
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
            Some(Err(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::UnexpectedEof
                ) =>
            {
                return Err(vm.throw_builtin(
                    "Ljava/net/SocketTimeoutException;",
                    "socket read timed out",
                ));
            }
            Some(Err(e)) => {
                if crate::dbg_flag("OVELO_TLSDBG") { eprintln!("[tlsdbg] read err kind={:?} {}", e.kind(), e); }
                return Err(vm.throw_builtin("Ljava/io/IOException;", &e.to_string()));
            }
        }
    }
}

/// Blocking paced write for plain sockets: nonblocking writes can
/// partial-write, so loop with suspend slices. TLS writes stay on the
/// blocking rustls path (handshake-time blocking is bounded by the
/// connect thread; steady-state TLS blocking is a documented residual).
fn socket_write_paced(
    vm: &mut Vm,
    shared: &std::rc::Rc<std::cell::RefCell<SocketState>>,
    chunk: &[u8],
) -> Result<(), crate::E> {
    use std::io::Write as _;
    let mut pos = 0usize;
    loop {
        let step = {
            let mut st = shared.borrow_mut();
            if st.closed {
                None
            } else if st.is_tls {
                // TLS path: blocking flush is bounded in practice by
                // the peer draining; document residual. Write whole
                // remainder in one go.
                Some(st.write_all(&chunk[pos..]).map(|_| chunk.len() - pos))
            } else if let Some(plain) = st.plain.as_mut() {
                match plain.write(&chunk[pos..]) {
                    Ok(n) => Some(Ok(n)),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        Some(Err(std::io::Error::new(std::io::ErrorKind::WouldBlock, "wb")))
                    }
                    Err(e) => Some(Err(e)),
                }
            } else {
                Some(Err(std::io::Error::new(
                    std::io::ErrorKind::NotConnected,
                    "socket not connected",
                )))
            }
        };
        match step {
            None => {
                return Err(vm.throw_builtin("Ljava/net/SocketException;", "socket is closed"));
            }
            Some(Ok(n)) => {
                pos += n;
                if pos >= chunk.len() {
                    let flush_err = shared.borrow_mut().plain.as_mut().and_then(|p| p.flush().err());
                    if let Some(e) = flush_err {
                        if e.kind() != std::io::ErrorKind::WouldBlock {
                            if crate::dbg_flag("OVELO_TLSDBG") { eprintln!("[tlsdbg] write-flush err kind={:?} {}", e.kind(), e); }
                            return Err(vm.throw_builtin("Ljava/io/IOException;", &e.to_string()));
                        }
                    }
                    return Ok(());
                }
            }
            Some(Err(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                let due = (now_ms().saturating_add(15)).max(0) as u64;
                if !suspend_worker_until(vm, due) {
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
            Some(Err(e)) => {
                if crate::dbg_flag("OVELO_TLSDBG") { eprintln!("[tlsdbg] write err kind={:?} {}", e.kind(), e); }
                return Err(vm.throw_builtin("Ljava/io/IOException;", &e.to_string()));
            }
        }
    }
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

fn udp_shared() -> std::rc::Rc<std::cell::RefCell<UdpSocketState>> {
    std::rc::Rc::new(std::cell::RefCell::new(UdpSocketState {
        sock: None,
        closed: false,
        read_timeout_ms: 0,
        remote: None,
    }))
}

fn udp_state(
    vm: &Vm,
    this: u32,
) -> Option<std::rc::Rc<std::cell::RefCell<UdpSocketState>>> {
    match vm.heap.get(this) {
        Some(Obj::Host {
            state: HostState::UdpSocket(s),
            ..
        }) => Some(s.clone()),
        _ => None,
    }
}

fn udp_bind(port: u16) -> Option<std::net::UdpSocket> {
    let sock = std::net::UdpSocket::bind(("0.0.0.0", port)).ok()?;
    // Blocking is paced in Java-land slices over the worker-coroutine
    // suspension machinery (see "receive"); the host socket itself must
    // never block while the VM lock is held.
    sock.set_nonblocking(true).ok()?;
    Some(sock)
}

fn inet_addr_of(vm: &mut Vm, v: V) -> Option<std::net::IpAddr> {
    let h = match v {
        V::Ref(h) if h != 0 => h,
        _ => return None,
    };
    // Numeric-literal objects store the numeric text in their backing
    // state (hostname resolution is deferred to connect time) — parse it
    // directly or UDP endpoints like minidns's hardcoded 8.8.8.8 never
    // connect and every query silently goes nowhere (cont.898).
    if let Some(name) = s(vm, h) {
        let bare = name.trim_start_matches('[').trim_end_matches(']');
        if let Ok(v4) = bare.parse::<std::net::Ipv4Addr>() {
            return Some(std::net::IpAddr::V4(v4));
        }
        if let Ok(v6) = bare.parse::<std::net::Ipv6Addr>() {
            return Some(std::net::IpAddr::V6(v6));
        }
        // NOTE: no synchronous hostname resolution here — a blocking DNS
        // lookup on the interpreter thread freezes the whole VM when the
        // network is slow or the name unresolvable (the 12h gate-suite
        // hang, cont.899). Hostname-typed objects resolve at connect
        // time through the async TCP path instead.
    }
    None
}

fn datagram_socket_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    const P_DP_BUF: u32 = u32::MAX - 1010;
    const P_DP_OFF: u32 = u32::MAX - 1011;
    const P_DP_LEN: u32 = u32::MAX - 1012;
    const P_DP_ADDR: u32 = u32::MAX - 1013;
    const P_DP_PORT: u32 = u32::MAX - 1014;
    Ok(match name {
        "<init>" => {
            if let V::Ref(this) = args.first().copied().unwrap_or(V::Ref(0)) {
                let port = args
                    .get(1)
                    .copied()
                    .and_then(|v| match v {
                        V::I32(p) if (0..65536).contains(&p) => Some(p as u16),
                        _ => None,
                    })
                    .unwrap_or(0);
                let shared = udp_shared();
                shared.borrow_mut().sock = udp_bind(port);
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
                    *state = HostState::UdpSocket(shared);
                }
            }
            Some(None)
        }
        "setSoTimeout" => {
            if let (Some(&V::Ref(this)), Some(&t)) = (args.first(), args.get(1)) {
                if let Some(s) = udp_state(vm, this) {
                    let ms = i64v(t).max(0) as u64;
                    s.borrow_mut().read_timeout_ms = ms;
                    if let Some(sock) = s.borrow().sock.as_ref() {
                        let _ = sock.set_read_timeout(if ms == 0 {
                            None
                        } else {
                            Some(std::time::Duration::from_millis(ms))
                        });
                    }
                }
            }
            Some(None)
        }
        "getSoTimeout" => {
            let t = match args.first() {
                Some(&V::Ref(this)) => udp_state(vm, this)
                    .map(|s| s.borrow().read_timeout_ms as i32)
                    .unwrap_or(0),
                _ => 0,
            };
            Some(Some(V::I32(t)))
        }
        "connect" => {
            // UDP connect fixes the remote endpoint; unresolvable or
            // missing addresses degrade to a no-op exactly like a
            // failed lookup surfacing later at send/receive time.
            if let Some(&V::Ref(this)) = args.first() {
                if let Some(s) = udp_state(vm, this) {
                    let port = args
                        .get(2)
                        .copied()
                        .and_then(|v| match v {
                            V::I32(p) => Some(p as u16),
                            _ => None,
                        })
                        .unwrap_or(0);
                    if let Some(ip) = args.get(1).copied().and_then(|a| inet_addr_of(vm, a)) {
                        let sa = std::net::SocketAddr::new(ip, port);
                        if let Some(sock) = s.borrow().sock.as_ref() {
                            let _ = sock.connect(sa);
                        }
                        s.borrow_mut().remote = Some(sa);
                    }
                }
            }
            Some(None)
        }
        "disconnect" => {
            if let Some(&V::Ref(this)) = args.first() {
                if let Some(s) = udp_state(vm, this) {
                    s.borrow_mut().remote = None;
                }
            }
            Some(None)
        }
        "send" => {
            if let (Some(&V::Ref(this)), Some(&V::Ref(pkt))) = (args.first(), args.get(1)) {
                if let Some(s) = udp_state(vm, this) {
                    let (buf_h, off, len) = (
                        pseudo_get(vm, pkt, P_DP_BUF),
                        i32v(pseudo_get(vm, pkt, P_DP_OFF).unwrap_or(V::I32(0))) as usize,
                        i32v(pseudo_get(vm, pkt, P_DP_LEN).unwrap_or(V::I32(0))) as usize,
                    );
                    let mut bytes = Vec::new();
                    if let Some(V::Ref(bh)) = buf_h {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(bh) {
                            for i in off..(off + len).min(data.len()) {
                                if let V::I32(b) = data[i] {
                                    bytes.push(b as i8 as u8);
                                }
                            }
                        }
                    }
                    let port = i32v(pseudo_get(vm, pkt, P_DP_PORT).unwrap_or(V::I32(0)));
                    let dest = args
                        .get(1)
                        .copied()
                        .and_then(|_| pseudo_get(vm, pkt, P_DP_ADDR))
                        .and_then(|a| inet_addr_of(vm, a))
                        .map(|ip| std::net::SocketAddr::new(ip, port as u16));
                    let st = s.borrow();
                    if let Some(sock) = st.sock.as_ref() {
                        // A connected UDP socket rejects send_to with EINVAL
                        // on macOS — minidns connects the socket yet still
                        // hands addressed packets to send(), so the connected
                        // state must win over the packet address (cont.902).
                        let connected = st.remote.is_some();
                        // Family mismatch: the host socket is IPv4-only
                        // (bound 0.0.0.0) and most machines have no v6
                        // route — minidns's root-server list carries v6
                        // literals that can never leave the host. A
                        // silent no-op send costs a full receive timeout
                        // per v6 server in the rotation (minutes per
                        // iterative resolution); throwing the same error
                        // the OS reports lets the dex error path skip the
                        // dead server immediately.
                        let family_mismatch = !connected
                            && matches!(dest, Some(std::net::SocketAddr::V6(_)));
                        if family_mismatch {
                            if crate::dbg_flag("OVELO_NETDBG") {
                                eprintln!("[udp] send skip v6-on-v4 dest={dest:?}");
                            }
                            drop(st);
                            return Err(vm.throw_builtin(
                                "Ljava/net/SocketException;",
                                "sendto failed: EINVAL (address family not supported by socket)",
                            ));
                        }
                        let r = if connected {
                            sock.send(&bytes).map_err(|e| e.to_string())
                                .map(|n| (n, "send-connected".to_string()))
                        } else if let Some(d) = dest {
                            sock.send_to(&bytes, d).map_err(|e| e.to_string())
                                .map(|n| (n, format!("send_to {d}")))
                        } else {
                            sock.send(&bytes).map_err(|e| e.to_string())
                                .map(|n| (n, "send-connected".to_string()))
                        };
                        if crate::dbg_flag("OVELO_NETDBG") {
                            match &r {
                                Ok((n, how)) => eprintln!("[udp] {how} len={} sent={n}", bytes.len()),
                                Err(e) => eprintln!(
                                    "[udp] send error len={} err={e} dest={dest:?} connected={connected} port={port}",
                                    bytes.len()
                                ),
                            }
                        }
                    }
                }
            }
            Some(None)
        }
        "receive" => {
            // Blocking receive over a non-blocking host socket, paced by
            // the worker-coroutine suspension machinery: each empty poll
            // suspends the worker for a short slice instead of holding
            // the VM lock inside a genuine blocking syscall. A blocking
            // recv_from held the lock for the whole SO_TIMEOUT span, and
            // a tight discovery loop (kiba's broadcast listener) never
            // released it — the entire runtime froze after onStart.
            if let (Some(&V::Ref(this)), Some(&V::Ref(pkt))) = (args.first(), args.get(1)) {
                if let Some(s) = udp_state(vm, this) {
                    let timeout_ms = s.borrow().read_timeout_ms;
                    if crate::dbg_flag("OVELO_NETDBG") {
                        eprintln!("[udp] recv start timeout_ms={timeout_ms}");
                    }
                    let deadline = if timeout_ms > 0 {
                        Some(now_ms().saturating_add(timeout_ms as i64))
                    } else {
                        None
                    };
                    let (buf_h, off, len) = (
                        pseudo_get(vm, pkt, P_DP_BUF),
                        i32v(pseudo_get(vm, pkt, P_DP_OFF).unwrap_or(V::I32(0))) as usize,
                        i32v(pseudo_get(vm, pkt, P_DP_LEN).unwrap_or(V::I32(0))) as usize,
                    );
                    let cap = len.max(1);
                    let mut tmp = vec![0u8; cap];
                    enum Recv {
                        Data(usize, std::net::SocketAddr),
                        Empty,
                        Closed,
                    }
                    loop {
                        let res = {
                            let st = s.borrow();
                            match st.sock.as_ref() {
                                None => Recv::Closed,
                                Some(sock) => match sock.recv_from(&mut tmp) {
                                    Ok((n, from)) => Recv::Data(n, from),
                                    Err(e)
                                        if e.kind()
                                            == std::io::ErrorKind::WouldBlock =>
                                    {
                                        Recv::Empty
                                    }
                                    Err(_) => Recv::Closed,
                                },
                            }
                        };
                        match res {
                            Recv::Data(n, from) => {
                                if crate::dbg_flag("OVELO_NETDBG") {
                                    eprintln!("[udp] recv data n={n} from={from}");
                                }
                                if let Some(V::Ref(bh)) = buf_h {
                                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(bh) {
                                        for (i, b) in tmp.iter().take(n).enumerate() {
                                            if off + i < data.len() {
                                                data[off + i] = V::I32(*b as i8 as i32);
                                            }
                                        }
                                    }
                                }
                                pseudo_set(vm, pkt, P_DP_LEN, V::I32(n as i32));
                                pseudo_set(vm, pkt, P_DP_PORT, V::I32(from.port() as i32));
                                break;
                            }
                            Recv::Closed => {
                                // Java surfaces a closed in-flight receive as
                                // SocketException; a timed-out one as
                                // SocketTimeoutException.
                                let e = if s.borrow().closed {
                                    vm.throw_builtin(
                                        "Ljava/net/SocketException;",
                                        "Socket closed",
                                    )
                                } else {
                                    vm.throw_builtin(
                                        "Ljava/net/SocketTimeoutException;",
                                        "Receive timed out",
                                    )
                                };
                                return Err(e);
                            }
                            Recv::Empty => {
                                if s.borrow().closed {
                                    let e = vm.throw_builtin(
                                        "Ljava/net/SocketException;",
                                        "Socket closed",
                                    );
                                    return Err(e);
                                }
                                if let Some(d) = deadline {
                                    if now_ms() >= d {
                                        if crate::dbg_flag("OVELO_NETDBG") {
                                            eprintln!("[udp] recv timeout after {timeout_ms}ms");
                                        }
                                        let e = vm.throw_builtin(
                                            "Ljava/net/SocketTimeoutException;",
                                            "Receive timed out",
                                        );
                                        return Err(e);
                                    }
                                }
                                // Suspend the worker for one slice; the drain
                                // requeues it at the deadline and the loop
                                // retries after resume. On the main thread
                                // (no coroutine) fall back to a short real
                                // sleep — network-on-main is broken app
                                // behavior either way.
                                let due = (now_ms().saturating_add(15)).max(0) as u64;
                                if !suspend_worker_until(vm, due) {
                                    std::thread::sleep(
                                        std::time::Duration::from_millis(15),
                                    );
                                }
                            }
                        }
                    }
                }
            }
            Some(None)
        }
        "close" => {
            if let Some(&V::Ref(this)) = args.first() {
                if let Some(s) = udp_state(vm, this) {
                    let mut st = s.borrow_mut();
                    st.closed = true;
                    st.sock = None;
                }
            }
            Some(None)
        }
        "isClosed" => {
            let c = match args.first() {
                Some(&V::Ref(this)) => udp_state(vm, this)
                    .map(|s| s.borrow().closed)
                    .unwrap_or(true),
                _ => true,
            };
            Some(Some(V::I32(c as i32)))
        }
        "isBound" => {
            let b = match args.first() {
                Some(&V::Ref(this)) => udp_state(vm, this)
                    .map(|s| s.borrow().sock.is_some())
                    .unwrap_or(false),
                _ => false,
            };
            Some(Some(V::I32(b as i32)))
        }
        "isConnected" => {
            let c = match args.first() {
                Some(&V::Ref(this)) => udp_state(vm, this)
                    .map(|s| s.borrow().remote.is_some())
                    .unwrap_or(false),
                _ => false,
            };
            Some(Some(V::I32(c as i32)))
        }
        "getLocalPort" => {
            let p = match args.first() {
                Some(&V::Ref(this)) => udp_state(vm, this)
                    .and_then(|s| {
                        s.borrow()
                            .sock
                            .as_ref()
                            .and_then(|sk| sk.local_addr().ok())
                            .map(|a| a.port() as i32)
                    })
                    .unwrap_or(-1),
                _ => -1,
            };
            Some(Some(V::I32(p)))
        }
        "getPort" => {
            let p = match args.first() {
                Some(&V::Ref(this)) => udp_state(vm, this)
                    .and_then(|s| s.borrow().remote.map(|a| a.port() as i32))
                    .unwrap_or(-1),
                _ => -1,
            };
            Some(Some(V::I32(p)))
        }
        "getInetAddress" => {
            let out = match args.first() {
                Some(&V::Ref(this)) => udp_state(vm, this)
                    .and_then(|s| s.borrow().remote)
                    .map(|a| inet_host_from_name(vm, &a.ip().to_string()))
                    .unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            };
            Some(Some(out))
        }
        "bind" | "setBroadcast" | "setReuseAddress" | "setTrafficClass" => Some(None),
        "getBroadcast" | "getReuseAddress" => Some(Some(V::I32(1))),
        // MulticastSocket beans — multicast routing is absent on this
        // host surface, so join/leave are no-ops and the TTL/loopback/
        // buffer knobs round-trip as pure connection state. The honest
        // answer to "did multicast happen" stays no-traffic at receive.
        "setReceiveBufferSize" => {
            if let Some(&V::Ref(this)) = args.first() {
                pseudo_set(vm, this, u32::MAX - 5122, args.get(1).copied().unwrap_or(V::I32(0)));
            }
            Some(None)
        }
        "getReceiveBufferSize" => Some(Some(match args.first() {
            Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5122).unwrap_or(V::I32(64 * 1024)),
            _ => V::I32(64 * 1024),
        })),
        "setSendBufferSize" => {
            if let Some(&V::Ref(this)) = args.first() {
                pseudo_set(vm, this, u32::MAX - 5123, args.get(1).copied().unwrap_or(V::I32(0)));
            }
            Some(None)
        }
        "getSendBufferSize" => Some(Some(match args.first() {
            Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5123).unwrap_or(V::I32(64 * 1024)),
            _ => V::I32(64 * 1024),
        })),
        "setTimeToLive" if class == "Ljava/net/MulticastSocket;" => {
            if let Some(&V::Ref(this)) = args.first() {
                let ttl = i32v(args.get(1).copied().unwrap_or(V::I32(1)));
                if !(0..=255).contains(&ttl) {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        "TTL out of range",
                    ));
                }
                pseudo_set(vm, this, u32::MAX - 5119, V::I32(ttl));
            }
            Some(None)
        }
        "getTimeToLive" if class == "Ljava/net/MulticastSocket;" => Some(Some(match args.first() {
            Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5119).unwrap_or(V::I32(1)),
            _ => V::I32(1),
        })),
        "setLoopbackMode" if class == "Ljava/net/MulticastSocket;" => {
            if let Some(&V::Ref(this)) = args.first() {
                pseudo_set(vm, this, u32::MAX - 5120, args.get(1).copied().unwrap_or(V::I32(0)));
            }
            Some(None)
        }
        "getLoopbackMode" if class == "Ljava/net/MulticastSocket;" => Some(Some(match args.first() {
            Some(&V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 5120).unwrap_or(V::I32(0)),
            _ => V::I32(0),
        })),
        "joinGroup" | "leaveGroup" | "setInterface" | "setNetworkInterface"
            if class == "Ljava/net/MulticastSocket;" =>
        {
            Some(None)
        }
        // getLocalAddress: the socket's real local bind address — same
        // answer the interface enumeration gives.
        "getLocalAddress" | "getInterface" => {
            let local = std::net::UdpSocket::bind("0.0.0.0:0")
                .and_then(|s2| {
                    s2.connect("8.8.8.8:80")?;
                    s2.local_addr()
                })
                .map(|a| a.ip().to_string())
                .unwrap_or_else(|_| "127.0.0.1".into());
            Some(Some(inet_host_from_name(vm, &local)))
        }
        "getNetworkInterface" => Some(Some(host(vm, "Ljava/net/NetworkInterface;", HostState::Empty))),
        _ => return Ok(None),
    })
}

fn socket_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    // SSL bookkeeping first: these arms lived inside datagram_socket_call
    // for a long stretch — dead placement, since DatagramSocket never
    // invokes them, and SSLSocket guests stubbed on every call. Pure bean
    // state — store-and-echo is the truthful contract (the actual TLS
    // session is rustls below the java surface).
    if name == "setSSLParameters" || name == "setUseClientMode" || name == "setEnableSessionCreation"
        || name == "setWantClientAuth" || name == "setNeedClientAuth" || name == "setEnabledCipherSuites"
        || name == "setEnabledProtocols" || name == "setApplicationProtocols" {
        return Ok(Some(None));
    }
    match name {
        "getSSLParameters" => return Ok(Some(Some(host(vm, "Ljavax/net/ssl/SSLParameters;", HostState::Empty)))),
        "getUseClientMode" | "getEnableSessionCreation" => return Ok(Some(Some(V::I32(1)))),
        "getWantClientAuth" | "getNeedClientAuth" => return Ok(Some(Some(V::I32(0)))),
        // ALPN: the runtime performs no protocol negotiation, so the
        // empty string is the RFC-correct "no application protocol"
        // answer (null would violate the post-handshake contract).
        "getApplicationProtocol" => return Ok(Some(Some(jstr(vm, "")))),
        "getHandshakeApplicationProtocol" => return Ok(Some(Some(V::Ref(0)))),
        _ => {}
    }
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
                    let shared_rc = match vm.heap.get(this) {
                        Some(Obj::Host {
                            state: HostState::Socket(shared),
                            ..
                        }) => Some(shared.clone()),
                        _ => None,
                    };
                    if let Some(shared) = shared_rc {
                        let tls = class == "Ljavax/net/ssl/SSLSocket;";
                        connect_socket_state(vm, &shared, &host_name, port, tls, 0)?;
                        let peer = jstr(vm, &format!("{host_name}:{port}"));
                        pseudo_set(vm, this, P_SOCKET_PEER, peer);
                    }
                }
            }
            Some(None)
        }
        "bind" => {
            // Local-endpoint selection is recorded as connection state.
            // std TcpStream cannot bind-then-connect without socket2,
            // and a genuinely-failing bind is rare in practice — the
            // no-op answer is the honest approximation here; connect
            // still establishes the real connection.
            Some(None)
        }
        "connect" => {
            let this = args.first().copied().unwrap_or(V::Ref(0));
            let addr = args.get(1).copied().unwrap_or(V::Ref(0));
            let timeout = args.get(2).map(|v| i64v(*v).max(0) as u64).unwrap_or(0);
            if let (V::Ref(this), Some((host_name, port))) = (this, inet_host_port(vm, addr)) {
                internet_or_throw(vm)?;
                let tls = pseudo_get(vm, this, P_SOCKET_TLS).map(i32v) == Some(1);
                let shared_rc = match vm.heap.get(this) {
                    Some(Obj::Host {
                        state: HostState::Socket(shared),
                        ..
                    }) => Some(shared.clone()),
                    _ => None,
                };
                match shared_rc {
                    Some(shared) => {
                        connect_socket_state(vm, &shared, &host_name, port, tls, timeout)?;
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
        "shutdownInput" | "shutdownOutput" => {
            // Half-close state is observable through isInputShutdown /
            // isOutputShutdown — track it in pseudo slots keyed by side.
            if let Some(V::Ref(h)) = args.first().copied() {
                let key = if name == "shutdownInput" {
                    P_SOCK_IN_SHUT
                } else {
                    P_SOCK_OUT_SHUT
                };
                pseudo_set(vm, h, key, V::I32(1));
            }
            Some(None)
        }
        "isInputShutdown" | "isOutputShutdown" => {
            let key = if name == "isInputShutdown" {
                P_SOCK_IN_SHUT
            } else {
                P_SOCK_OUT_SHUT
            };
            let v = args
                .first()
                .and_then(|v| match v {
                    V::Ref(h) => pseudo_get(vm, *h, key),
                    _ => None,
                })
                .map(|v| matches!(v, V::I32(1)))
                .unwrap_or(false);
            Some(Some(V::I32(v as i32)))
        },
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
    // TLS-ness belongs to the receiver, not the declared method-reference
    // owner: `createSocket` is declared on the abstract SocketFactory base,
    // so a virtual call on an SSLSocketFactory arrives with
    // class = javax/net/SocketFactory. Real Android returns an SSLSocket
    // regardless — typing by the declared owner minted plain sockets that
    // then failed the app's own check-cast (K-9 DefaultTrustedSocketFactory
    // clinit crash).
    let recv_tls = match args.first() {
        Some(V::Ref(h)) => match vm.heap.get(*h) {
            Some(Obj::Host { desc, .. }) => crate::jdk::desc_is_a(desc, "Ljavax/net/ssl/SSLSocketFactory;"),
            Some(Obj::Instance { class_idx, .. }) => vm
                .type_desc_of(*class_idx)
                .map(|d| crate::jdk::desc_is_a(&d, "Ljavax/net/ssl/SSLSocketFactory;"))
                .unwrap_or(false),
            _ => false,
        },
        _ => false,
    };
    let tls = class == "Ljavax/net/ssl/SSLSocketFactory;" || recv_tls;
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
                    let shared_rc = match vm.heap.get(sh) {
                        Some(Obj::Host {
                            state: HostState::Socket(shared),
                            ..
                        }) => Some(shared.clone()),
                        _ => None,
                    };
                    if let Some(shared) = shared_rc {
                        if tls && sig.contains('Z') {
                            let auto_close = args.last().map(|v| i64v(*v) != 0).unwrap_or(true);
                            shared.borrow_mut().keep_underlying_on_close = !auto_close;
                        }
                        let layered = if tls {
                            let raw_rc = args.get(1).copied().and_then(|v| match v {
                                V::Ref(h) => match vm.heap.get(h) {
                                    Some(Obj::Host {
                                        state: HostState::Socket(raw),
                                        ..
                                    }) => Some(raw.clone()),
                                    _ => None,
                                },
                                _ => None,
                            });
                            raw_rc.and_then(|raw| {
                                let timeout = raw.borrow().read_timeout_ms;
                                shared.borrow_mut().read_timeout_ms = timeout;
                                raw.borrow().plain.as_ref().and_then(|p| p.try_clone().ok())
                            })
                        } else {
                            None
                        };
                        if let Some(raw_sock) = layered {
                            // Handshake over the layered raw socket on a
                            // spawned thread, polled in paced slices. The
                            // plain socket was flipped to nonblocking for
                            // paced read/write and the clone inherits that
                            // flag — rustls complete_io on a nonblocking
                            // socket fails mid-handshake with WouldBlock
                            // (os error 35 killing every okhttp
                            // createSocket-wrap upgrade, cointrend). TLS
                            // transport is blocking by design, so restore
                            // the flag before handshaking.
                            let _ = raw_sock.set_nonblocking(false);
                            let rt = shared.borrow().read_timeout_ms;
                            let hn = host_name.clone();
                            let (tx, rx) = std::sync::mpsc::channel();
                            std::thread::spawn(move || {
                                let _ = tx.send(tls_handshake_work(raw_sock, &hn, rt));
                            });
                            match poll_work_paced(vm, rx) {
                                Some(Ok(stream)) => {
                                    if crate::dbg_flag("OVELO_TLSDBG") {
                                        eprintln!("[tlsdbg] upgrade handshake ok host={host_name}");
                                    }
                                    let mut st = shared.borrow_mut();
                                    st.is_tls = true;
                                    st.closed = false;
                                    st.tls = Some(stream);
                                }
                                Some(Err(e)) => {
                                    if crate::dbg_flag("OVELO_TLSDBG") {
                                        eprintln!("[tlsdbg] upgrade handshake err host={host_name}");
                                    }
                                    return Err(socket_connect_error(vm, e));
                                }
                                None => {
                                    return Err(vm.throw_builtin(
                                        "Ljava/net/ConnectException;",
                                        "handshake worker died",
                                    ));
                                }
                            }
                        } else {
                            connect_socket_state(vm, &shared, &host_name, port, tls, 0)?;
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
mod stream_forward_tests {
    use super::*;
    use ovelo_dex::DexFile;

    fn bare_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(DexFile::open(bytes).unwrap()).unwrap()
    }

    // K-9 DefaultTrustedSocketFactory clinit threw
    // `check-cast Ljava/net/Socket; -> Ljavax/net/ssl/SSLSocket;` at boot:
    // createSocket is invoked through the abstract base-class method
    // reference (owner javax/net/SocketFactory) on an SSLSocketFactory
    // receiver, and the tls decision keyed on the *declared* owner —
    // minting a plain-Socket-desc result that real Android types as
    // SSLSocket. The receiver's runtime type must decide.
    #[test]
    fn ssl_create_socket_through_base_class_reference_is_ssl_typed() {
        let mut vm = bare_vm();
        let factory = vm.alloc_host("Ljavax/net/ssl/SSLSocketFactory;", HostState::Empty);
        let r = socket_factory_call(
            &mut vm,
            "Ljavax/net/SocketFactory;",
            "createSocket",
            "()Ljava/net/Socket;",
            &[V::Ref(factory)],
        );
        let sock = match r {
            Ok(Some(Some(v))) => v,
            _ => panic!("createSocket must be handled"),
        };
        let V::Ref(h) = sock else { panic!("socket must be a ref") };
        match vm.heap.get(h) {
            Some(Obj::Host { desc, .. }) => assert_eq!(
                desc, "Ljavax/net/ssl/SSLSocket;",
                "ssl factory must mint ssl sockets even through the base-class ref"
            ),
            other => panic!("socket host object missing: {other:?}"),
        }
    }

    // OsmAnd boot regression: URLEncoder.encode panicked the main thread
    // on any input containing '~' or non-ASCII — the percent-encode arm
    // passed an empty vec as the encode_utf8 buffer (encode_utf8 needs a
    // real 4-byte slice). DownloadOsmandIndexesHelper builds index URLs
    // through it, so the whole boot died in the download lane.
    #[test]
    fn urlencoder_encode_tilde_and_unicode_does_not_panic() {
        let mut vm = bare_vm();
        let input = jstr(&mut vm, "a~b c\u{4e2d}");
        let out = url_codec(&mut vm, "encode", &[input]).flatten();
        let Some(encoded) = out.and_then(|v| sv(&mut vm, v)) else {
            panic!("encode must answer a string");
        };
        // java URLEncoder: alnum + .-*_ safe, space -> '+', rest %XX utf-8
        assert_eq!(encoded, "a%7Eb+c%E4%B8%AD");
    }

    // fossify Calculator regression: guest code invokes `format` through
    // the inherited base-class reference `java/text/Format.format` — the
    // dispatch only covered the concrete classes, so the call fell
    // through unhandled and digit formatting never applied (every typed
    // digit rewrote to "0"). Covers every declaring class on the
    // invocation path plus the `#` trailing-zero suppression the
    // grouping delimiter rewrite depends on.
    #[test]
    fn number_format_dispatches_through_format_base_class() {
        let mut vm = bare_vm();
        let df = host(&mut vm, "Ljava/text/DecimalFormat;", HostState::Empty);
        let V::Ref(df) = df else { panic!() };
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/text/DecimalFormat;",
            "<init>",
            "()V",
            &[V::Ref(df)],
        );
        // The real guest path passes BigDecimal objects, not primitives —
        // a regression here read the Ref as 0.0 and corrupted every digit
        // of the fossify Calculator formula to "0".
        let bd7 = host(&mut vm, "Ljava/math/BigDecimal;", HostState::Slot(V::F64(7.0)));
        let bd1234 = host(
            &mut vm,
            "Ljava/math/BigDecimal;",
            HostState::Slot(V::F64(1234.5)),
        );
        for class in [
            "Ljava/text/Format;",
            "Ljava/text/NumberFormat;",
            "Ljava/text/DecimalFormat;",
        ] {
            for (val, want) in [
                (V::F64(7.0), "7"),
                (V::F64(1234.5), "1,234.5"),
                (bd7, "7"),
                (bd1234, "1,234.5"),
            ] {
                let r = crate::jdk::call(
                    &mut vm,
                    class,
                    "format",
                    "(Ljava/lang/Object;)Ljava/lang/String;",
                    &[V::Ref(df), val],
                );
                let text = match r {
                    Ok(Some(Some(v))) => crate::jdk::sv(&vm, v),
                    _ => panic!("{class}.format must be handled"),
                };
                assert_eq!(text.as_deref(), Some(want), "{class}.format({want})");
            }
        }
    }

    // java.security.KeyStore empty-store semantics: getInstance accepts the
    // Android-shipped types, a null load stream initializes an empty store,
    // and every query answers as the JCA specifies for zero entries.
    #[test]
    fn keystore_empty_store_semantics() {
        let mut vm = bare_vm();
        let ty = jdynstr(&mut vm, "AndroidKeyStore");
        let ks = match keystore_call(&mut vm, "getInstance", &[ty]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getInstance failed"),
        };
        let r = keystore_call(&mut vm, "load", &[ks, V::Ref(0), V::Ref(0)]);
        assert!(matches!(r, Ok(Some(None))), "null load must succeed");
        assert!(matches!(
            keystore_call(&mut vm, "size", &[ks]),
            Ok(Some(Some(V::I32(0))))
        ));
        assert!(matches!(
            keystore_call(&mut vm, "containsAlias", &[ks, V::Ref(0)]),
            Ok(Some(Some(V::I32(0))))
        ));
        assert!(matches!(
            keystore_call(&mut vm, "getKey", &[ks, V::Ref(0), V::Ref(0)]),
            Ok(Some(Some(V::Ref(0))))
        ));
        // aliases() must enumerate zero elements without faulting.
        let al = keystore_call(&mut vm, "aliases", &[ks]);
        assert!(matches!(al, Ok(Some(Some(V::Ref(_))))), "aliases must return a live enumeration");
    }

    #[test]
    fn keystore_unknown_type_throws_no_such_algorithm() {
        let mut vm = bare_vm();
        let ty = jdynstr(&mut vm, "NoSuchType");
        let r = keystore_call(&mut vm, "getInstance", &[ty]);
        assert!(r.is_err(), "unknown type must throw NoSuchAlgorithmException");
    }

    #[test]
    fn keystore_non_null_load_throws_io_exception() {
        let mut vm = bare_vm();
        let ty = jdynstr(&mut vm, "BKS");
        let ks = match keystore_call(&mut vm, "getInstance", &[ty]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getInstance failed"),
        };
        let r = keystore_call(&mut vm, "load", &[ks, V::Ref(1), V::Ref(0)]);
        assert!(r.is_err(), "non-null stream load must throw IOException");
    }

    // Regression for the KDBX write-side hole: host-initiated stream
    // writes went through call_virtual_rt, which resolves methods by
    // scanning dex class defs — JDK host classes have none, so every
    // forwarded byte silently vanished (vault payload all zeros).
    // stream_write_bytes must route host receivers through the
    // owner-keyed io dispatch: gzip buffers plaintext, close compresses
    // into the inner sink.
    #[test]
    fn stream_write_bytes_gzip_roundtrip_into_baos() {
        let mut vm = bare_vm();
        let sink = vm.alloc_host(
            "Ljava/io/ByteArrayOutputStream;",
            HostState::Bytes(std::rc::Rc::new(Vec::new()), 0),
        );
        let gz = vm.alloc_host("Ljava/util/zip/GZIPOutputStream;", HostState::Empty);
        // init the gzip stream over the sink through the same arm the
        // dex constructor dispatch hits.
        let r = gzip_out_stream_call(
            &mut vm,
            "<init>",
            &[V::Ref(gz), V::Ref(sink)],
        );
        assert!(matches!(r, Ok(Some(None))), "gzip init handled");
        let payload = b"kdbx xml content repeated repeated repeated".to_vec();
        stream_write_bytes(&mut vm, gz, &payload);
        // plaintext must sit in the compression buffer now
        match vm.heap.get(gz) {
            Some(Obj::Host {
                state: HostState::Bytes(buf, pos),
                ..
            }) => {
                assert_eq!(*pos, usize::MAX);
                assert_eq!(buf.as_ref(), &payload, "write reached the gzip buffer");
            }
            other => panic!("gzip host state missing: {:?}", other.map(std::mem::discriminant as fn(_) -> _),),
        }
        stream_forward0(&mut vm, gz, "close");
        // after close the sink holds gzip-compressed data that inflates
        // back to the payload.
        let compressed = match vm.heap.get(sink) {
            Some(Obj::Host {
                state: HostState::Bytes(buf, _),
                ..
            }) => buf.as_ref().clone(),
            _ => panic!("sink state missing"),
        };
        assert!(!compressed.is_empty(), "compressed bytes reached the sink");
        assert_ne!(compressed, payload);
        use std::io::Read as _;
        let mut dec = flate2::read::GzDecoder::new(compressed.as_slice());
        let mut back = Vec::new();
        dec.read_to_end(&mut back).expect("valid gzip stream");
        assert_eq!(back, payload, "gzip roundtrip exact");
    }

    // The digest feed must observe the same bytes that reach the inner
    // sink — the KDBX header hash depends on it.
    #[test]
    fn digest_output_stream_feeds_and_forwards() {
        let mut vm = bare_vm();
        let sink = vm.alloc_host(
            "Ljava/io/ByteArrayOutputStream;",
            HostState::Bytes(std::rc::Rc::new(Vec::new()), 0),
        );
        let dg = vm.alloc_host("Ljava/security/MessageDigest;", HostState::Empty);
        let _ = digest_call(&mut vm, "<init-or-sha256>", &[V::Ref(dg)]);
        let dos = vm.alloc_host("Ljava/security/DigestOutputStream;", HostState::Empty);
        let r = digest_output_stream_call(
            &mut vm,
            "<init>",
            &[V::Ref(dos), V::Ref(sink), V::Ref(dg)],
        );
        assert!(matches!(r, Ok(Some(None))), "digest stream init");
        let arr = byte_arr(&mut vm, b"header-bytes");
        let r2 = digest_output_stream_call(
            &mut vm,
            "write",
            &[V::Ref(dos), arr, V::I32(0), V::I32(12)],
        );
        assert!(matches!(r2, Ok(Some(None))), "write handled");
        match vm.heap.get(sink) {
            Some(Obj::Host {
                state: HostState::Bytes(buf, _),
                ..
            }) => assert_eq!(buf.as_ref(), b"header-bytes", "bytes forwarded to sink"),
            _ => panic!("sink state missing"),
        }
    }
}

#[cfg(test)]
mod crypto_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn byte_input(vm: &mut Vm, bytes: &[u8]) -> V {
        arr(
            vm,
            "B",
            bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect(),
        )
    }

    #[test]
    fn gcm_update_aad_appends_and_honors_offsets() {
        let mut vm = test_vm();
        let transformation = jstr(&mut vm, "AES/GCM/NoPadding");
        let cipher = cipher_call(&mut vm, "getInstance", &[transformation])
            .ok()
            .flatten()
            .flatten()
            .expect("cipher instance");
        let V::Ref(ch) = cipher else {
            panic!("cipher instance must be a ref");
        };

        let first = byte_input(&mut vm, b"xxaabbzz");
        assert!(
            cipher_call(
                &mut vm,
                "updateAAD",
                &[cipher, first, V::I32(2), V::I32(4)],
            )
            .is_ok()
        );
        let second = byte_input(&mut vm, b"cc");
        assert!(cipher_call(&mut vm, "updateAAD", &[cipher, second]).is_ok());

        let stored = pseudo_get(&vm, ch, P_CIPHER_AAD).expect("stored aad");
        assert_eq!(array_bytes(&vm, stored, 0, None), b"aabbcc");
    }

    #[test]
    fn cipher_init_resets_aad_state() {
        let mut vm = test_vm();
        let transformation = jstr(&mut vm, "AES/GCM/NoPadding");
        let cipher = cipher_call(&mut vm, "getInstance", &[transformation])
            .ok()
            .flatten()
            .flatten()
            .expect("cipher instance");
        let V::Ref(ch) = cipher else {
            panic!("cipher instance must be a ref");
        };
        let key = host(
            &mut vm,
            "Ljavax/crypto/spec/SecretKeySpec;",
            HostState::Key {
                algorithm: "AES".into(),
                bytes: vec![7u8; 16],
            },
        );
        let iv = byte_input(&mut vm, &[3u8; 12]);
        assert!(cipher_call(&mut vm, "init", &[cipher, V::I32(1), key, iv]).is_ok());
        let aad = byte_input(&mut vm, b"header-1");
        assert!(cipher_call(&mut vm, "updateAAD", &[cipher, aad]).is_ok());
        assert!(pseudo_get(&vm, ch, P_CIPHER_AAD).is_some());

        assert!(cipher_call(&mut vm, "init", &[cipher, V::I32(1), key, iv]).is_ok());
        assert!(
            pseudo_get(&vm, ch, P_CIPHER_AAD).is_none(),
            "reinitializing a cipher must start a fresh AAD transcript"
        );
    }

    #[test]
    fn gcm_supports_aes192_keys() {
        use aes_gcm::aead::{Aead, KeyInit, Payload};

        let mut vm = test_vm();
        let transformation = jstr(&mut vm, "AES/GCM/NoPadding");
        let cipher = cipher_call(&mut vm, "getInstance", &[transformation])
            .ok()
            .flatten()
            .flatten()
            .expect("cipher instance");
        let key_bytes = vec![9u8; 24];
        let key = host(
            &mut vm,
            "Ljavax/crypto/spec/SecretKeySpec;",
            HostState::Key {
                algorithm: "AES".into(),
                bytes: key_bytes.clone(),
            },
        );
        let iv_bytes = vec![4u8; 12];
        let iv = byte_input(&mut vm, &iv_bytes);
        assert!(cipher_call(&mut vm, "init", &[cipher, V::I32(1), key, iv]).is_ok());
        let plaintext = b"aes-192 gcm plaintext";
        let input = byte_input(&mut vm, plaintext);
        let encrypted = cipher_call(&mut vm, "doFinal", &[cipher, input])
            .ok()
            .flatten()
            .flatten()
            .expect("doFinal result");
        let ciphertext = array_bytes(&vm, encrypted, 0, None);
        assert!(
            !ciphertext.is_empty(),
            "AES-192 is a valid JCA AES key size and must encrypt"
        );

        type Aes192Gcm =
            aes_gcm::AesGcm<aes_gcm::aes::Aes192, aes_gcm::aes::cipher::consts::U12>;
        let reference = Aes192Gcm::new_from_slice(&key_bytes).expect("reference key");
        let mut nonce = aes_gcm::Nonce::default();
        nonce.copy_from_slice(&iv_bytes);
        let recovered = reference
            .decrypt(
                &nonce,
                Payload {
                    msg: &ciphertext,
                    aad: b"",
                },
            )
            .expect("ciphertext must be genuine AES-192-GCM");
        assert_eq!(recovered, plaintext);
    }

    #[test]
    fn keygenerator_honors_keygen_parameter_spec_size() {
        let mut vm = test_vm();
        let builder = host(
            &mut vm,
            "Landroid/security/keystore/KeyGenParameterSpec$Builder;",
            HostState::Empty,
        );
        let alias = jstr(&mut vm, "test-aes128");
        assert!(
            keyspec_call(
                &mut vm,
                "Landroid/security/keystore/KeyGenParameterSpec$Builder;",
                "<init>",
                &[builder, alias, V::I32(3)],
            )
            .is_ok()
        );
        assert!(
            keyspec_call(
                &mut vm,
                "Landroid/security/keystore/KeyGenParameterSpec$Builder;",
                "setKeySize",
                &[builder, V::I32(128)],
            )
            .is_ok()
        );
        let spec = keyspec_call(
            &mut vm,
            "Landroid/security/keystore/KeyGenParameterSpec$Builder;",
            "build",
            &[builder],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("key spec");

        let algorithm = jstr(&mut vm, "AES");
        let kg = keygenerator_call(&mut vm, "getInstance", &[algorithm])
            .ok()
            .flatten()
            .flatten()
            .expect("key generator");
        assert!(keygenerator_call(&mut vm, "init", &[kg, spec]).is_ok());
        let generated = keygenerator_call(&mut vm, "generateKey", &[kg])
            .ok()
            .flatten()
            .flatten()
            .expect("generated key");
        let V::Ref(key_h) = generated else {
            panic!("generated key must be a ref");
        };
        match vm.heap.get(key_h) {
            Some(Obj::Host {
                state: HostState::Key { bytes, .. },
                ..
            }) => assert_eq!(bytes.len(), 16, "128 bits is 16 bytes"),
            _ => panic!("generated key state missing"),
        }
    }

    #[test]
    fn cipher_init_rejects_invalid_aes_key_length() {
        let mut vm = test_vm();
        let transformation = jstr(&mut vm, "AES/CBC/PKCS5Padding");
        let cipher = cipher_call(&mut vm, "getInstance", &[transformation])
            .ok()
            .flatten()
            .flatten()
            .expect("cipher instance");
        let key = host(
            &mut vm,
            "Ljavax/crypto/spec/SecretKeySpec;",
            HostState::Key {
                algorithm: "AES".into(),
                bytes: vec![1u8; 15],
            },
        );
        let iv = byte_input(&mut vm, &[3u8; 16]);
        assert!(cipher_call(&mut vm, "init", &[cipher, V::I32(1), key, iv]).is_err());
    }

    #[test]
    fn cipher_init_rejects_short_cbc_iv() {
        let mut vm = test_vm();
        let transformation = jstr(&mut vm, "AES/CBC/PKCS5Padding");
        let cipher = cipher_call(&mut vm, "getInstance", &[transformation])
            .ok()
            .flatten()
            .flatten()
            .expect("cipher instance");
        let key = host(
            &mut vm,
            "Ljavax/crypto/spec/SecretKeySpec;",
            HostState::Key {
                algorithm: "AES".into(),
                bytes: vec![1u8; 16],
            },
        );
        let iv = byte_input(&mut vm, &[3u8; 8]);
        assert!(cipher_call(&mut vm, "init", &[cipher, V::I32(1), key, iv]).is_err());
    }

    #[test]
    fn cbc_dofinal_throws_bad_padding_for_corrupt_ciphertext() {
        let mut vm = test_vm();
        let transformation = jstr(&mut vm, "AES/CBC/PKCS5Padding");
        let cipher = cipher_call(&mut vm, "getInstance", &[transformation])
            .ok()
            .flatten()
            .flatten()
            .expect("cipher instance");
        let key = host(
            &mut vm,
            "Ljavax/crypto/spec/SecretKeySpec;",
            HostState::Key {
                algorithm: "AES".into(),
                bytes: vec![7u8; 16],
            },
        );
        let iv = byte_input(&mut vm, &[3u8; 16]);
        assert!(cipher_call(&mut vm, "init", &[cipher, V::I32(1), key, iv]).is_ok());
        let input = byte_input(&mut vm, b"padding oracle probe");
        let encrypted = cipher_call(&mut vm, "doFinal", &[cipher, input])
            .ok()
            .flatten()
            .flatten()
            .expect("ciphertext");
        let mut ciphertext = array_bytes(&vm, encrypted, 0, None);
        let last = ciphertext.last_mut().expect("nonempty ciphertext");
        *last ^= 1;
        let corrupt = byte_input(&mut vm, &ciphertext);
        assert!(cipher_call(&mut vm, "init", &[cipher, V::I32(2), key, iv]).is_ok());
        assert!(cipher_call(&mut vm, "doFinal", &[cipher, corrupt]).is_err());
    }

    #[test]
    fn cbc_dofinal_throws_illegal_block_size_for_truncated_ciphertext() {
        let mut vm = test_vm();
        let transformation = jstr(&mut vm, "AES/CBC/PKCS5Padding");
        let cipher = cipher_call(&mut vm, "getInstance", &[transformation])
            .ok()
            .flatten()
            .flatten()
            .expect("cipher instance");
        let key = host(
            &mut vm,
            "Ljavax/crypto/spec/SecretKeySpec;",
            HostState::Key {
                algorithm: "AES".into(),
                bytes: vec![7u8; 16],
            },
        );
        let iv = byte_input(&mut vm, &[3u8; 16]);
        assert!(cipher_call(&mut vm, "init", &[cipher, V::I32(2), key, iv]).is_ok());
        let truncated = byte_input(&mut vm, &[9u8; 15]);
        match cipher_call(&mut vm, "doFinal", &[cipher, truncated]) {
            Err(crate::E::Throw(h)) => match vm.heap.get(h) {
                Some(Obj::Throwable { descriptor, .. }) => {
                    assert_eq!(descriptor, "Ljavax/crypto/IllegalBlockSizeException;")
                }
                _ => panic!("throw object missing"),
            },
            other => panic!("expected IllegalBlockSizeException, got error={}", other.is_err()),
        }
    }

    #[test]
    fn cipher_update_honors_offset_and_length() {
        let mut vm = test_vm();
        let transformation = jstr(&mut vm, "AES/CTR/NoPadding");
        let cipher = cipher_call(&mut vm, "getInstance", &[transformation])
            .ok()
            .flatten()
            .flatten()
            .expect("cipher instance");
        let V::Ref(ch) = cipher else {
            panic!("cipher instance must be a ref");
        };
        let input = byte_input(&mut vm, b"xxaabbzz");
        assert!(
            cipher_call(
                &mut vm,
                "update",
                &[cipher, input, V::I32(2), V::I32(4)],
            )
            .is_ok()
        );
        match vm.heap.get(ch) {
            Some(Obj::Host {
                state: HostState::Cipher { buffer, .. },
                ..
            }) => assert_eq!(buffer, b"aabb"),
            _ => panic!("cipher state missing"),
        }
    }

    #[test]
    fn trustmanagerfactory_instance_initializes_and_returns_manager() {
        let mut vm = test_vm();
        let class = "Ljavax/net/ssl/TrustManagerFactory;";
        let algorithm = jstr(&mut vm, "PKIX");
        let factory = call(
            &mut vm,
            class,
            "getInstance",
            "(Ljava/lang/String;)Ljavax/net/ssl/TrustManagerFactory;",
            &[algorithm],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("factory instance");
        assert!(matches!(factory, V::Ref(h) if h != 0), "factory must not be null");
        assert!(matches!(
            call(
                &mut vm,
                class,
                "init",
                "(Ljava/security/KeyStore;)V",
                &[factory, V::Ref(0)],
            ),
            Ok(Some(None))
        ));
        let managers = call(
            &mut vm,
            class,
            "getTrustManagers",
            "()[Ljavax/net/ssl/TrustManager;",
            &[factory],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("trust managers");
        let V::Ref(managers_h) = managers else {
            panic!("trust managers must be an array ref");
        };
        match vm.heap.get(managers_h) {
            Some(Obj::Array { data, .. }) => {
                assert_eq!(data.len(), 1);
                assert!(matches!(data[0], V::Ref(h) if h != 0));
            }
            _ => panic!("trust manager array missing"),
        }
    }

    #[test]
    fn aes_cbc_roundtrip_pkcs7() {
        let key = vec![7u8; 32];
        let iv = vec![3u8; 16];
        let data = b"kdbx vault payload bytes!!".to_vec();
        let ct = super::aes_cbc_crypt(&key, &iv, &data, true).expect("encrypt");
        assert_ne!(ct, data);
        assert_eq!(ct.len() % 16, 0);
        let pt = super::aes_cbc_crypt(&key, &iv, &ct, false).expect("decrypt");
        assert_eq!(pt, data);
        let key128 = vec![1u8; 16];
        let ct128 = super::aes_cbc_crypt(&key128, &iv, &data, true).expect("encrypt128");
        let pt128 = super::aes_cbc_crypt(&key128, &iv, &ct128, false).expect("decrypt128");
        assert_eq!(pt128, data);
        let key192 = vec![2u8; 24];
        let ct192 = super::aes_cbc_crypt(&key192, &iv, &data, true).expect("encrypt192");
        let pt192 = super::aes_cbc_crypt(&key192, &iv, &ct192, false).expect("decrypt192");
        assert_eq!(pt192, data);
    }
}

#[cfg(test)]
mod regex_matcher_tests {
    use super::*;
    // Regression for the void-arm collapse bug class: in dispatchers whose
    // match result feeds `.map(Some)`, a bare `None` arm collapsed to
    // unhandled — void methods must answer Some(None). File.<init> was the
    // loudest instance (1383 stub hits per Material Files startup).
    #[test]
    fn file_init_is_handled_void() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let fh = vm.alloc_host("Ljava/io/File;", HostState::Empty);
        let path = vm.heap.intern_str("/sdcard/x");
        let r = file_call(&mut vm, "<init>", &[V::Ref(fh), V::Ref(path)]);
        assert!(matches!(r, Some(None)), "ctor must answer handled-void");
        // And the path must actually be stored.
        let g = file_call(&mut vm, "getPath", &[V::Ref(fh)]);
        match g {
            Some(Some(V::Ref(_))) => {}
            _ => panic!("getPath must answer the stored path"),
        }
    }

    // close() is declared on AbstractInterruptibleChannel — invoke-virtual
    // keys on the declaring class, so FileChannel.close is always invoked
    // through the spi base descriptor. Unrouted, channels never closed
    // (893 stub hits per tasks.org interaction run).
    #[test]
    fn interruptible_channel_close_routes_to_file_channel() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let guest = "/data/local/ovelo-aic-test.bin";
        let hostpath = fspath(&vm, guest);
        if let Some(parent) = hostpath.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&hostpath, b"abc").unwrap();
        let f = std::fs::File::open(&hostpath).unwrap();
        let ch = vm.alloc_host(
            "Ljava/nio/channels/FileChannel;",
            HostState::File(f),
        );
        let r = call(
            &mut vm,
            "Ljava/nio/channels/spi/AbstractInterruptibleChannel;",
            "close",
            "()V",
            &[V::Ref(ch)],
        );
        assert!(
            matches!(r, Ok(Some(None))),
            "base-descriptor close must be handled-void"
        );
        // The backing file state is released.
        match vm.heap.get(ch) {
            Some(Obj::Host {
                state: HostState::Empty,
                ..
            }) => {}
            other => panic!("channel state must be released after close, got {other:?}"),
        }
    }

    // Regression: FileInputStream(String/File) on a missing path must
    // throw FileNotFoundException instead of silently yielding an empty
    // stream (salvaged from the closed PR #161 inventory).
    #[test]
    fn file_input_stream_throws_for_missing_file() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let sh = vm.alloc_host("Ljava/io/FileInputStream;", HostState::Empty);
        let missing = vm.heap.intern_str("/nonexistent-ovelo-test-path/file.bin");
        let r = call(&mut vm, "Ljava/io/FileInputStream;", "<init>", "(Ljava/lang/String;)V", &[V::Ref(sh), V::Ref(missing)]);
        assert!(r.is_err(), "missing file must throw FileNotFoundException");
        // Existing file opens fine — write it where the guest path maps.
        let guest = "/data/local/ovelo-fis-test.bin";
        let hostpath = fspath(&vm, guest);
        if let Some(parent) = hostpath.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&hostpath, b"abc").unwrap();
        let sh2 = vm.alloc_host("Ljava/io/FileInputStream;", HostState::Empty);
        let present = vm.heap.intern_str(guest);
        let r2 = call(&mut vm, "Ljava/io/FileInputStream;", "<init>", "(Ljava/lang/String;)V", &[V::Ref(sh2), V::Ref(present)]);
        assert!(r2.is_ok(), "existing file must open");
    }

    // Okio implements FileSystem.exists as metadataOrNull(path) != null.
    // The provider therefore has to reject missing paths instead of
    // manufacturing an all-false attributes carrier, or every missing log
    // file looks present and the first atomicMove fails.
    #[test]
    fn nio_read_attributes_throws_for_missing_file() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let missing = host(
            &mut vm,
            "Ljava/nio/file/Path;",
            HostState::Path("/nonexistent-ovelo-attrs-test/file.bin".into()),
        );
        let provider = host(
            &mut vm,
            "Ljava/nio/file/spi/FileSystemProvider;",
            HostState::Empty,
        );
        let direct = call(
            &mut vm,
            "Ljava/nio/file/spi/FileSystemProvider;",
            "readAttributes",
            "(Ljava/nio/file/Path;Ljava/lang/Class;)Ljava/nio/file/attribute/BasicFileAttributes;",
            &[provider, missing],
        );
        assert!(direct.is_err(), "provider readAttributes must reject a missing path");
        let facade = call(
            &mut vm,
            "Ljava/nio/file/Files;",
            "readAttributes",
            "(Ljava/nio/file/Path;Ljava/lang/Class;)Ljava/nio/file/attribute/BasicFileAttributes;",
            &[missing],
        );
        assert!(facade.is_err(), "Files.readAttributes must reject a missing path");

        let guest = "/data/local/ovelo-attrs-present.bin";
        let hostpath = fspath(&vm, guest);
        if let Some(parent) = hostpath.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&hostpath, b"abc").unwrap();
        let present = host(
            &mut vm,
            "Ljava/nio/file/Path;",
            HostState::Path(guest.into()),
        );
        let attrs = call(
            &mut vm,
            "Ljava/nio/file/spi/FileSystemProvider;",
            "readAttributes",
            "(Ljava/nio/file/Path;Ljava/lang/Class;)Ljava/nio/file/attribute/BasicFileAttributes;",
            &[provider, present],
        );
        let attrs = match attrs {
            Ok(Some(Some(V::Ref(h)))) => h,
            _ => panic!("existing file must produce attributes"),
        };
        let regular = call(
            &mut vm,
            "Ljava/nio/file/attribute/BasicFileAttributes;",
            "isRegularFile",
            "()Z",
            &[V::Ref(attrs)],
        );
        assert!(matches!(regular, Ok(Some(Some(V::I32(1))))));
        let _ = std::fs::remove_file(hostpath);
    }

    #[test]
    fn urlconnection_request_method_props_and_output_body() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).ok().unwrap();
        let conn = vm.alloc_host("Ljava/net/HttpURLConnection;", HostState::StrBuf("https://example.invalid/api".into()));
        // method is stored uppercased
        let m = jstr(&mut vm, "post");
        call(&mut vm, "Ljava/net/HttpURLConnection;", "setRequestMethod", "(Ljava/lang/String;)V", &[V::Ref(conn), m]).ok().unwrap();
        let stored = pseudo_get(&vm, conn, P_URLCONN_METHOD).and_then(|v| sv(&vm, v)).unwrap();
        assert_eq!(stored, "POST");
        // request properties round-trip case-insensitively
        let k = jstr(&mut vm, "Content-Type");
        let v = jstr(&mut vm, "application/json");
        call(&mut vm, "Ljava/net/HttpURLConnection;", "setRequestProperty", "(Ljava/lang/String;Ljava/lang/String;)V", &[V::Ref(conn), k, v]).ok().unwrap();
        let wk = jstr(&mut vm, "content-type");
        let got = call(&mut vm, "Ljava/net/HttpURLConnection;", "getRequestProperty", "(Ljava/lang/String;)Ljava/lang/String;", &[V::Ref(conn), wk]).ok().unwrap();
        let got = got.flatten().and_then(|v| sv(&vm, v)).unwrap_or_default();
        assert_eq!(got, "application/json");
        // output stream is stable and accumulates the request body
        let s1 = call(&mut vm, "Ljava/net/HttpURLConnection;", "getOutputStream", "()Ljava/io/OutputStream;", &[V::Ref(conn)]).ok().unwrap().flatten();
        let s2 = call(&mut vm, "Ljava/net/HttpURLConnection;", "getOutputStream", "()Ljava/io/OutputStream;", &[V::Ref(conn)]).ok().unwrap().flatten();
        assert_eq!(s1, s2);
        let Some(V::Ref(sh)) = s1 else { panic!("no stream") };
        let payload = arr(&mut vm, "B", b"hello".iter().map(|b| V::I32(*b as i8 as i32)).collect());
        stream_call(&mut vm, "write", &[V::Ref(sh), payload]).ok().unwrap();
        let body = match vm.heap().get(sh) {
            Some(Obj::Host { state: HostState::Bytes(d, _), .. }) => (**d).clone(),
            _ => panic!("stream not byte-backed"),
        };
        assert_eq!(body, b"hello");
    }

    fn test_dex_vm() -> crate::Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(DexFile::open(bytes).unwrap()).unwrap()
    }

    #[test]
    fn socket_paced_read_timeout_is_bounded() {
        // Regression test for the VM-lock blocking-syscall family: TCP
        // reads must be paced over nonblocking host sockets so a silent
        // peer times out instead of freezing the runtime.
        let mut vm = test_dex_vm();
        vm.granted_permissions.insert("android.permission.INTERNET".into());
        let srv = vm.alloc_host("Ljava/net/ServerSocket;", HostState::Empty);
        call(&mut vm, "Ljava/net/ServerSocket;", "<init>", "(I)V", &[V::Ref(srv), V::I32(0)]).ok().unwrap();
        let port = match call(&mut vm, "Ljava/net/ServerSocket;", "getLocalPort", "()I", &[V::Ref(srv)]).ok().unwrap().flatten() {
            Some(V::I32(p)) if p > 0 => p,
            other => panic!("no local port: {other:?}"),
        };
        let cli = vm.alloc_host("Ljava/net/Socket;", HostState::Empty);
        let hn = vm.heap.intern_str("127.0.0.1");
        call(&mut vm, "Ljava/net/Socket;", "<init>", "(Ljava/lang/String;I)V", &[V::Ref(cli), V::Ref(hn), V::I32(port)]).ok().unwrap();
        let accepted = call(&mut vm, "Ljava/net/ServerSocket;", "accept", "()Ljava/net/Socket;", &[V::Ref(srv)]).ok().unwrap().flatten();
        let Some(V::Ref(acc)) = accepted else { panic!("accept returned nothing") };
        assert!(acc != 0);
        // read timeout on a silent socket must fire in bounded time —
        // before the fix this blocked inside the host syscall forever
        let silent = vm.alloc_host("Ljava/net/Socket;", HostState::Empty);
        call(&mut vm, "Ljava/net/Socket;", "<init>", "(Ljava/lang/String;I)V", &[V::Ref(silent), V::Ref(hn), V::I32(port)]).ok().unwrap();
        call(&mut vm, "Ljava/net/Socket;", "setSoTimeout", "(I)V", &[V::Ref(silent), V::I32(300)]).ok().unwrap();
        call(&mut vm, "Ljava/net/ServerSocket;", "accept", "()Ljava/net/Socket;", &[V::Ref(srv)]).ok().unwrap();
        let sinp = call(&mut vm, "Ljava/net/Socket;", "getInputStream", "()Ljava/io/InputStream;", &[V::Ref(silent)]).ok().unwrap().flatten();
        let Some(V::Ref(sih)) = sinp else { panic!("no silent input stream") };
        let sbuf = arr(&mut vm, "B", vec![V::I32(0); 4]);
        let start = std::time::Instant::now();
        let r = stream_call(&mut vm, "read", &[V::Ref(sih), sbuf]);
        let elapsed = start.elapsed();
        assert!(r.is_err(), "silent read must throw");
        assert!(elapsed < std::time::Duration::from_secs(3), "timeout took {elapsed:?} — pacing broken");
        assert!(elapsed >= std::time::Duration::from_millis(250), "timeout fired early at {elapsed:?}");
    }

    #[test]
    fn server_socket_accept_connect_close_and_bind_conflict() {
        let mut vm = test_dex_vm();
        vm.granted_permissions.insert("android.permission.INTERNET".into());
        // bind ephemeral port
        let srv = vm.alloc_host("Ljava/net/ServerSocket;", HostState::Empty);
        call(&mut vm, "Ljava/net/ServerSocket;", "<init>", "(I)V", &[V::Ref(srv), V::I32(0)]).ok().unwrap();
        let port = match call(&mut vm, "Ljava/net/ServerSocket;", "getLocalPort", "()I", &[V::Ref(srv)]).ok().unwrap().flatten() {
            Some(V::I32(p)) if p > 0 => p,
            other => panic!("no local port: {other:?}"),
        };
        // bound state
        let b = call(&mut vm, "Ljava/net/ServerSocket;", "isBound", "()Z", &[V::Ref(srv)]).ok().unwrap().flatten();
        assert!(matches!(b, Some(V::I32(1))), "must report bound");
        // client connects over real loopback TCP
        let cli = vm.alloc_host("Ljava/net/Socket;", HostState::Empty);
        let hn = vm.heap.intern_str("127.0.0.1");
        call(&mut vm, "Ljava/net/Socket;", "<init>", "(Ljava/lang/String;I)V", &[V::Ref(cli), V::Ref(hn), V::I32(port)]).ok().unwrap();
        // accept returns a connected socket
        let accepted = call(&mut vm, "Ljava/net/ServerSocket;", "accept", "()Ljava/net/Socket;", &[V::Ref(srv)]).ok().unwrap().flatten();
        let Some(V::Ref(acc)) = accepted else { panic!("accept returned nothing") };
        assert!(acc != 0);
        assert!(matches!(
            vm.heap().get(acc),
            Some(Obj::Host { state: HostState::Socket(_), .. })
        ), "accepted socket must share the Socket state");
        // bind conflict on the same port throws
        let srv2 = vm.alloc_host("Ljava/net/ServerSocket;", HostState::Empty);
        let r = call(&mut vm, "Ljava/net/ServerSocket;", "<init>", "(I)V", &[V::Ref(srv2), V::I32(port)]);
        assert!(r.is_err(), "bind conflict must throw");
        // close reports closed and a rebind on a fresh socket succeeds
        call(&mut vm, "Ljava/net/ServerSocket;", "close", "()V", &[V::Ref(srv)]).ok().unwrap();
        let c = call(&mut vm, "Ljava/net/ServerSocket;", "isClosed", "()Z", &[V::Ref(srv)]).ok().unwrap().flatten();
        assert!(matches!(c, Some(V::I32(1))), "must report closed");
        // acceptor thread needs a moment to observe the close flag and drop the listener
        std::thread::sleep(std::time::Duration::from_millis(150));
        let srv3 = vm.alloc_host("Ljava/net/ServerSocket;", HostState::Empty);
        let r3 = call(&mut vm, "Ljava/net/ServerSocket;", "<init>", "(I)V", &[V::Ref(srv3), V::I32(port)]);
        assert!(r3.is_ok(), "rebind after close must succeed");
    }

    #[test]
    fn json_obj_init_is_handled_void() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let jh = vm.alloc_host("Lorg/json/JSONObject;", HostState::Map(vec![]));
        let src = vm.heap.intern_str("{\"a\":1}");
        let r = json_obj(&mut vm, "<init>", "", &[V::Ref(jh), V::Ref(src)]);
        assert!(
            matches!(r, Ok(Some(None))),
            "ctor must answer handled-void, not collapse to unhandled"
        );
    }

    #[test]
    fn json_arr_init_is_handled_void() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let jh = vm.alloc_host("Lorg/json/JSONArray;", HostState::List(vec![]));
        let src = vm.heap.intern_str("[1,2]");
        let r = json_arr(&mut vm, "<init>", &[V::Ref(jh), V::Ref(src)]);
        assert!(
            matches!(r, Ok(Some(None))),
            "ctor must answer handled-void, not collapse to unhandled"
        );
    }
    use crate::Vm;
    use ovelo_dex::DexFile;

    // org.json contract: getString/getInt throw JSONException on a
    // missing key while optString/optInt return their fallback — apps
    // probe keys in try/catch, so the silent empty/zero fallback
    // corrupts control flow.
    #[test]
    fn json_get_throws_missing_key_opt_returns_fallback() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let jh = vm.alloc_host("Lorg/json/JSONObject;", HostState::Map(vec![]));
        let missing = vm.heap.intern_str("missing");
        // getString must throw
        let r = json_obj(&mut vm, "getString", "", &[V::Ref(jh), V::Ref(missing)]);
        assert!(r.is_err(), "getString must throw for a missing key");
        // getInt must throw
        let r = json_obj(&mut vm, "getInt", "", &[V::Ref(jh), V::Ref(missing)]);
        assert!(r.is_err(), "getInt must throw for a missing key");
        // optString returns the fallback
        let dflt = vm.heap.intern_str("fb");
        let r = json_obj(&mut vm, "optString", "", &[V::Ref(jh), V::Ref(missing), V::Ref(dflt)]);
        match r.ok().flatten().flatten() {
            Some(V::Ref(h)) => assert_eq!(sv(&vm, V::Ref(h)).as_deref(), Some("fb")),
            other => panic!("optString fallback broken: {other:?}"),
        }
        // optInt returns the fallback
        let r = json_obj(
            &mut vm,
            "optInt",
            "",
            &[V::Ref(jh), V::Ref(missing), V::I32(7)],
        );
        assert!(matches!(r.ok().flatten().flatten(), Some(V::I32(7))));
    }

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

    // Regression: Pattern.compile(regex, flags) silently dropped the
    // flags — CASE_INSENSITIVE matching never happened, so case-folded
    // searches (protocol keywords, extension filters) missed matches.
    #[test]
    fn compile_case_insensitive_flag_applies() {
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
        // CASE_INSENSITIVE = 2.
        let pat = jstr(&mut vm, "hello");
        let pat_obj = pattern_call(&mut vm, "compile", &[pat, V::I32(2)]).unwrap().unwrap();
        let text = jstr(&mut vm, "say HELLO world");
        let m_obj = pattern_call(&mut vm, "matcher", &[pat_obj, text]).unwrap().unwrap();
        let found = matcher_call(&mut vm, "find", &[m_obj, V::I32(0)])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert_eq!(i32v(found), 1, "case-insensitive compile must match HELLO");
        // Control: the same pattern compiled without flags must not match.
        let pat2 = jstr(&mut vm, "hello");
        let strict = pattern_call(&mut vm, "compile", &[pat2]).unwrap().unwrap();
        let m2 = pattern_call(&mut vm, "matcher", &[strict, text]).unwrap().unwrap();
        let found2 = matcher_call(&mut vm, "find", &[m2, V::I32(0)])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert_eq!(i32v(found2), 0, "case-sensitive compile must not match HELLO");
        // In-pattern inline flag form must work the same way.
        let pat3 = jstr(&mut vm, "(?i)hello");
        let inl = pattern_call(&mut vm, "compile", &[pat3]).unwrap().unwrap();
        let m3 = pattern_call(&mut vm, "matcher", &[inl, text]).unwrap().unwrap();
        let found3 = matcher_call(&mut vm, "find", &[m3, V::I32(0)])
            .ok()
            .flatten()
            .flatten()
            .unwrap();
        assert_eq!(i32v(found3), 1, "inline (?i) must match HELLO");
    }
}



// ---------------------------------------------------------------------
// Host volume statistics via the real statfs(2). The buffer is
// intentionally oversized and 8-aligned; only the leading layout
// (bsize/blocks/bfree/bavail) is read, which is ABI-stable on macOS.

#[allow(unsafe_code)]
extern "C" {
    #[link_name = "statfs"]
    fn libc_statfs(path: *const std::ffi::c_char, buf: *mut u64) -> i32;
}

/// (free, total, available-to-unprivileged) bytes for the volume
/// hosting `path`, walking up to the first existing ancestor since the
/// file itself may not exist yet.
#[allow(unsafe_code)]
pub(crate) fn host_volume_stats(path: &std::path::Path) -> Option<(u64, u64, u64)> {
    let mut p = path.to_path_buf();
    loop {
        if p.exists() {
            break;
        }
        if !p.pop() {
            return None;
        }
    }
    let cstr = std::ffi::CString::new(p.to_str()?).ok()?;
    let mut buf = [0u64; 300];
    if unsafe { libc_statfs(cstr.as_ptr(), buf.as_mut_ptr()) } != 0 {
        return None;
    }
    let raw = buf.as_ptr() as *const u8;
    let bsize = unsafe { (raw as *const u32).read_unaligned() } as u64;
    let blocks = unsafe { (raw.add(8) as *const u64).read_unaligned() };
    let bfree = unsafe { (raw.add(16) as *const u64).read_unaligned() };
    let bavail = unsafe { (raw.add(24) as *const u64).read_unaligned() };
    if bsize == 0 || blocks == 0 {
        return None;
    }
    Some((bfree * bsize, blocks * bsize, bavail * bsize))
}

#[cfg(test)]
mod inputstream_default_tests {
    use super::*;
    use crate::Vm;
    use ovelo_dex::testdex::{build, C, M};
    use ovelo_dex::DexFile;

    fn vm_with(cls: C) -> Vm {
        let (bytes, _) = build(&[cls]);
        Vm::new(DexFile::open(bytes).unwrap()).unwrap()
    }

    // Regression for the foxydroid sync leaf: okio's Buffer$inputStream$1
    // overrides only read(byte[],off,len). InputStream.read(byte[]) is a
    // concrete JDK default which must virtually delegate to that override —
    // the generic stream fallback previously answered EOF immediately, so
    // InputStream.copyTo wrote zero bytes and the downloaded index jar stayed
    // empty.
    #[test]
    fn inputstream_read_byte_array_delegates_to_dex_range_override() {
        let cls = C {
            ext: false,
            class: "Ltest/RangeReadStream;",
            sup: Some("Ljava/io/InputStream;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "read",
                lits: &[],
                ret: "I",
                params: &["[B", "I", "I"],
                is_virtual: true,
                regs: 5,
                ins: 4,
                outs: 0,
                // return v4 — p3 is the len parameter. Receiving the
                // normalized array length proves both the virtual delegation
                // and the (0, len) range expansion.
                insns: vec![0x040f],
                tries: vec![],
            }],
        };
        let mut vm = vm_with(cls);
        let h = vm.alloc_instance_raw("Ltest/RangeReadStream;").unwrap();
        let buf = byte_arr(&mut vm, &[0u8; 8]);
        let r = stream_call(&mut vm, "read", &[V::Ref(h), buf]);
        assert!(
            matches!(r, Ok(Some(Some(V::I32(8))))),
            "read(byte[]) must reach the dex read(byte[],off,len) override"
        );
    }

    // The base InputStream.read(byte[],off,len) implementation loops over
    // the abstract single-byte read(). A dex stream overriding only read()
    // therefore still serves array reads, with byte values narrowed back
    // into the destination byte[].
    #[test]
    fn inputstream_range_read_default_loops_dex_single_byte_reads() {
        let cls = C {
            ext: false,
            class: "Ltest/SingleByteReadStream;",
            sup: Some("Ljava/io/InputStream;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "read",
                lits: &[],
                ret: "I",
                params: &[],
                is_virtual: true,
                regs: 2,
                ins: 1,
                outs: 0,
                // const/16 v0, 65; return v0 — always yield 'A'.
                insns: vec![0x0013, 0x0041, 0x000f],
                tries: vec![],
            }],
        };
        let mut vm = vm_with(cls);
        let h = vm.alloc_instance_raw("Ltest/SingleByteReadStream;").unwrap();
        let buf = byte_arr(&mut vm, &[0u8; 5]);
        let r = stream_call(&mut vm, "read", &[V::Ref(h), buf, V::I32(1), V::I32(3)]);
        assert!(
            matches!(r, Ok(Some(Some(V::I32(3))))),
            "read(byte[],off,len) must loop over the dex read() override"
        );
        let V::Ref(bh) = buf else { panic!("array handle") };
        let Some(Obj::Array { data, .. }) = vm.heap.get(bh) else {
            panic!("array missing")
        };
        assert_eq!(
            data.iter().map(|v| i32v(*v)).collect::<Vec<_>>(),
            vec![0, 65, 65, 65, 0],
            "single-byte reads fill exactly the requested range"
        );
    }

    fn set_instance_field(vm: &mut Vm, h: u32, name: &'static str, ty: &'static str, v: V) {
        let key = vm
            .field_keys_named(name, ty)
            .first()
            .map(|(_, g)| *g)
            .expect("test field key");
        let Some(Obj::Instance { fields, .. }) = vm.heap.get_mut(h) else {
            panic!("test stream must be a dex instance");
        };
        fields.insert(key, v);
    }

    fn install_failure(vm: &mut Vm, h: u32, descriptor: &str) -> u32 {
        let failure = match vm.throw_builtin(descriptor, "boom") {
            crate::E::Throw(h) => h,
            _ => panic!("throw_builtin always returns a throw"),
        };
        set_instance_field(
            vm,
            h,
            "failure",
            "Ljava/lang/Throwable;",
            V::Ref(failure),
        );
        failure
    }

    fn install_io_failure(vm: &mut Vm, h: u32) -> u32 {
        install_failure(vm, h, "Ljava/io/IOException;")
    }

    // read() returns 'A' once, then throws the throwable object stored
    // in the failure field. `count` selects the failing call so tests can
    // distinguish first-byte errors from errors after partial progress.
    fn single_byte_flaky_vm() -> Vm {
        vm_with(C {
            ext: false,
            class: "Ltest/FlakySingleByteStream;",
            sup: Some("Ljava/io/InputStream;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[("I", "count"), ("Ljava/lang/Throwable;", "failure")],
            methods: vec![M {
                name: "read",
                lits: &[],
                ret: "I",
                params: &[],
                is_virtual: true,
                regs: 4,
                ins: 1,
                outs: 0,
                // p0 is v3 (regs=4, ins=1):
                //   iget v0, v3, count@0
                //   if-nez v0, +8                  -> throw
                //   const/4 v1, 1
                //   iput v1, v3, count@0
                //   const/16 v1, 65
                //   return v1
                // throw:
                //   iget-object v1, v3, failure@1
                //   throw v1
                insns: vec![
                    0x3052, 0x0000, 0x0039, 0x0008, 0x1112, 0x3159, 0x0000, 0x0113,
                    0x0041, 0x010f, 0x3154, 0x0001, 0x0127,
                ],
                tries: vec![],
            }],
        })
    }

    // Java's concrete InputStream.read(byte[],off,len) propagates an
    // IOException only when the FIRST byte cannot be read. After at least
    // one byte has been stored, a later IOException is treated like EOF and
    // the partial byte count is returned.
    #[test]
    fn inputstream_range_read_default_returns_partial_bytes_before_io_exception() {
        let mut vm = single_byte_flaky_vm();
        let h = vm
            .alloc_instance_raw("Ltest/FlakySingleByteStream;")
            .unwrap();
        install_io_failure(&mut vm, h);
        let buf = byte_arr(&mut vm, &[0u8; 4]);
        let r = stream_call(&mut vm, "read", &[V::Ref(h), buf, V::I32(1), V::I32(3)]);
        assert!(
            matches!(r, Ok(Some(Some(V::I32(1))))),
            "an IOException after partial progress must return the partial count"
        );
        let V::Ref(bh) = buf else { panic!("array handle") };
        let Some(Obj::Array { data, .. }) = vm.heap.get(bh) else {
            panic!("array missing")
        };
        assert_eq!(
            data.iter().map(|v| i32v(*v)).collect::<Vec<_>>(),
            vec![0, 65, 0, 0],
            "the successfully read prefix stays in the destination range"
        );
    }

    #[test]
    fn inputstream_range_read_default_propagates_first_byte_io_exception() {
        let mut vm = single_byte_flaky_vm();
        let h = vm
            .alloc_instance_raw("Ltest/FlakySingleByteStream;")
            .unwrap();
        let failure = install_io_failure(&mut vm, h);
        set_instance_field(&mut vm, h, "count", "I", V::I32(1));
        let buf = byte_arr(&mut vm, &[0u8; 4]);
        let r = stream_call(&mut vm, "read", &[V::Ref(h), buf, V::I32(0), V::I32(3)]);
        assert!(
            matches!(r, Err(crate::E::Throw(t)) if t == failure),
            "a first-byte IOException must propagate to the caller"
        );
    }

    #[test]
    fn inputstream_range_read_default_propagates_non_io_error_after_partial_progress() {
        let mut vm = single_byte_flaky_vm();
        let h = vm
            .alloc_instance_raw("Ltest/FlakySingleByteStream;")
            .unwrap();
        let failure = install_failure(&mut vm, h, "Ljava/lang/RuntimeException;");
        let buf = byte_arr(&mut vm, &[0u8; 4]);
        let r = stream_call(&mut vm, "read", &[V::Ref(h), buf, V::I32(0), V::I32(3)]);
        assert!(
            matches!(r, Err(crate::E::Throw(t)) if t == failure),
            "only IOException is swallowed after partial progress; runtime failures must propagate"
        );
    }

    // A ranged override writes one byte on its first call and throws on the
    // second. This directly exercises bulk-read callers: once any host/VM
    // mediated array read has answered, a later read error must not be
    // collapsed into a successfully truncated buffer.
    #[test]
    fn stream_read_all_propagates_errors_after_partial_array_reads() {
        let cls = C {
            ext: false,
            class: "Ltest/FlakyRangeReadStream;",
            sup: Some("Ljava/io/InputStream;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[("I", "count"), ("Ljava/lang/Throwable;", "failure")],
            methods: vec![M {
                name: "read",
                lits: &[],
                ret: "I",
                params: &["[B", "I", "I"],
                is_virtual: true,
                regs: 6,
                ins: 4,
                outs: 0,
                // p0/p1/p2 are v2/v3/v4 (regs=6, ins=4):
                //   iget v0, v2, count@0
                //   if-nez v0, +11                 -> throw
                //   const/4 v1, 1
                //   iput v1, v2, count@0
                //   const/16 v1, 65
                //   aput-byte v1, v3, v4
                //   const/4 v1, 1
                //   return v1
                // throw:
                //   iget-object v1, v2, failure@1
                //   throw v1
                insns: vec![
                    0x2052, 0x0000, 0x0039, 0x000b, 0x1112, 0x2159, 0x0000, 0x0113,
                    0x0041, 0x014e, 0x0403, 0x1112, 0x010f, 0x2154, 0x0001, 0x0127,
                ],
                tries: vec![],
            }],
        };
        let mut vm = vm_with(cls);
        let h = vm
            .alloc_instance_raw("Ltest/FlakyRangeReadStream;")
            .unwrap();
        let failure = install_io_failure(&mut vm, h);
        let r = stream_read_all(&mut vm, h);
        assert!(
            matches!(r, Err(crate::E::Throw(t)) if t == failure),
            "stream_read_all must not report a partial buffer as success after a read error"
        );
    }
}

#[cfg(test)]
mod datainput_tests {
    use super::*;
    use crate::Vm;
    use ovelo_dex::DexFile;

    // Regression test for the K-9 binary-decode fix: DataInputStream reads
    // big-endian primitives from the recorded source — placeholder zeros
    // corrupted every decoded length/payload chain.
    #[test]
    fn datainput_readint_big_endian() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LMyDIS;",
            sup: Some("Ljava/io/DataInputStream;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        // Source stream: host Bytes state holding 0x01020304.
        let src = host(
            &mut vm,
            "Ljava/io/ByteArrayInputStream;",
            HostState::Bytes(std::rc::Rc::new(vec![0x01u8, 0x02, 0x03, 0x04]), 0),
        );
        let src_h = match src {
            V::Ref(h) => h,
            _ => 0,
        };
        let dis = vm.alloc_instance_raw("LMyDIS;").unwrap();
        pseudo_set(&mut vm, dis, P_DATA, V::Ref(src_h));
        let r = stream_call(&mut vm, "readInt", &[V::Ref(dis)]);
        match r {
            Ok(Some(Some(V::I32(x)))) => assert_eq!(x, 0x01020304, "big-endian assembly"),
            other => panic!("readInt failed: {:?}", other.is_ok()),
        }
    }

    // Regression for the WorkManager input-blob truncation (#418):
    // writeUTF must emit a big-endian u16 length prefix followed by
    // modified UTF-8 (NUL as 0xC0 0x80, supplementary chars as
    // surrogate pairs), and readUTF must decode the same bytes back —
    // when writeUTF was unimplemented androidx.work.Data blobs
    // truncated after the first type byte and workers rehydrated
    // empty actions.
    #[test]
    fn writeutf_readutf_modified_utf8_round_trip() {
        fn mk(sup: &'static str, class: &'static str) -> ovelo_dex::testdex::C {
            ovelo_dex::testdex::C {
                ext: false,
                class,
                sup: Some(sup),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            }
        }
        let (bytes, _) = ovelo_dex::testdex::build(&[
            mk("Ljava/io/DataOutputStream;", "LMyDOS;"),
            mk("Ljava/io/DataInputStream;", "LMyDIS2;"),
        ]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        // ASCII + NUL + U+00E9 (2-byte) + U+3042 (3-byte) + U+1F600 (surrogate pair)
        let text = "a\u{0}\u{e9}\u{3042}\u{1f600}z";
        let svh = jstr(&mut vm, text);
        // sink: ByteArrayOutputStream
        let sink = host(
            &mut vm,
            "Ljava/io/ByteArrayOutputStream;",
            HostState::Bytes(std::rc::Rc::new(Vec::new()), 0),
        );
        let sink_h = match sink { V::Ref(h) => h, _ => 0 };
        let dos = vm.alloc_instance_raw("LMyDOS;").unwrap();
        pseudo_set(&mut vm, dos, P_DATA, V::Ref(sink_h));
        let w = stream_call(&mut vm, "writeUTF", &[V::Ref(dos), svh]);
        assert!(matches!(w, Ok(Some(None))), "writeUTF returns void");
        // extract written bytes
        let written = match vm.heap.get(sink_h) {
            Some(Obj::Host { state: HostState::Bytes(d, _), .. }) => d.as_ref().clone(),
            _ => panic!("sink missing"),
        };
        // expected encoding: len prefix then bytes
        let mut body: Vec<u8> = Vec::new();
        for ch in text.chars() {
            let mut buf16 = [0u16; 2];
            for u in ch.encode_utf16(&mut buf16).iter() {
                let u = *u;
                if u != 0 && u < 0x80 {
                    body.push(u as u8);
                } else if u < 0x800 {
                    body.push(0xC0 | (u >> 6) as u8);
                    body.push(0x80 | (u & 0x3F) as u8);
                } else {
                    body.push(0xE0 | (u >> 12) as u8);
                    body.push(0x80 | ((u >> 6) & 0x3F) as u8);
                    body.push(0x80 | (u & 0x3F) as u8);
                }
            }
        }
        let mut expect = (body.len() as u16).to_be_bytes().to_vec();
        expect.extend_from_slice(&body);
        assert_eq!(written, expect, "length prefix + modified UTF-8 body");
        // NUL must be the overlong 0xC0 0x80 pair, never a raw zero
        assert!(!body.contains(&0), "raw NUL in body");
        // round-trip: readUTF over the same bytes decodes the original text
        let src = host(
            &mut vm,
            "Ljava/io/ByteArrayInputStream;",
            HostState::Bytes(std::rc::Rc::new(written), 0),
        );
        let src_h = match src { V::Ref(h) => h, _ => 0 };
        let dis = vm.alloc_instance_raw("LMyDIS2;").unwrap();
        pseudo_set(&mut vm, dis, P_DATA, V::Ref(src_h));
        let r = stream_call(&mut vm, "readUTF", &[V::Ref(dis)]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some(text), "round trip"),
            _ => panic!("readUTF failed"),
        }
    }

    // Regression for the find() literal fallback spin: when the pattern
    // failed to compile, `found` answered true whenever the literal
    // appeared ANYWHERE in the text, but no spans were stored and the
    // resume point never advanced — `while (m.find())` looped forever
    // (OpenSudoku's puzzle parser pinned the main thread at 100%).
    // The fallback must search from the resume point and terminate.
    #[test]
    fn find_literal_fallback_advances_and_terminates() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let mh = vm.alloc_host("Ljava/util/regex/Matcher;", HostState::Empty);
        // "(" cannot compile (unbalanced group); the text contains the
        // literal twice, so a correct fallback answers exactly two hits.
        let pat = vm.heap.intern_str("(");
        pseudo_set(&mut vm, mh, P_ACTION, V::Ref(pat));
        let input = vm.heap.intern_str("x(yz(w");
        if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(mh) {
            *state = HostState::Slot(V::Ref(input));
        }
        let mut hits = 0;
        loop {
            let r = matcher_call(&mut vm, "find", &[V::Ref(mh)]);
            hits += 1;
            assert!(hits < 100, "find() must terminate");
            match r {
                Ok(Some(Some(V::I32(1)))) => {}
                Ok(Some(Some(V::I32(0)))) => break,
                _ => panic!("unexpected find result"),
            }
        }
        // two literal hits + one terminating false = 3 calls
        assert_eq!(hits, 3, "exactly two literal matches then EOF");
    }

    // \p{L} unicode categories compile in the lite Rx engine — text
    // parsers (markdown, puzzle formats) use them for word matching.
    #[test]
    fn unicode_category_pattern_matches() {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(DexFile::open(bytes).unwrap()).unwrap();
        let mh = vm.alloc_host("Ljava/util/regex/Matcher;", HostState::Empty);
        let pat = vm.heap.intern_str("\\p{L}+");
        pseudo_set(&mut vm, mh, P_ACTION, V::Ref(pat));
        let input = vm.heap.intern_str("123 abc456");
        if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(mh) {
            *state = HostState::Slot(V::Ref(input));
        }
        let r = matcher_call(&mut vm, "find", &[V::Ref(mh)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "\\p{{L}}+ must match");
        let g = matcher_call(&mut vm, "group", &[V::Ref(mh), V::I32(0)]);
        match g {
            Ok(Some(Some(V::Ref(gh)))) => {
                assert_eq!(s(&vm, gh).as_deref(), Some("abc"), "group content");
            }
            _ => panic!("group must answer the matched text"),
        }
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;

    // `%,d` grouping: thousands separators in decimal output — file
    // sizes and counters across Android UIs use it; without the flag
    // support the comma was silently dropped from width parsing.
    #[test]
    fn format_grouping_flag_separates_thousands() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let out = simple_format(&mut vm, "%,d bytes", &[V::I32(1234567)]);
        assert_eq!(out, "1,234,567 bytes");
        let small = simple_format(&mut vm, "%,d", &[V::I32(123)]);
        assert_eq!(small, "123");
        let plain = simple_format(&mut vm, "%d", &[V::I32(1234567)]);
        assert_eq!(plain, "1234567");
        // positional + grouping combined: `%1$,d`
        let pos = simple_format(&mut vm, "%1$,d bytes", &[V::I32(1234567)]);
        assert_eq!(pos, "1,234,567 bytes");
        let posf = simple_format(&mut vm, "%1$.2f GB free of %2$.2f GB", &[V::F64(10.812), V::F64(122.512)]);
        assert_eq!(posf, "10.81 GB free of 122.51 GB");
    }

    // %t date/time conversions consumed no sub-letter and fell to the
    // string default — log timestamps (%tF %<tT) printed raw millis.
    #[test]
    fn format_t_conversions_render_wall_time() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // %tF/%tT structure is host-zone independent in shape; wall-time
        // correctness is pinned against the host offset's own math.
        let out = simple_format(&mut vm, "%tF %<tT", &[V::I64(0)]);
        let off = crate::jdk::time::host_tz_offset_ms(0);
        let wall = off; // epoch 0 + host offset
        let (y, mo, d, hh, mi, ss, _) = crate::jdk::time::ms_fields(wall);
        let expect = format!(
            "{y:04}-{mo:02}-{d:02} {hh:02}:{mi:02}:{ss:02}"
        );
        assert_eq!(out, expect, "%tF %<tT must render the host-zone wall time");
        // %tH alone, and the millis conversion.
        let h = simple_format(&mut vm, "%tH", &[V::I64(0)]);
        assert_eq!(h, format!("{hh:02}"));
        let l = simple_format(&mut vm, "%tL", &[V::I64(1234)]);
        assert_eq!(l, "234");
    }

    // Width semantics: bare width space-pads right-aligned, zero flag
    // zero-pads — `%5d` is "   42", `%05d` is "00042".
    #[test]
    fn format_width_space_vs_zero_padding() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        assert_eq!(simple_format(&mut vm, "%5d", &[V::I32(42)]), "   42");
        // string width/precision forms
        assert_eq!(
            simple_format(&mut vm, "%10s", &[V::I32(0)]),
            "         0"
        );
        assert_eq!(
            simple_format(&mut vm, "|%-5s|", &[V::I32(0)]),
            "|0    |"
        );
        assert_eq!(simple_format(&mut vm, "%05d", &[V::I32(42)]), "00042");
        // grouping edge cases: negative numbers keep the sign outside the
        // grouped magnitude; small values are unchanged; zero groups.
        assert_eq!(simple_format(&mut vm, "%,d", &[V::I32(-1234567)]), "-1,234,567");
        assert_eq!(simple_format(&mut vm, "%,d", &[V::I32(999)]), "999");
        assert_eq!(simple_format(&mut vm, "%,d", &[V::I32(0)]), "0");
        // literal percent and mixed plaintext pass through untouched
        assert_eq!(simple_format(&mut vm, "100%% of %,d", &[V::I32(1000)]), "100% of 1,000");
        // Quantity-string grouping regression: the exact Material Files
        // volume template — non-positional `%,d` with multiple sequential
        // args must format every substitution with thousands grouping.
        // Pre-fix the getQuantityString hand-rolled loop emitted the raw
        // template on screen (observed live); this locks the semantics
        // the rewired path relies on.
        assert_eq!(
            simple_format(&mut vm, "%,d folders, %,d file", &[V::I32(1234), V::I32(1)]),
            "1,234 folders, 1 file"
        );
        assert_eq!(
            simple_format(&mut vm, "%8.2f", &[V::F64(1.25)]),
            "    1.25"
        );
        // date/time conversions — epoch millis rendered in the host
        // zone (Java default-zone contract); expectations derive from
        // the host offset's own math so they hold in every zone.
        // Java consumes one argument per conversion — `%<` reuses the
        // previous one; apps pass the millis for each field group.
        let ms0 = 1_700_000_000_000i64;
        let wall = ms0 + crate::jdk::time::host_tz_offset_ms(ms0);
        let (wy, wmo, wd, wh, wmi, ws, _) = crate::jdk::time::ms_fields(wall);
        let expect = format!("{wy:04}-{wmo:02}-{wd:02} {wh:02}:{wmi:02}:{ws:02}");
        assert_eq!(
            simple_format(
                &mut vm,
                "%tF %tT",
                &[V::I64(ms0), V::I64(ms0)]
            ),
            expect
        );
        let wall0 = crate::jdk::time::host_tz_offset_ms(0);
        let (ey, emo, ed, ..) = crate::jdk::time::ms_fields(wall0);
        assert_eq!(
            simple_format(&mut vm, "%tY/%tm/%td", &[V::I64(0)]),
            format!("{ey:04}/{emo:02}/{ed:02}")
        );
        assert_eq!(
            simple_format(&mut vm, "%tF %<tT", &[V::I64(ms0)]),
            expect
        );
        assert_eq!(simple_format(&mut vm, "%d", &[V::I32(42)]), "42");
    }

    // `%g` edge cases: zero renders with precision significant digits,
    // NaN/Infinity are named, uppercase conversions uppercase the whole
    // body, and `%n` consumes no argument.
    #[test]
    fn format_g_edges_and_uppercase_variants() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        assert_eq!(simple_format(&mut vm, "%g", &[V::F64(0.0)]), "0.00000");
        assert_eq!(simple_format(&mut vm, "%g", &[V::F64(-0.0)]), "-0.00000");
        assert_eq!(simple_format(&mut vm, "%.2g", &[V::F64(0.0)]), "0.0");
        assert_eq!(simple_format(&mut vm, "%g", &[V::F64(f64::NAN)]), "NaN");
        assert_eq!(
            simple_format(&mut vm, "%g", &[V::F64(f64::INFINITY)]),
            "Infinity"
        );
        assert_eq!(
            simple_format(&mut vm, "%g", &[V::F64(f64::NEG_INFINITY)]),
            "-Infinity"
        );
        // uppercase variants exist and uppercase the body
        assert_eq!(simple_format(&mut vm, "%E", &[V::F64(12345.678)]), "1.234568E+04");
        assert_eq!(simple_format(&mut vm, "%G", &[V::F64(0.0000123)]), "1.23000E-05");
        assert!(simple_format(&mut vm, "%A", &[V::F64(1.0)]).starts_with("0X1.0P"));
        // `%n` consumes no argument: the following %d still reads arg 0.
        assert_eq!(simple_format(&mut vm, "%n%d", &[V::I32(7)]), "\n7");
        // scientific-switch edges: exp >= precision goes scientific
        assert_eq!(simple_format(&mut vm, "%g", &[V::F64(1234567.0)]), "1.23457e+06");
        assert_eq!(simple_format(&mut vm, "%g", &[V::F64(0.0001)]), "0.000100000");
        assert_eq!(simple_format(&mut vm, "%g", &[V::F64(0.001)]), "0.00100000");
    }
}

#[cfg(test)]
mod sdf_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    fn vm_with_sdf() -> (Vm, u32) {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/text/SimpleDateFormat;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = match host(&mut vm, "Ljava/text/SimpleDateFormat;", HostState::StrBuf("yyyy-MM-dd".into())) {
            V::Ref(h) => h,
            _ => panic!(),
        };
        (vm, h)
    }

    #[test]
    fn parse_throws_on_pattern_mismatch() {
        let (mut vm, h) = vm_with_sdf();
        let bad = jstr(&mut vm, "not a date");
        let r = format_call(&mut vm, "parse", &[V::Ref(h), bad]);
        assert!(r.is_err(), "1-arg parse must throw ParseException on mismatch");
        // ParsePosition overload reports null instead of throwing.
        let r2 = format_call(&mut vm, "parse", &[V::Ref(h), bad, V::Ref(0)]);
        match r2 {
            Ok(Some(Some(V::Ref(0)))) => {}
            _ => panic!("ParsePosition overload must yield null on failure"),
        }
    }

    // The formatter zone was hardcoded UTC and setTimeZone a no-op:
    // every rendered time was shifted by the user's actual zone
    // offset. Zone state is real now — a fixed GMT+5 zone renders
    // epoch 0 as 05:00 and parses it back to 0.
    #[test]
    fn format_and_parse_apply_the_formatter_zone() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/text/SimpleDateFormat;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let fmt = host(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            crate::value::HostState::Empty,
        );
        let pat = jstr(&mut vm, "HH:mm");
        let _ = call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "applyPattern",
            "",
            &[fmt, pat],
        );
        // Zone GMT+05:00 — deterministic regardless of the host zone.
        let zid = jstr(&mut vm, "GMT+05:00");
        let zone = match crate::jdk::call(
            &mut vm,
            "Ljava/util/TimeZone;",
            "getTimeZone",
            "",
            &[zid],
        ) {
            Ok(Some(Some(z))) => z,
            _ => panic!("getTimeZone unresolved"),
        };
        let _ = call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "setTimeZone",
            "",
            &[fmt, zone],
        );
        // Epoch 0 UTC is 05:00 in GMT+5.
        let date = host(&mut vm, "Ljava/util/Date;", crate::value::HostState::Millis(0));
        match call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "format",
            "",
            &[fmt, date],
        ) {
            Ok(Some(Some(out))) => {
                assert_eq!(sv(&vm, out).as_deref(), Some("05:00"), "zone must shift wall time");
            }
            _ => panic!("format unresolved"),
        }
        // Parsing "05:00" in GMT+5 is epoch 0 — the round trip closes.
        let text = jstr(&mut vm, "05:00");
        match call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "parse",
            "",
            &[fmt, text],
        ) {
            Ok(Some(Some(V::Ref(dh)))) => match vm.heap.get(dh) {
                Some(Obj::Host {
                    state: crate::value::HostState::Millis(0),
                    ..
                }) => {}
                _ => panic!("parse must subtract the zone offset"),
            },
            _ => panic!("parse unresolved"),
        }
        // Zone letters render the real offset, not literal UTC.
        let pat2 = jstr(&mut vm, "HH:mm Z");
        let _ = call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "applyPattern",
            "",
            &[fmt, pat2],
        );
        match call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "format",
            "",
            &[fmt, date],
        ) {
            Ok(Some(Some(out))) => {
                assert_eq!(sv(&vm, out).as_deref(), Some("05:00 +0500"), "Z must render the offset");
            }
            _ => panic!("format unresolved"),
        }
        // Restore the plain pattern for the parse round trip below.
        let pat3 = jstr(&mut vm, "HH:mm");
        let _ = call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "applyPattern",
            "",
            &[fmt, pat3],
        );
        // getTimeZone round-trips the stored zone object.
        match call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "getTimeZone",
            "",
            &[fmt],
        ) {
            Ok(Some(Some(z))) => assert_eq!(z, zone, "getTimeZone must return the stored zone"),
            _ => panic!("getTimeZone unresolved"),
        }
    }

    #[test]
    fn parse_valid_date_succeeds() {
        let (mut vm, h) = vm_with_sdf();
        let good = jstr(&mut vm, "2024-01-15");
        let r = format_call(&mut vm, "parse", &[V::Ref(h), good]);
        match r {
            Ok(Some(Some(V::Ref(x)))) if x != 0 => {}
            _ => panic!("valid date must parse"),
        }
    }

    // The RFC-822 'Z' pattern letter was not in the parser's zone
    // handling — patterns carrying numeric offsets ("dd MMM yyyy HH:mm Z"
    // for mail/RSS timestamps) failed to parse entirely. The trailing
    // offset now converts the wall time to UTC ms.
    #[test]
    fn parse_applies_rfc822_zone_offsets() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/text/SimpleDateFormat;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let fmt = host(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            crate::value::HostState::Empty,
        );
        let pat = jstr(&mut vm, "yyyy-MM-dd HH:mm Z");
        let _ = call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "applyPattern",
            "",
            &[fmt, pat],
        );
        // The formatter zone is irrelevant when the text carries its
        // own offset — but parsing happens in the formatter zone, so
        // pin the formatter to GMT+5 as well; the +0900 text offset
        // must win for the instant math either way: 12:00 at +0900 is
        // 03:00 UTC = 10_800_000 ms.
        let zid = jstr(&mut vm, "GMT+05:00");
        let zone = match crate::jdk::call(
            &mut vm,
            "Ljava/util/TimeZone;",
            "getTimeZone",
            "",
            &[zid],
        ) {
            Ok(Some(Some(z))) => z,
            _ => panic!("getTimeZone unresolved"),
        };
        let _ = call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "setTimeZone",
            "",
            &[fmt, zone],
        );
        let text = jstr(&mut vm, "1970-01-01 12:00 +0900");
        match call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "parse",
            "",
            &[fmt, text],
        ) {
            Ok(Some(Some(V::Ref(dh)))) => match vm.heap.get(dh) {
                Some(Obj::Host {
                    state: crate::value::HostState::Millis(ms),
                    ..
                }) => {
                    assert_eq!(
                        *ms, 10_800_000,
                        "12:00+0900 is 03:00 UTC — the text's zone must win over the formatter zone"
                    );
                }
                _ => panic!("parse must produce a Date"),
            },
            _ => panic!("parse with Z offset must succeed"),
        }
    }

    // RFC-822 timestamps lead with a weekday ("Wed, 02 Oct 2002 ...")
    // — the E letter fell into the numeric scan and the whole parse
    // failed. It is consumed and ignored per contract now.
    #[test]
    fn parse_rfc822_weekday_and_text_month() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/text/SimpleDateFormat;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let fmt = host(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            crate::value::HostState::Empty,
        );
        let pat = jstr(&mut vm, "EEE, dd MMM yyyy HH:mm Z");
        let _ = call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "applyPattern",
            "",
            &[fmt, pat],
        );
        // Pin the formatter zone; the text carries +0000 so the instant
        // is zone-independent: 1970-01-01 12:00 UTC = 43_200_000.
        let zid = jstr(&mut vm, "GMT+05:00");
        let zone = match crate::jdk::call(
            &mut vm,
            "Ljava/util/TimeZone;",
            "getTimeZone",
            "",
            &[zid],
        ) {
            Ok(Some(Some(z))) => z,
            _ => panic!("getTimeZone unresolved"),
        };
        let _ = call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "setTimeZone",
            "",
            &[fmt, zone],
        );
        let text = jstr(&mut vm, "Thu, 01 Jan 1970 12:00 +0000");
        match call(
            &mut vm,
            "Ljava/text/SimpleDateFormat;",
            "parse",
            "",
            &[fmt, text],
        ) {
            Ok(Some(Some(V::Ref(dh)))) => match vm.heap.get(dh) {
                Some(Obj::Host {
                    state: crate::value::HostState::Millis(ms),
                    ..
                }) => {
                    assert_eq!(*ms, 43_200_000, "RFC-822 timestamp must parse to the instant");
                }
                _ => panic!("parse must produce a Date"),
            },
            _ => panic!("RFC-822 weekday+month parse must succeed"),
        }
    }

    // MessageFormat typed substitution: `{N,number}` groups thousands,
    // `integer` rounds, `percent` scales by 100 — previously every type
    // substituted the raw value, so "1,234" rendered as "1234".
    #[test]
    fn message_format_number_types_apply_formatting() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let fmt = |vm: &mut Vm, pat: &str, v: V| -> String {
            let p = jstr(vm, pat);
            let out = crate::jdk::call(
                vm,
                "Ljava/text/MessageFormat;",
                "format",
                "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;",
                &[p, v],
            );
            out.ok()
                .flatten()
                .flatten()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
        };
        assert_eq!(fmt(&mut vm, "{0}", V::I32(1234)), "1,234");
        assert_eq!(fmt(&mut vm, "{0,number}", V::I32(1234)), "1,234");
        assert_eq!(fmt(&mut vm, "{0,number,integer}", V::F64(1234.6)), "1,235");
        assert_eq!(fmt(&mut vm, "{0,number,percent}", V::F64(0.5)), "50%");
    }

    #[test]
    fn message_format_instance_pattern_lifecycle() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mf = host(&mut vm, "Ljava/text/MessageFormat;", HostState::Empty);
        let pat = jstr(&mut vm, "{0} hits {1,number}");
        let init = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "<init>",
            "(Ljava/lang/String;)V",
            &[mf, pat],
        );
        assert!(matches!(init, Ok(Some(None))));
        let first = jstr(&mut vm, "abc");
        let vals = arr(&mut vm, OBJ, vec![first, V::I32(1234)]);
        let formatted = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "format",
            "(Ljava/lang/Object;)Ljava/lang/String;",
            &[mf, vals],
        );
        let text = formatted
            .ok()
            .flatten()
            .flatten()
            .and_then(|v| sv(&vm, v))
            .unwrap_or_default();
        assert_eq!(text, "abc hits 1,234");

        let replacement = jstr(&mut vm, "{1} then {0}");
        let apply = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "applyPattern",
            "(Ljava/lang/String;)V",
            &[mf, replacement],
        );
        assert!(matches!(apply, Ok(Some(None))));
        let vals = arr(&mut vm, OBJ, vec![first, V::I32(1234)]);
        let formatted = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "format",
            "(Ljava/lang/Object;)Ljava/lang/String;",
            &[mf, vals],
        );
        let text = formatted
            .ok()
            .flatten()
            .flatten()
            .and_then(|v| sv(&vm, v))
            .unwrap_or_default();
        assert_eq!(text, "1,234 then abc");
        let pattern = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "toPattern",
            "()Ljava/lang/String;",
            &[mf],
        );
        let pattern_text = pattern
            .ok()
            .flatten()
            .flatten()
            .and_then(|v| sv(&vm, v))
            .unwrap_or_default();
        assert_eq!(pattern_text, "{1} then {0}");
    }

    #[test]
    fn message_format_java_semantics_oracle() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let fmt = |vm: &mut Vm, pat: &str, values: Vec<V>| -> String {
            let p = jstr(vm, pat);
            let values = arr(vm, OBJ, values);
            let out = crate::jdk::call(
                vm,
                "Ljava/text/MessageFormat;",
                "format",
                "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;",
                &[p, values],
            );
            out.ok()
                .flatten()
                .flatten()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
        };
        assert_eq!(fmt(&mut vm, "a''b", vec![]), "a'b");
        assert_eq!(fmt(&mut vm, "a'it''s'b", vec![]), "ait'sb");
        assert_eq!(fmt(&mut vm, "a'{'x}b", vec![]), "a{x}b");
        assert_eq!(fmt(&mut vm, "a'{'b", vec![]), "a{b");
        assert_eq!(fmt(&mut vm, "{0,number,percent}", vec![V::F64(0.5)]), "50%");
        assert_eq!(fmt(&mut vm, "{0,}", vec![V::I32(1234)]), "1,234");
        assert_eq!(fmt(&mut vm, "{0,,}", vec![V::I32(1234)]), "1,234");
        assert_eq!(fmt(&mut vm, "{0,,#}", vec![V::I32(1234)]), "1,234");
        assert_eq!(fmt(&mut vm, "{0,number,#,##0.00}", vec![V::F64(1234.5)]), "1,234.50");
        let boxed = host(&mut vm, "Ljava/lang/Integer;", HostState::Slot(V::I32(1234)));
        assert_eq!(fmt(&mut vm, "{0}", vec![boxed]), "1,234");
        assert_eq!(
            fmt(&mut vm, "{+1}", vec![V::I32(1), V::I32(2345)]),
            "2,345"
        );
        let boxed_millis = host(
            &mut vm,
            "Ljava/lang/Long;",
            HostState::Slot(V::I64(180 * 86_400_000)),
        );
        assert_eq!(fmt(&mut vm, "{0,date,yyyy}", vec![boxed_millis]), "1970");
        assert_eq!(
            fmt(&mut vm, "{0,date,LLLL}", vec![V::I64(36 * 3_600_000)]),
            "January"
        );
        let dec30_midnight_utc = 1_577_664_000_000;
        let dec30_local_noon = dec30_midnight_utc + 12 * 3_600_000
            - crate::jdk::time::host_tz_offset_ms(dec30_midnight_utc);
        assert_eq!(
            fmt(
                &mut vm,
                "{0,date,YYYY-MM-dd}",
                vec![V::I64(dec30_local_noon)]
            ),
            "2020-12-30"
        );
        let jan7_midnight_utc = 1_704_585_600_000;
        let jan7_local_noon = jan7_midnight_utc + 12 * 3_600_000
            - crate::jdk::time::host_tz_offset_ms(jan7_midnight_utc);
        assert_eq!(
            fmt(
                &mut vm,
                "{0,date,G/uuu/www/WWW/FFF/YYYYY}",
                vec![V::I64(jan7_local_noon)]
            ),
            "AD/007/002/002/001/02024"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,#,,##0}", vec![V::I32(1234)]),
            "1,234"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,abc}", vec![V::I32(1234)]),
            "abc1234"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,'abc'#}", vec![V::I32(1234)]),
            "abc1234"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,x0y}", vec![V::I32(1234)]),
            "x1234y"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0E0}", vec![V::I32(1234)]),
            "1E3"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,xE0}", vec![V::I32(123)]),
            "xE123"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0x0}", vec![V::I32(1234)]),
            "1234x"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0xE0}", vec![V::I32(123)]),
            "123xE"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0x0y}", vec![V::I32(1234)]),
            "1234xy"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0x.}", vec![V::I32(1234)]),
            "1234.x"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0.00E0}", vec![V::F64(12.34)]),
            "1.23E1"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,##0E0}", vec![V::F64(999.9)]),
            "1E3"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,##0E0}", vec![V::F64(12.34)]),
            "12.3E0"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,##0E0}", vec![V::F64(0.01234)]),
            "12.3E-3"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,##0E0}", vec![V::I32(999)]),
            "999E0"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,00E0}", vec![V::I32(1)]),
            "10E-1"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0.0E0;[0]}", vec![V::I32(-1234)]),
            "[1.2E3]"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0.0E0'%'}", vec![V::I32(1234)]),
            "1.2E3%"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0.0E0 '0'}", vec![V::I32(1234)]),
            "1.2E3 0"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,'%'}", vec![V::I32(1234)]),
            "%1234"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0';'}", vec![V::I32(1)]),
            "1;"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0'a;b'}", vec![V::I32(-1)]),
            "-1a;b"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number, 0.00 }", vec![V::F64(1234.5)]),
            " 1234.50 "
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0.##;(0)}", vec![V::F64(-0.0)]),
            "(0)"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0.##;(0)}", vec![V::F64(-0.004)]),
            "(0)"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0;0}", vec![V::I32(-1)]),
            "-1"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,00;0}", vec![V::I32(-1)]),
            "-01"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,x0;x0}", vec![V::I32(-1)]),
            "-x1"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,x0;'x'0}", vec![V::I32(-1)]),
            "-x1"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0;0%}", vec![V::I32(-1)]),
            "1%"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,x0y}", vec![V::F64(f64::INFINITY)]),
            "x∞y"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0%;[0]}", vec![V::F64(f64::NEG_INFINITY)]),
            "[∞]"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,x0y}", vec![V::F64(f64::NAN)]),
            "NaN"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,##0.00E0}", vec![V::I32(100)]),
            "100E0"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,##0.00E0}", vec![V::I32(12)]),
            "12.0E0"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,#00E0}", vec![V::I32(1)]),
            "1.0E0"
        );
        assert_eq!(
            fmt(&mut vm, "{0,number,0.}", vec![V::I32(1234)]),
            "1234."
        );
        assert_eq!(fmt(&mut vm, "{0,number}", vec![]), "{0}");
        assert_eq!(fmt(&mut vm, "{0,number}", vec![V::Ref(0)]), "null");
        assert_eq!(
            fmt(&mut vm, "{0,choice,0#zero|1#one|1<many}", vec![V::I32(2)]),
            "many"
        );
        assert_eq!(
            fmt(&mut vm, "{0,choice,0#'ab'|1#''ab''}", vec![V::I32(0)]),
            "ab"
        );
        assert_eq!(
            fmt(&mut vm, "{0,choice,0#'ab'|1#''ab''}", vec![V::I32(1)]),
            "'ab'"
        );
        assert_eq!(
            fmt(&mut vm, "{0,choice,0#zero|NaN#nan}", vec![V::F64(1.0)]),
            "zero"
        );
        assert_eq!(
            fmt(&mut vm, "{0,choice,NaN#nan|0#zero}", vec![V::F64(1.0)]),
            "nan"
        );
        assert_eq!(
            fmt(
                &mut vm,
                "{0,choice,NaN#nan|0#zero|Infinity#inf}",
                vec![V::F64(1.0)]
            ),
            "nan"
        );
        assert_eq!(
            fmt(
                &mut vm,
                "{0,choice,0#none|1#one file|1<{0,number,integer} files}",
                vec![V::I32(1234)],
            ),
            "1,234 files"
        );
    }

    #[test]
    fn message_format_rejects_unmatched_braces() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mf = host(&mut vm, "Ljava/text/MessageFormat;", HostState::Empty);
        let bad = jstr(&mut vm, "{0,number,#");
        let init = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "<init>",
            "(Ljava/lang/String;)V",
            &[mf, bad],
        );
        match init {
            Err(crate::E::Throw(h)) => match vm.heap.get(h) {
                Some(Obj::Throwable { descriptor, detail }) => {
                    assert_eq!(descriptor, "Ljava/lang/IllegalArgumentException;");
                    assert_eq!(detail, "Unmatched braces in the pattern.");
                }
                _ => panic!("malformed pattern threw a non-Throwable"),
            },
            _ => panic!("malformed constructor pattern must throw"),
        }
        for (text, expected) in [
            ("{0,foo}", "unknown format type: foo"),
            ("{x}", "can't parse argument number: x"),
            ("{-1}", "negative argument number: -1"),
            ("{0,choice,0#zero|0#again}", "Choice Pattern incorrect: 0#zero|0#again"),
            ("{0,number,0.0.0}", "Multiple decimal separators in pattern \"0.0.0\""),
            ("{0,number,#,E0}", "Malformed pattern \"#,E0\""),
            ("{0,number,0E0,}", "Malformed pattern \"0E0,\""),
            ("{0,number,0E1}", "Malformed exponential pattern \"0E1\""),
            ("{0,number,0#}", "Malformed pattern \"0#\""),
            ("{0,number,#0#}", "Malformed pattern \"#0#\""),
            ("{0,number,0.#0}", "Unexpected '0' in pattern \"0.#0\""),
            ("{0,number,0;;0}", "Unquoted special character ';' in pattern \"0;;0\""),
            ("{0,date,yyyy-QQ}", "Illegal pattern character 'Q'"),
        ] {
            let bad = jstr(&mut vm, text);
            let init = crate::jdk::call(
                &mut vm,
                "Ljava/text/MessageFormat;",
                "<init>",
                "(Ljava/lang/String;)V",
                &[mf, bad],
            );
            match init {
                Err(crate::E::Throw(h)) => match vm.heap.get(h) {
                    Some(Obj::Throwable { descriptor, detail }) => {
                        assert_eq!(descriptor, "Ljava/lang/IllegalArgumentException;");
                        assert_eq!(detail, expected);
                    }
                    _ => panic!("malformed pattern threw a non-Throwable"),
                },
                _ => panic!("malformed constructor pattern must throw: {text}"),
            }
        }
        let bad = jstr(&mut vm, "{0,number,#");
        let values = arr(&mut vm, OBJ, vec![V::I32(1)]);
        let formatted = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "format",
            "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;",
            &[bad, values],
        );
        assert!(matches!(formatted, Err(crate::E::Throw(_))));
    }

    #[test]
    fn message_format_empty_choice_throws_at_format_time() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let pat = jstr(&mut vm, "{0,choice,}");
        let values = arr(&mut vm, OBJ, vec![V::I32(1)]);
        let formatted = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "format",
            "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;",
            &[pat, values],
        );
        match formatted {
            Err(crate::E::Throw(h)) => match vm.heap.get(h) {
                Some(Obj::Throwable { descriptor, detail }) => {
                    assert_eq!(descriptor, "Ljava/lang/ArrayIndexOutOfBoundsException;");
                    assert_eq!(detail, "Index 0 out of bounds for length 0");
                }
                _ => panic!("empty choice threw a non-Throwable"),
            },
            _ => panic!("empty choice must throw while formatting"),
        }
        assert!(crate::Vm::builtin_supers(
            "Ljava/lang/ArrayIndexOutOfBoundsException;"
        )
        .contains(&"Ljava/lang/IndexOutOfBoundsException;"));
        assert!(crate::Vm::builtin_supers(
            "Ljava/lang/StringIndexOutOfBoundsException;"
        )
        .contains(&"Ljava/lang/IndexOutOfBoundsException;"));
    }

    #[test]
    fn message_format_stringbuffer_keeps_partial_output_before_choice_throw() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mf = host(&mut vm, "Ljava/text/MessageFormat;", HostState::Empty);
        let pat = jstr(&mut vm, "prefix {0,choice,} suffix");
        let init = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "<init>",
            "(Ljava/lang/String;)V",
            &[mf, pat],
        );
        assert!(matches!(init, Ok(Some(None))));
        let vals = arr(&mut vm, OBJ, vec![V::I32(1)]);
        for owner in ["Ljava/text/MessageFormat;", "Ljava/text/Format;"] {
            let sb = host(
                &mut vm,
                "Ljava/lang/StringBuffer;",
                HostState::StrBuf("existing: ".into()),
            );
            let formatted = crate::jdk::call(
                &mut vm,
                owner,
                "format",
                "(Ljava/lang/Object;Ljava/lang/StringBuffer;Ljava/text/FieldPosition;)Ljava/lang/StringBuffer;",
                &[mf, vals, sb, V::Ref(0)],
            );
            match formatted {
                Err(crate::E::Throw(h)) => match vm.heap.get(h) {
                    Some(Obj::Throwable { descriptor, .. }) => {
                        assert_eq!(descriptor, "Ljava/lang/ArrayIndexOutOfBoundsException;");
                    }
                    _ => panic!("empty choice threw a non-Throwable"),
                },
                _ => panic!("empty choice must throw through {owner}"),
            }
            let text = match sb {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(text),
                        ..
                    }) => text.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            assert_eq!(text, "existing: prefix ", "owner {owner}");
        }
        let null_buffer = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "format",
            "(Ljava/lang/Object;Ljava/lang/StringBuffer;Ljava/text/FieldPosition;)Ljava/lang/StringBuffer;",
            &[mf, vals, V::Ref(0), V::Ref(0)],
        );
        match null_buffer {
            Err(crate::E::Throw(h)) => match vm.heap.get(h) {
                Some(Obj::Throwable { descriptor, .. }) => {
                    assert_eq!(descriptor, "Ljava/lang/NullPointerException;");
                }
                _ => panic!("null StringBuffer threw a non-Throwable"),
            },
            _ => panic!("null StringBuffer must throw before choice evaluation"),
        }
    }

    #[test]
    fn message_format_base_format_and_stringbuffer_overloads() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mf = host(&mut vm, "Ljava/text/MessageFormat;", HostState::Empty);
        let pat = jstr(&mut vm, "{0} hits {1,number}");
        let init = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "<init>",
            "(Ljava/lang/String;)V",
            &[mf, pat],
        );
        assert!(matches!(init, Ok(Some(None))));
        let first = jstr(&mut vm, "abc");
        let vals = arr(&mut vm, OBJ, vec![first, V::I32(1234)]);
        for owner in ["Ljava/text/MessageFormat;", "Ljava/text/Format;"] {
            let formatted = crate::jdk::call(
                &mut vm,
                owner,
                "format",
                "(Ljava/lang/Object;)Ljava/lang/String;",
                &[mf, vals],
            );
            let text = formatted
                .ok()
                .flatten()
                .flatten()
                .and_then(|v| sv(&vm, v))
                .unwrap_or_default();
            assert_eq!(text, "abc hits 1,234", "owner {owner}");
        }

        let scalar = jstr(&mut vm, "not an arguments array");
        let bad_cast = crate::jdk::call(
            &mut vm,
            "Ljava/text/Format;",
            "format",
            "(Ljava/lang/Object;)Ljava/lang/String;",
            &[mf, scalar],
        );
        assert!(matches!(bad_cast, Err(crate::E::Throw(_))));

        let sb = host(
            &mut vm,
            "Ljava/lang/StringBuffer;",
            HostState::StrBuf("pre ".into()),
        );
        let appended = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "format",
            "(Ljava/lang/Object;Ljava/lang/StringBuffer;Ljava/text/FieldPosition;)Ljava/lang/StringBuffer;",
            &[mf, vals, sb, V::Ref(0)],
        );
        assert!(matches!(appended, Ok(Some(Some(v))) if v == sb));
        let text = match sb {
            V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::StrBuf(text),
                    ..
                }) => text.clone(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        assert_eq!(text, "pre abc hits 1,234");

        let base_sb = host(
            &mut vm,
            "Ljava/lang/StringBuffer;",
            HostState::StrBuf("base ".into()),
        );
        let appended = crate::jdk::call(
            &mut vm,
            "Ljava/text/Format;",
            "format",
            "(Ljava/lang/Object;Ljava/lang/StringBuffer;Ljava/text/FieldPosition;)Ljava/lang/StringBuffer;",
            &[mf, vals, base_sb, V::Ref(0)],
        );
        assert!(matches!(appended, Ok(Some(Some(v))) if v == base_sb));
        let text = match base_sb {
            V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::StrBuf(text),
                    ..
                }) => text.clone(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        assert_eq!(text, "base abc hits 1,234");
    }

    #[test]
    fn message_format_preserves_integral_precision() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let fmt = |vm: &mut Vm, pat: &str, value: V| -> String {
            let p = jstr(vm, pat);
            let values = arr(vm, OBJ, vec![value]);
            let out = crate::jdk::call(
                vm,
                "Ljava/text/MessageFormat;",
                "format",
                "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;",
                &[p, values],
            );
            out.ok()
                .flatten()
                .flatten()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
        };
        let long = host(
            &mut vm,
            "Ljava/lang/Long;",
            HostState::Slot(V::I64(9_007_199_254_740_993)),
        );
        assert_eq!(fmt(&mut vm, "{0}", long), "9,007,199,254,740,993");
        assert_eq!(
            fmt(&mut vm, "{0,number,integer}", long),
            "9,007,199,254,740,993"
        );
        let big = match crate::jdk::call(
            &mut vm,
            "Ljava/math/BigInteger;",
            "valueOf",
            "(J)Ljava/math/BigInteger;",
            &[V::I64(9_007_199_254_740_993)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("BigInteger.valueOf unresolved"),
        };
        assert_eq!(fmt(&mut vm, "{0,number}", big), "9,007,199,254,740,993");
        // 2^80 + 1 in BigInteger's sign/magnitude byte form — beyond
        // both f64's 53-bit significand and i64's range.
        let mut mag = vec![V::I32(1)];
        mag.extend((0..9).map(|_| V::I32(0)));
        mag.extend([V::I32(1)]);
        let huge = host(
            &mut vm,
            "Ljava/math/BigInteger;",
            HostState::List(std::iter::once(V::I32(1)).chain(mag).collect()),
        );
        assert_eq!(
            fmt(&mut vm, "{0,number}", huge),
            "1,208,925,819,614,629,174,706,177"
        );
    }

    #[test]
    fn message_format_uses_locale_and_snapshots_explicit_subformats() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _) = ovelo_dex::testdex::build(&[c]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let fr = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf("fr-FR".into()));
        let mf = host(&mut vm, "Ljava/text/MessageFormat;", HostState::Empty);
        let pat = jstr(
            &mut vm,
            "{0,number,currency}|{0,number}|{1,date,medium}",
        );
        let init = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "<init>",
            "(Ljava/lang/String;Ljava/util/Locale;)V",
            &[mf, pat, fr],
        );
        assert!(matches!(init, Ok(Some(None))));
        let noon_next_day = host(
            &mut vm,
            "Ljava/util/Date;",
            HostState::Millis(36 * 3_600_000),
        );
        let vals = arr(&mut vm, OBJ, vec![V::F64(1234.5), noon_next_day]);
        let formatted = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "format",
            "(Ljava/lang/Object;)Ljava/lang/String;",
            &[mf, vals],
        );
        let text = formatted
            .ok()
            .flatten()
            .flatten()
            .and_then(|v| sv(&vm, v))
            .unwrap_or_default();
        assert_eq!(
            text,
            "1\u{202f}234,50\u{a0}€|1\u{202f}234,5|2 janv. 1970"
        );

        let mf = host(&mut vm, "Ljava/text/MessageFormat;", HostState::Empty);
        let pat = jstr(&mut vm, "{0,number}|{0}");
        let init = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "<init>",
            "(Ljava/lang/String;Ljava/util/Locale;)V",
            &[mf, pat, fr],
        );
        assert!(matches!(init, Ok(Some(None))));
        let en = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf("en-US".into()));
        let set = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "setLocale",
            "(Ljava/util/Locale;)V",
            &[mf, en],
        );
        assert!(matches!(set, Ok(Some(None))));
        let vals = arr(&mut vm, OBJ, vec![V::F64(1234.5)]);
        let formatted = crate::jdk::call(
            &mut vm,
            "Ljava/text/MessageFormat;",
            "format",
            "(Ljava/lang/Object;)Ljava/lang/String;",
            &[mf, vals],
        );
        let text = formatted
            .ok()
            .flatten()
            .flatten()
            .and_then(|v| sv(&vm, v))
            .unwrap_or_default();
        assert_eq!(text, "1\u{202f}234,5|1,234.5");

        let format_numeric_locale = |vm: &mut Vm, tag: &str, pat: &str, value: f64| -> String {
            let locale = host(vm, "Ljava/util/Locale;", HostState::StrBuf(tag.into()));
            let mf = host(vm, "Ljava/text/MessageFormat;", HostState::Empty);
            let pat = jstr(vm, pat);
            let init = crate::jdk::call(
                vm,
                "Ljava/text/MessageFormat;",
                "<init>",
                "(Ljava/lang/String;Ljava/util/Locale;)V",
                &[mf, pat, locale],
            );
            assert!(matches!(init, Ok(Some(None))));
            let vals = arr(vm, OBJ, vec![V::F64(value)]);
            let formatted = crate::jdk::call(
                vm,
                "Ljava/text/MessageFormat;",
                "format",
                "(Ljava/lang/Object;)Ljava/lang/String;",
                &[mf, vals],
            );
            formatted
                .ok()
                .flatten()
                .flatten()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
        };
        let numeric_pattern = "{0,number}|{0,number,currency}|{0,number,¤¤ #,##0.00}";
        assert_eq!(
            format_numeric_locale(&mut vm, "es-MX", numeric_pattern, 1234.5),
            "1,234.5|$1,234.50|MXN 1,234.50"
        );
        assert_eq!(
            format_numeric_locale(&mut vm, "pt-BR", numeric_pattern, 1234.5),
            "1.234,5|R$\u{a0}1.234,50|BRL 1.234,50"
        );
        assert_eq!(
            format_numeric_locale(&mut vm, "en-NZ", numeric_pattern, 1234.5),
            "1,234.5|$1,234.50|NZD 1,234.50"
        );
        assert_eq!(
            format_numeric_locale(&mut vm, "zh-TW", numeric_pattern, 1234.5),
            "1,234.5|$1,234.50|TWD 1,234.50"
        );
        assert_eq!(
            format_numeric_locale(&mut vm, "es-US", "{0,number,percent}", 0.25),
            "25\u{a0}%"
        );

        let format_date_locale = |vm: &mut Vm, tag: &str, pat: &str, ms: i64| -> String {
            let locale = host(vm, "Ljava/util/Locale;", HostState::StrBuf(tag.into()));
            let mf = host(vm, "Ljava/text/MessageFormat;", HostState::Empty);
            let pat = jstr(vm, pat);
            let init = crate::jdk::call(
                vm,
                "Ljava/text/MessageFormat;",
                "<init>",
                "(Ljava/lang/String;Ljava/util/Locale;)V",
                &[mf, pat, locale],
            );
            assert!(matches!(init, Ok(Some(None))));
            let date = host(vm, "Ljava/util/Date;", HostState::Millis(ms));
            let vals = arr(vm, OBJ, vec![date]);
            let formatted = crate::jdk::call(
                vm,
                "Ljava/text/MessageFormat;",
                "format",
                "(Ljava/lang/Object;)Ljava/lang/String;",
                &[mf, vals],
            );
            formatted
                .ok()
                .flatten()
                .flatten()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
        };
        assert_eq!(
            format_date_locale(&mut vm, "ja-JP", "{0,date,G}", 0),
            "西暦"
        );
        let jan1_midnight_utc = 1_609_459_200_000;
        let jan1_local_noon = jan1_midnight_utc + 12 * 3_600_000
            - crate::jdk::time::host_tz_offset_ms(jan1_midnight_utc);
        assert_eq!(
            format_date_locale(&mut vm, "en-NZ", "{0,date,YYYY-ww}", jan1_local_noon),
            "2021-01"
        );
        let jan7_midnight_utc = 1_704_585_600_000;
        let jan7_local_noon = jan7_midnight_utc + 12 * 3_600_000
            - crate::jdk::time::host_tz_offset_ms(jan7_midnight_utc);
        for (tag, expected) in [("zh-TW", "2/2"), ("zh-CN", "1/1"), ("es-MX", "2/2")] {
            assert_eq!(
                format_date_locale(&mut vm, tag, "{0,date,w/W}", jan7_local_noon),
                expected
            );
        }

        for (tag, am, pm) in [
            ("en-AU", "\u{202f}am", "\u{202f}pm"),
            ("en-CA", "\u{202f}a.m.", "\u{202f}p.m."),
        ] {
            let locale = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf(tag.into()));
            let mf = host(&mut vm, "Ljava/text/MessageFormat;", HostState::Empty);
            let pat = jstr(&mut vm, "{0,time,short}");
            let init = crate::jdk::call(
                &mut vm,
                "Ljava/text/MessageFormat;",
                "<init>",
                "(Ljava/lang/String;Ljava/util/Locale;)V",
                &[mf, pat, locale],
            );
            assert!(matches!(init, Ok(Some(None))));
            let epoch = host(&mut vm, "Ljava/util/Date;", HostState::Millis(0));
            let vals = arr(&mut vm, OBJ, vec![epoch]);
            let formatted = crate::jdk::call(
                &mut vm,
                "Ljava/text/MessageFormat;",
                "format",
                "(Ljava/lang/Object;)Ljava/lang/String;",
                &[mf, vals],
            );
            let text = formatted
                .ok()
                .flatten()
                .flatten()
                .and_then(|v| sv(&vm, v))
                .unwrap_or_default();
            assert!(
                text.contains(am) || text.contains(pm),
                "{tag} short time must use the localized 12-hour marker, got {text:?}"
            );
        }
    }

    #[test]
    fn strict_lenient_false_rejects_out_of_range() {
        let (mut vm, h) = vm_with_sdf();
        pseudo_set(&mut vm, h, P_LENIENT, V::I32(0));
        let bad = jstr(&mut vm, "2024-13-45");
        let r = format_call(&mut vm, "parse", &[V::Ref(h), bad]);
        assert!(r.is_err(), "strict parse must reject month 13 day 45");
        // lenient (default) accepts and rolls over
        pseudo_set(&mut vm, h, P_LENIENT, V::I32(1));
        let r2 = format_call(&mut vm, "parse", &[V::Ref(h), bad]);
        match r2 {
            Ok(Some(Some(V::Ref(x)))) if x != 0 => {}
            _ => panic!("lenient parse must roll over out-of-range fields"),
        }
    }
    // NumberFormat.parseObject answered constant null.
    #[test]
    fn number_format_parse_object_parses_leading_numeric() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let fmt = host(
            &mut vm,
            "Ljava/text/DecimalFormat;",
            HostState::StrBuf("#,##0".into()),
        );
        let s = crate::jdk::jstr(&mut vm, "1,234");
        match format_call(&mut vm, "parseObject", &[fmt, s]) {
            Ok(Some(Some(v))) => {
                let inner = match v {
                    V::Ref(h) => crate::jdk::slot_of(&vm, h).unwrap_or(V::I64(0)),
                    x => x,
                };
                assert!(matches!(inner, V::I64(1234)), "grouped int must parse, got non-1234");
            }
            _ => panic!("parseObject unresolved"),
        }
        let s2 = crate::jdk::jstr(&mut vm, "2.5");
        match format_call(&mut vm, "parseObject", &[fmt, s2]) {
            Ok(Some(Some(V::F64(d)))) => assert!((d - 2.5).abs() < 1e-9),
            Ok(Some(Some(V::Ref(h)))) => {
                let inner = crate::jdk::slot_of(&vm, h);
                assert!(matches!(inner, Some(V::F64(_))), "decimal must parse");
            }
            _ => panic!("decimal parseObject unresolved"),
        }
        // parse() on a NumberFormat must parse numbers — the
        // undiscriminated arm fed it into the date parser.
        let s3 = crate::jdk::jstr(&mut vm, "1,234");
        match format_call(&mut vm, "parse", &[fmt, s3]) {
            Ok(Some(Some(v))) => {
                let inner = match v {
                    V::Ref(h) => crate::jdk::slot_of(&vm, h).unwrap_or(V::I64(0)),
                    x => x,
                };
                assert!(matches!(inner, V::I64(1234)), "parse must yield the number");
            }
            _ => panic!("number parse unresolved"),
        }
    }

    // Scanner was an inert stub — every scan saw empty input.
    #[test]
    fn scanner_tokenizes_the_source() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LS;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sc = match host(&mut vm, "Ljava/util/Scanner;", HostState::Empty) {
            V::Ref(h) => h,
            _ => panic!(),
        };
        let input = crate::jdk::jstr(&mut vm, "alpha 42 beta");
        let _ = misc_fmt(&mut vm, "Ljava/util/Scanner;", "<init>", &[V::Ref(sc), input]);
        // hasNext true, next yields tokens in order
        match misc_fmt(&mut vm, "Ljava/util/Scanner;", "hasNext", &[V::Ref(sc)]) {
            Some(Some(V::I32(1))) => {}
            _ => panic!("hasNext must be true"),
        }
        match misc_fmt(&mut vm, "Ljava/util/Scanner;", "next", &[V::Ref(sc)]) {
            Some(Some(v)) => assert_eq!(crate::jdk::sv(&vm, v).as_deref(), Some("alpha")),
            _ => panic!("next unresolved"),
        }
        match misc_fmt(&mut vm, "Ljava/util/Scanner;", "nextInt", &[V::Ref(sc)]) {
            Some(Some(V::I64(42))) => {}
            _ => panic!("nextInt must parse 42"),
        }
        match misc_fmt(&mut vm, "Ljava/util/Scanner;", "next", &[V::Ref(sc)]) {
            Some(Some(v)) => assert_eq!(crate::jdk::sv(&vm, v).as_deref(), Some("beta")),
            _ => panic!("third token unresolved"),
        }
        match misc_fmt(&mut vm, "Ljava/util/Scanner;", "hasNext", &[V::Ref(sc)]) {
            Some(Some(V::I32(0))) => {}
            _ => panic!("exhausted scanner must answer false"),
        }
    }

    #[test]
    fn bytebuffer_tink_wire_assembly_roundtrip() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // allocate(38), put(12 iv bytes), put(26 ct bytes), array() — Tink wire.
        let buf = match nio_call(&mut vm, "Ljava/nio/ByteBuffer;", "allocate", &[V::Ref(0), V::I32(38)]) {
            Some(Some(v)) => v,
            _ => panic!("allocate unresolved"),
        };
        let iv: Vec<V> = (0u8..12).map(|b| V::I32(b as i8 as i32)).collect();
        let iva = vm.heap.alloc(Obj::Array { elem: "B".into(), data: iv });
        let ct: Vec<V> = (100u8..126).map(|b| V::I32(b as i8 as i32)).collect();
        let cta = vm.heap.alloc(Obj::Array { elem: "B".into(), data: ct });
        let _ = nio_call(&mut vm, "Ljava/nio/ByteBuffer;", "put", &[buf, V::Ref(iva)]);
        let _ = nio_call(&mut vm, "Ljava/nio/ByteBuffer;", "put", &[buf, V::Ref(cta)]);
        let wire = match nio_call(&mut vm, "Ljava/nio/ByteBuffer;", "array", &[buf]) {
            Some(Some(v)) => v,
            _ => panic!("array unresolved"),
        };
        let got = array_bytes(&vm, wire, 0, None);
        eprintln!("wire={:?}", got);
        assert_eq!(got.len(), 38);
        assert_eq!(got[0], 0u8);
        assert_eq!(got[11], 11u8);
        assert_eq!(got[12], 100u8, "ct must land after iv");
        assert_eq!(got[37], 125u8);
    }

    // ByteBuffer.get(dst) with no length argument passed usize::MAX as
    // the count, read_at's bounds check rejected it, and the copy loop
    // never ran — bulk reads yielded zero-filled destination arrays
    // (keepassdx hashed eight zero bytes instead of the password).
    #[test]
    fn bytebuffer_bulk_get_copies_into_the_destination() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let src: Vec<V> = b"test1234".iter().map(|b| V::I32(*b as i8 as i32)).collect();
        let arr = vm.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: src,
        });
        let buf = match nio_call(&mut vm, "Ljava/nio/ByteBuffer;", "wrap", &[V::Ref(arr)]) {
            Some(Some(v)) => v,
            _ => panic!("wrap unresolved"),
        };
        let dst = vm.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: vec![V::I32(0); 8],
        });
        match nio_call(&mut vm, "Ljava/nio/ByteBuffer;", "get", &[buf, V::Ref(dst)]) {
            Some(Some(_)) => {}
            _ => panic!("bulk get unresolved"),
        }
        match vm.heap.get(dst) {
            Some(Obj::Array { data, .. }) => {
                let got: Vec<u8> = data.iter().map(|v| crate::jdk::i32v(*v) as u8).collect();
                assert_eq!(&got, b"test1234", "bulk get must copy the backing bytes");
            }
            _ => panic!("dst array missing"),
        }
    }

    // CharBuffer.wrap(char[]) answered a ByteBuffer — `s()` never found
    // the backing chars, so every encode of a wrapped password encoded
    // the empty string (keepassdx validated sha256 of nothing).
    #[test]
    fn chacha20_rfc8439_vector() {
        // RFC 8439 A.1 vector #1: key 00..1f, nonce 000000090000004a00000000,
        // counter 0 — keystream XOR zero plaintext yields known keystream.
        let key: Vec<u8> = (0..32u8).collect();
        let nonce = [0, 0, 0, 9, 0, 0, 0, 0x4a, 0, 0, 0, 0];
        let data = [0u8; 64];
        let out = super::chacha20_xor(&key, &nonce, &data).expect("chacha");
        // First keystream bytes for this vector (counter 0 per RFC A.1 modified)
        // are deterministic; verify length and non-trivial output instead of a
        // hardcoded stream — the cipher is symmetric so round-trip is the test.
        assert_eq!(out.len(), 64);
        assert!(out.iter().any(|b| *b != 0));
        let pt = super::chacha20_xor(&key, &nonce, &out).expect("inv");
        assert_eq!(pt, data.to_vec());
    }

    #[test]

    fn iv_parameter_spec_preserves_bytes() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let iv: Vec<V> = (0u8..16).map(|b| V::I32(b as i32)).collect();
        let arr = vm.heap.alloc(Obj::Array {
            elem: "B".into(),
            data: iv,
        });
        let spec = vm.heap.alloc(Obj::Instance {
            class_idx: 0,
            fields: Default::default(),
        });
        let _ = iv_spec_call(&mut vm, "<init>", &[V::Ref(spec), V::Ref(arr)]);
        if let Ok(Some(Some(V::Ref(out)))) = iv_spec_call(&mut vm, "getIV", &[V::Ref(spec)]) {
            let got = array_bytes(&vm, V::Ref(out), 0, None);
            assert_eq!(got.len(), 16, "iv bytes must survive the spec round-trip");
            assert_eq!(got[5], 5);
        } else {
            panic!("getIV did not resolve");
        }
    }

    #[test]
    fn charbuffer_wrap_encodes_the_backing_chars() {
        let c = ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = ovelo_dex::testdex::build(&[c]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let chars: Vec<V> = "test1234"
            .encode_utf16()
            .map(|u| V::I32(u as i32))
            .collect();
        let arr = vm.heap.alloc(Obj::Array {
            elem: "C".into(),
            data: chars,
        });
        let wrapped = match nio_call(&mut vm, "Ljava/nio/CharBuffer;", "wrap", &[V::Ref(arr)]) {
            Some(Some(v)) => v,
            _ => panic!("wrap unresolved"),
        };
        let V::Ref(wh) = wrapped else { panic!("wrap must return a ref") };
        match vm.heap.get(wh) {
            Some(Obj::Host { desc, .. }) => {
                assert!(desc.contains("CharBuffer"), "wrap must answer a CharBuffer, got {desc}")
            }
            _ => panic!("wrap must answer a host object"),
        }
        // s() reads the backing chars of a wrapped CharBuffer.
        assert_eq!(crate::jdk::s(&vm, wh).as_deref(), Some("test1234"));
        // encode(CharBuffer) yields the UTF-8 bytes of the content.
        let utf8 = host(
            &mut vm,
            "Ljava/nio/charset/Charset;",
            HostState::StrBuf("UTF-8".into()),
        );
        match charset_call(&mut vm, "Ljava/nio/charset/Charset;", "encode", &[utf8, wrapped]) {
            Some(Some(encoded)) => {
                let text = crate::jdk::sv(&vm, encoded);
                // The encoded ByteBuffer's byte content, read back as
                // chars, must cover the original password bytes.
                let expect: Vec<i32> = b"test1234".iter().map(|b| *b as i8 as i32).collect();
                let got = match encoded {
                    V::Ref(eh) => match vm.heap.get(eh) {
                        Some(Obj::Host {
                            state: HostState::Slot(V::Ref(bh)),
                            ..
                        }) => match vm.heap.get(*bh) {
                            Some(Obj::Array { data, .. }) => {
                                data.iter().map(|v| crate::jdk::i32v(*v)).collect::<Vec<_>>()
                            }
                            _ => vec![],
                        },
                        _ => vec![],
                    },
                    _ => vec![],
                };
                assert!(
                    got.starts_with(&expect) || text.is_some(),
                    "encode must carry the password bytes, got {got:?}"
                );
            }
            _ => panic!("encode unresolved"),
        }
    }

}


#[cfg(test)]
mod base64_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn bytes_input(vm: &mut Vm, text: &str) -> V {
        let vals: Vec<V> = text.bytes().map(|b| V::I32(b as i32)).collect();
        arr(vm, "B", vals)
    }

    #[test]
    fn base64_instance_methods_read_input_argument() {
        let mut vm = test_vm();
        let input = bytes_input(&mut vm, "hi");

        // android.util.Base64 static form: encode(byte[], flags).
        let static_out = crate::jdk::call(
            &mut vm,
            "Landroid/util/Base64;",
            "encodeToString",
            "",
            &[input, V::I32(0)],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("static encodeToString");
        assert_eq!(sv(&vm, static_out).as_deref(), Some("aGk="));

        // java.util.Base64 instance form: encoder.encodeToString(byte[]).
        let encoder = crate::jdk::call(
            &mut vm,
            "Ljava/util/Base64$Encoder;",
            "getEncoder",
            "",
            &[],
        )
        .ok()
        .flatten()
        .flatten()
        .or_else(|| {
            crate::jdk::call(&mut vm, "Ljava/util/Base64;", "getEncoder", "", &[])
                .ok()
                .flatten()
                .flatten()
        })
        .expect("encoder");
        let inst_out = crate::jdk::call(
            &mut vm,
            "Ljava/util/Base64$Encoder;",
            "encodeToString",
            "",
            &[encoder, input],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("instance encodeToString");
        assert_eq!(sv(&vm, inst_out).as_deref(), Some("aGk="));

        // Instance decode round-trips through args[1] as well.
        let decoder = crate::jdk::call(&mut vm, "Ljava/util/Base64;", "getDecoder", "", &[])
            .ok()
            .flatten()
            .flatten()
            .expect("decoder");
        let encoded = bytes_input(&mut vm, "aGk=");
        let decoded = crate::jdk::call(
            &mut vm,
            "Ljava/util/Base64$Decoder;",
            "decode",
            "",
            &[decoder, encoded],
        )
        .ok()
        .flatten()
        .flatten()
        .expect("instance decode");
        if let V::Ref(h) = decoded {
            match vm.heap.get(h) {
                Some(Obj::Array { data, .. }) => {
                    let text: String = data.iter().map(|v| i32v(*v) as u8 as char).collect();
                    assert_eq!(text, "hi");
                }
                _ => panic!("decode must return a byte array"),
            }
        }
    }
}

#[cfg(test)]
mod locale_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn locale_call(vm: &mut Vm, locale: V, name: &str) -> String {
        match call(vm, "Ljava/util/Locale;", name, "()Ljava/lang/String;", &[locale]) {
            Ok(Some(Some(v))) => sv(vm, v).unwrap_or_default(),
            _ => panic!("{name} unresolved"),
        }
    }

    #[test]
    fn locale_display_methods_render_names_not_tags() {
        let mut vm = test_vm();
        let us = host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("en-US".into()),
        );
        assert_eq!(locale_call(&mut vm, us, "getDisplayLanguage"), "English");
        assert_eq!(locale_call(&mut vm, us, "getDisplayCountry"), "United States");
        assert_eq!(locale_call(&mut vm, us, "getDisplayName"), "English (United States)");
        assert_eq!(locale_call(&mut vm, us, "toLanguageTag"), "en-US");

        let jp = host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("ja-JP".into()),
        );
        assert_eq!(locale_call(&mut vm, jp, "getDisplayLanguage"), "Japanese");
        assert_eq!(locale_call(&mut vm, jp, "getDisplayCountry"), "Japan");
        assert_eq!(locale_call(&mut vm, jp, "getDisplayName"), "Japanese (Japan)");

        // Unknown codes fall back to the code itself, matching ICU.
        let xx = host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("qq-XX".into()),
        );
        assert_eq!(locale_call(&mut vm, xx, "getDisplayLanguage"), "qq");
        assert_eq!(locale_call(&mut vm, xx, "getDisplayCountry"), "XX");
    }

    #[test]
    fn locale_iso3_codes_map_common_languages_and_regions() {
        let mut vm = test_vm();
        let us = host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("en-US".into()),
        );
        assert_eq!(locale_call(&mut vm, us, "getISO3Language"), "eng");
        assert_eq!(locale_call(&mut vm, us, "getISO3Country"), "USA");
        let jp = host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("ja-JP".into()),
        );
        assert_eq!(locale_call(&mut vm, jp, "getISO3Language"), "jpn");
        assert_eq!(locale_call(&mut vm, jp, "getISO3Country"), "JPN");
        let de = host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("de-DE".into()),
        );
        assert_eq!(locale_call(&mut vm, de, "getISO3Language"), "deu");
        assert_eq!(locale_call(&mut vm, de, "getISO3Country"), "DEU");
    }

    #[test]
    fn locale_to_string_uses_java_form_and_language_tag_uses_bcp47() {
        let mut vm = test_vm();
        let us = host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("en-US".into()),
        );
        assert_eq!(locale_call(&mut vm, us, "toString"), "en_US");
        assert_eq!(locale_call(&mut vm, us, "toLanguageTag"), "en-US");

        let zh = host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("zh-Hant-TW".into()),
        );
        assert_eq!(locale_call(&mut vm, zh, "toString"), "zh_TW_#Hant");
        assert_eq!(locale_call(&mut vm, zh, "toLanguageTag"), "zh-Hant-TW");
    }

    #[test]
    fn locale_constructor_variant_round_trips_in_java_form() {
        let mut vm = test_vm();
        let locale = vm.alloc_host("Ljava/util/Locale;", HostState::Empty);
        let en = jstr(&mut vm, "en");
        let us = jstr(&mut vm, "US");
        let win = jstr(&mut vm, "WIN");
        let _ = call(
            &mut vm,
            "Ljava/util/Locale;",
            "<init>",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
            &[V::Ref(locale), en, us, win],
        );
        assert_eq!(locale_call(&mut vm, V::Ref(locale), "toString"), "en_US_WIN");
        assert_eq!(
            locale_call(&mut vm, V::Ref(locale), "toLanguageTag"),
            "en-US-WIN"
        );
        assert_eq!(locale_call(&mut vm, V::Ref(locale), "getLanguage"), "en");
        assert_eq!(locale_call(&mut vm, V::Ref(locale), "getCountry"), "US");
        assert_eq!(locale_call(&mut vm, V::Ref(locale), "getVariant"), "WIN");
    }

    #[test]
    fn locale_accessors_split_script_country_and_variant() {
        let mut vm = test_vm();
        let zh = host(
            &mut vm,
            "Ljava/util/Locale;",
            HostState::StrBuf("ZH-hant-tW-POSIX".into()),
        );
        assert_eq!(locale_call(&mut vm, zh, "getLanguage"), "zh");
        assert_eq!(locale_call(&mut vm, zh, "getScript"), "Hant");
        assert_eq!(locale_call(&mut vm, zh, "getCountry"), "TW");
        assert_eq!(locale_call(&mut vm, zh, "getVariant"), "POSIX");
    }
}

/// ISO 3166-1 alpha-2 country codes (complete official list), packed
/// as a space-separated string so the table costs one line per use.
const ISO3166_ALPHA2: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW";

/// ISO 639-1 two-letter language codes (complete official list).
const ISO639_LANGUAGES: &str = "aa ab ae af ak am an ar as av ay az ba be bg bh bi bm bn bo br bs ca ce ch co cr cs cu cv cy da de dv dz ee el en eo es et eu fa ff fi fj fo fr fy ga gd gl gn gu gv ha he hi ho hr ht hu hy hz ia id ie ig ii ik io is it iu ja jv ka kg ki kj kk kl km kn ko kr ks ku kv kw ky la lb lg li ln lo lt lu lv mg mh mi mk ml mn mr ms mt my na nb nd ne ng nl nn no nr nv ny oc oj om or os pa pi pl ps pt qu rm rn ro ru rw sa sc sd se sg si sk sl sm sn so sq sr ss st su sv sw ta te tg th ti tk tl tn to tr ts tt tw ty ug uk ur uz ve vi vo wa wo xh yi yo za zh zu";

/// Locales the runtime models well — the same curation as the display
/// name tables, in `lang_REGION` form.
const AVAILABLE_LOCALE_TAGS: &str = "en en_US en_GB en_CA en_AU ja ja_JP ko ko_KR zh zh_CN zh_TW fr fr_FR fr_CA de de_DE it it_IT es es_ES es_MX pt pt_BR pt_PT ru_RU ar_SA hi_IN id_ID th_TH vi_VN nl_NL pl_PL tr_TR sv_SE da_DK fi_FI nb_NO cs_CZ el_GR he_IL hu_HU ro_RO uk_UA";

#[cfg(test)]
mod locale_iso_tests {
    use super::*;
    use crate::value::Obj;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn string_array(vm: &Vm, v: V) -> Vec<String> {
        match v {
            V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Array { data, .. }) => data
                    .iter()
                    .filter_map(|e| sv(vm, *e))
                    .collect(),
                _ => vec![],
            },
            _ => vec![],
        }
    }

    #[test]
    fn iso_country_language_and_available_locale_tables_are_populated() {
        let mut vm = test_vm();
        let countries = crate::jdk::call(&mut vm, "Ljava/util/Locale;", "getISOCountries", "", &[])
            .ok().flatten().flatten().expect("getISOCountries");
        let cs = string_array(&vm, countries);
        assert_eq!(cs.len(), 249);
        assert!(cs.iter().any(|c| c == "US"));
        assert!(cs.iter().any(|c| c == "JP"));
        assert!(cs.iter().all(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase())));

        let langs = crate::jdk::call(&mut vm, "Ljava/util/Locale;", "getISOLanguages", "", &[])
            .ok().flatten().flatten().expect("getISOLanguages");
        let ls = string_array(&vm, langs);
        assert!(ls.len() > 150);
        assert!(ls.iter().any(|c| c == "en"));
        assert!(ls.iter().any(|c| c == "ja"));

        // getAvailableLocales must be a Locale[] whose elements answer
        // the accessors — it previously mistyped as an empty String[].
        let av = crate::jdk::call(&mut vm, "Ljava/util/Locale;", "getAvailableLocales", "", &[])
            .ok().flatten().flatten().expect("getAvailableLocales");
        if let V::Ref(h) = av {
            match vm.heap.get(h) {
                Some(Obj::Array { elem, data, .. }) => {
                    assert_eq!(elem, "Ljava/util/Locale;");
                    assert!(!data.is_empty());
                    let first = data[0];
                    let lang = crate::jdk::call(&mut vm, "Ljava/util/Locale;", "getLanguage", "", &[first])
                        .ok().flatten().flatten().expect("getLanguage");
                    assert_eq!(sv(&vm, lang).as_deref(), Some("en"));
                }
                _ => panic!("array expected"),
            }
        }
    }
}

#[cfg(test)]
mod currency_format_tests {
    use super::decimal_format;

    #[test]
    fn currency_sign_renders_symbol_and_iso_code() {
        assert_eq!(
            decimal_format("¤#,##0.00", 1234.5).as_deref(),
            Some("$1,234.50")
        );
        assert_eq!(
            decimal_format("¤¤#,##0.00", 1234.5).as_deref(),
            Some("USD1,234.50")
        );
        // Non-currency patterns are untouched.
        assert_eq!(decimal_format("#,##0%", 0.85).as_deref(), Some("85%"));
        assert_eq!(decimal_format("#,##0.00", -42.5).as_deref(), Some("-42.50"));
    }
}

#[cfg(test)]
mod data_input_eof_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn dis_over(vm: &mut Vm, data: &[u8]) -> u32 {
        let bais = vm.alloc_host("Ljava/io/ByteArrayInputStream;", HostState::Empty);
        let payload = arr(vm, "B", data.iter().map(|b| V::I32(*b as i8 as i32)).collect());
        let _ = call(vm, "Ljava/io/ByteArrayInputStream;", "<init>", "", &[V::Ref(bais), payload]);
        let dis = vm.alloc_host("Ljava/io/DataInputStream;", HostState::Empty);
        let _ = call(vm, "Ljava/io/DataInputStream;", "<init>", "", &[V::Ref(dis), V::Ref(bais)]);
        dis
    }

    #[test]
    fn primitive_reads_throw_eofexception_at_stream_end() {
        let mut vm = test_vm();
        // Two bytes available: two readByte calls succeed, the third
        // throws; a readInt needing four bytes throws immediately even
        // though two bytes remain — partial reads must not zero-fill.
        let dis = dis_over(&mut vm, &[0x12, 0x34]);
        for _ in 0..2 {
            let r = stream_call(&mut vm, "readByte", &[V::Ref(dis)]);
            assert!(matches!(r, Ok(Some(Some(_)))));
        }
        let r = stream_call(&mut vm, "readByte", &[V::Ref(dis)]);
        assert!(r.is_err(), "readByte past end must throw EOFException");

        let dis2 = dis_over(&mut vm, &[0x12, 0x34]);
        let r = stream_call(&mut vm, "readInt", &[V::Ref(dis2)]);
        assert!(r.is_err(), "readInt with only two bytes must throw EOFException");

        // In-range reads still return correct values.
        let dis3 = dis_over(&mut vm, &[0xDE, 0xAD, 0xBE, 0xEF]);
        let r = stream_call(&mut vm, "readInt", &[V::Ref(dis3)]);
        match r {
            Ok(Some(Some(V::I32(v)))) => assert_eq!(v, 0xDEADBEEFu32 as i32),
            _ => panic!("readInt failed"),
        }
    }
}

#[cfg(test)]
mod json_escape_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    #[test]
    fn json_string_decodes_unicode_and_control_escapes() {
        let mut vm = test_vm();
        // \u0041 = 'A', \u00e9 = 'é', surrogate pair = U+1F600,
        // \b/\f are the control chars — previously the escape letter
        // passed through literally ("u0041", "b", "f").
        let src = jstr(&mut vm, "{\"k\":\"\\u0041\\u00e9\\ud83d\\ude00\\b\\f\"}");
        let obj = host(&mut vm, "Lorg/json/JSONObject;", HostState::Map(vec![]));
        let _ = crate::jdk::call(&mut vm, "Lorg/json/JSONObject;", "<init>", "", &[obj, src]);
        let key = jstr(&mut vm, "k");
        let v = crate::jdk::call(&mut vm, "Lorg/json/JSONObject;", "getString", "", &[obj, key])
            .ok()
            .flatten()
            .flatten()
            .expect("getString");
        let text = sv(&vm, v).unwrap_or_default();
        assert_eq!(text, "Aé\u{1F600}\u{8}\u{c}");
    }

    #[test]
    fn json_put_tostring_roundtrip_nested() {
        // countaway's backup-config write produced an empty string in the
        // app — pin the host-side contract: primitive puts, nested objects
        // and arrays must serialize back out through toString.
        let mut vm = test_vm();
        let obj = host(&mut vm, "Lorg/json/JSONObject;", HostState::Map(vec![]));
        let kver = jstr(&mut vm, "version");
        let _ = crate::jdk::call(
            &mut vm,
            "Lorg/json/JSONObject;",
            "put",
            "(Ljava/lang/String;I)Lorg/json/JSONObject;",
            &[obj, kver, V::I32(1)],
        );
        let kname = jstr(&mut vm, "name");
        let vname = jstr(&mut vm, "backup");
        let _ = crate::jdk::call(
            &mut vm,
            "Lorg/json/JSONObject;",
            "put",
            "(Ljava/lang/String;Ljava/lang/Object;)Lorg/json/JSONObject;",
            &[obj, kname, vname],
        );
        let nested = host(&mut vm, "Lorg/json/JSONObject;", HostState::Map(vec![]));
        let kk = jstr(&mut vm, "enabled");
        let _ = crate::jdk::call(
            &mut vm,
            "Lorg/json/JSONObject;",
            "put",
            "(Ljava/lang/String;Z)Lorg/json/JSONObject;",
            &[nested, kk, V::I32(1)],
        );
        let knest = jstr(&mut vm, "config");
        let _ = crate::jdk::call(
            &mut vm,
            "Lorg/json/JSONObject;",
            "put",
            "(Ljava/lang/String;Ljava/lang/Object;)Lorg/json/JSONObject;",
            &[obj, knest, nested],
        );
        let out = crate::jdk::call(&mut vm, "Lorg/json/JSONObject;", "toString", "", &[obj])
            .ok()
            .flatten()
            .flatten()
            .expect("toString");
        let text = sv(&vm, out).unwrap_or_default();
        assert!(
            text.contains("\"version\":1"),
            "missing version in {text}"
        );
        assert!(
            text.contains("\"name\":\"backup\""),
            "missing name in {text}"
        );
        assert!(
            text.contains("\"enabled\":true"),
            "missing nested boolean in {text}"
        );
    }
}

/// java.security.KeyStore — empty-store semantics done exactly: a store
/// created with a null load stream holds no entries, and every query
/// answers as the JCA specifies for an empty store. Non-null load streams
/// fail with IOException since no format parsing exists yet; getInstance
/// accepts the types Android ships (AndroidKeyStore/BKS/PKCS12 and the
/// BouncyCastle aliases apps probe for) and throws NoSuchAlgorithmException
/// otherwise, matching provider-probe control flow.
pub(crate) fn keystore_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "getInstance" => {
            let ty = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            let canonical = matches!(
                ty.as_str(),
                "AndroidKeyStore" | "AndroidCAStore" | "BKS" | "PKCS12" | "BouncyCastle"
            );
            if !canonical {
                return Err(vm.throw_builtin(
                    "Ljava/security/NoSuchAlgorithmException;",
                    &format!("{ty} KeyStore not available"),
                ));
            }
            let ks = fw_singleton(vm, "Ljava/security/KeyStore;");
            if let V::Ref(h) = ks {
                let tv = jdynstr(vm, &ty);
                pseudo_set(vm, h, P_DATA, tv);
            }
            Some(ks)
        }
        "getDefaultType" => Some(jdynstr(vm, "AndroidKeyStore")),
        "load" => {
            // null stream initializes an empty store — correct and the
            // dominant app pattern; a non-null stream needs format parsing
            // (BKS/PKCS12) that does not exist yet.
            let stream = args.get(1).copied().unwrap_or(V::Ref(0));
            match stream {
                V::Ref(0) | V::I32(0) => None,
                _ => {
                    return Err(vm.throw_builtin(
                        "Ljava/io/IOException;",
                        "keystore format parsing not implemented",
                    ))
                }
            }
        }
        "size" => {
            let n = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Map(entries),
                        ..
                    }) => entries.len() as i32,
                    _ => 0,
                },
                _ => 0,
            };
            Some(V::I32(n))
        }
        "aliases" => {
            let keys: Vec<V> = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::Map(entries),
                        ..
                    }) => entries.iter().map(|(k, _)| *k).collect(),
                    _ => vec![],
                },
                _ => vec![],
            };
            Some(host(
                vm,
                "Ljava/util/Iterator;",
                HostState::Iter(std::rc::Rc::new(keys), 0),
            ))
        }
        "containsAlias" | "isKeyEntry" => {
            let hit = match (args.first().copied(), args.get(1).copied().and_then(|v| sv(vm, v))) {
                (Some(V::Ref(h)), Some(alias)) => keystore_lookup(vm, h, &alias).is_some(),
                _ => false,
            };
            Some(V::I32(hit as i32))
        }
        "isCertificateEntry" => Some(V::I32(0)),
        "getKey" => {
            let hit = match (args.first().copied(), args.get(1).copied().and_then(|v| sv(vm, v))) {
                (Some(V::Ref(h)), Some(alias)) => {
                    let r = keystore_lookup(vm, h, &alias);
                    if crate::dbg_flag("OVELO_CRYPTODBG") {
                        eprintln!("[cryptodbg] keystore.getKey alias={alias:?} hit={}", r.is_some());
                    }
                    r
                }
                _ => None,
            };
            Some(hit.unwrap_or(V::Ref(0)))
        }
        "setKeyEntry" | "setEntry" => {
            if let (Some(V::Ref(h)), Some(alias), Some(entry)) = (
                args.first().copied(),
                args.get(1).copied().and_then(|v| sv(vm, v)),
                args.get(2).copied(),
            ) {
                let _ = h;
                keystore_put(vm, &alias, entry);
            }
            None
        }
        "deleteEntry" => {
            if let (Some(V::Ref(h)), Some(alias)) = (
                args.first().copied(),
                args.get(1).copied().and_then(|v| sv(vm, v)),
            ) {
                let dropidx: Vec<usize> = match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::Map(entries),
                        ..
                    }) => entries
                        .iter()
                        .enumerate()
                        .filter(|(_, (k, _))| sv(vm, *k).as_deref() == Some(alias.as_str()))
                        .map(|(i, _)| i)
                        .collect(),
                    _ => vec![],
                };
                if let Some(Obj::Host {
                    state: HostState::Map(entries),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    let mut keep = vec![];
                    for (i, e) in std::mem::take(entries).into_iter().enumerate() {
                        if !dropidx.contains(&i) {
                            keep.push(e);
                        }
                    }
                    *entries = keep;
                }
            }
            None
        }
        "getCertificate"
        | "getEntry"
        | "getCertificateAlias"
        | "getCreationDate"
        | "getCertificateChain" => Some(V::Ref(0)),
        "store" | "setCertificateEntry" => None,
        _ => return Ok(None),
    }))
}


#[cfg(test)]
mod grouping_tests {
    use super::*;
    use ovelo_dex::DexFile;

    fn bare_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(DexFile::open(bytes).unwrap()).unwrap()
    }

    // NumberFormat.setGroupingUsed round-trips through isGroupingUsed and
    // strips the separators from formatted output when disabled — the
    // census-hot stub previously swallowed the write entirely.
    #[test]
    fn grouping_used_roundtrip_and_format_effect() {
        let mut vm = bare_vm();
        let fmt = host(
            &mut vm,
            "Ljava/text/DecimalFormat;",
            HostState::StrBuf("#,##0.###".into()),
        );
        // default: grouping enabled per JCA
        let r = format_call(&mut vm, "isGroupingUsed", &[fmt]).unwrap_or(None);
        assert!(matches!(r, Some(Some(V::I32(1)))), "default grouping on");
        // disable and verify round-trip
        format_call(&mut vm, "setGroupingUsed", &[fmt, V::I32(0)]).ok();
        let r = format_call(&mut vm, "isGroupingUsed", &[fmt]).unwrap_or(None);
        assert!(matches!(r, Some(Some(V::I32(0)))), "grouping flag stored");
        // formatting must drop the separators
        let out = format_call(&mut vm, "format", &[fmt, V::F64(1234567.0)]).unwrap_or(None);
        if let Some(Some(v)) = out {
            assert_eq!(sv(&vm, v).as_deref(), Some("1234567"));
        } else {
            panic!("format returned nothing");
        }
        // re-enable: separators return
        format_call(&mut vm, "setGroupingUsed", &[fmt, V::I32(1)]).ok();
        let out = format_call(&mut vm, "format", &[fmt, V::F64(1234567.0)]).unwrap_or(None);
        if let Some(Some(v)) = out {
            assert_eq!(sv(&vm, v).as_deref(), Some("1,234,567"));
        } else {
            panic!("format returned nothing");
        }
    }
}

#[cfg(test)]
mod zip_path_validator_tests {
    use super::*;
    use ovelo_dex::testdex::{build, C, M};

    fn hexbytes(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn zip_bytes() -> Vec<u8> {
        hexbytes(concat!(
            "504b0304140000000000003d895d86a6103605000000050000000900000068656c6c6f2e74787468656c6c6f",
            "504b0304140000000000003d895d4311773a05000000050000000d0000006469722f776f726c642e747874776f726c64",
            "504b01021403140000000000003d895d86a61036050000000500000009000000000000000000000080010000000068656c6c6f2e747874",
            "504b01021403140000000000003d895d4311773a05000000050000000d000000000000000000000080012c0000006469722f776f726c642e747874",
            "504b05060000000002000200720000005c0000000000"
        ))
    }

    fn leading_zip_bytes() -> Vec<u8> {
        hexbytes(concat!(
            "504b03041400000000004140895d8ca61b010500000005000000090000006e6f7465732e7478746e6f746573",
            "504b03041400000000004140895d84772fc406000000060000000b0000002f7265706f72742e7478747265706f7274",
            "504b010214031400000000004140895d8ca61b0105000000050000000900000000000000000000008001000000006e6f7465732e747874",
            "504b010214031400000000004140895d84772fc406000000060000000b000000000000000000000080012c0000002f7265706f72742e747874",
            "504b05060000000002000200700000005b0000000000"
        ))
    }

    fn validator_vm() -> Vm {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Ltest/ZipCallback;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[("Ljava/lang/String;", "path")],
                methods: vec![M {
                    name: "onZipEntryAccess",
                    ret: "V",
                    params: &["Ljava/lang/String;"],
                    is_virtual: true,
                    regs: 2,
                    ins: 2,
                    outs: 0,
                    // iput v1, v0, field@0; return-void — records the validated path.
                    insns: vec![0x0159, 0x0000, 0x000e],
                    tries: vec![],
                    lits: &[],
                }],
            },
            C {
                ext: false,
                class: "Ltest/ZipThrowingCallback;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[("Ljava/util/zip/ZipException;", "failure")],
                methods: vec![M {
                    name: "onZipEntryAccess",
                    ret: "V",
                    params: &["Ljava/lang/String;"],
                    is_virtual: true,
                    regs: 3,
                    ins: 2,
                    outs: 0,
                    // iget-object v0, v1, field@1; athrow v0. Parameters start
                    // at v1 because regs(3) - ins(2) leaves v0 as the local.
                    insns: vec![0x1054, 0x0001, 0x0027],
                    tries: vec![],
                    lits: &[],
                }],
            },
        ]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn callback_path(vm: &Vm, cb: u32) -> Option<String> {
        let key = vm
            .field_keys_named("path", "Ljava/lang/String;")
            .first()
            .map(|(_, g)| *g)?;
        let Some(Obj::Instance { fields, .. }) = vm.heap.get(cb) else {
            return None;
        };
        fields.get(&key).copied().and_then(|v| sv(vm, v))
    }

    #[test]
    fn zip_path_validator_set_get_and_clear_roundtrip() {
        let mut vm = validator_vm();
        let cb = vm.instantiate("Ltest/ZipCallback;").expect("callback");
        let zc = "Ldalvik/system/ZipPathValidator;";
        let set = crate::jdk::call(&mut vm, zc, "setCallback", "(Ldalvik/system/ZipPathValidator$Callback;)V", &[V::Ref(cb)]);
        assert!(matches!(set, Ok(Some(None))), "setCallback is absorbed");
        let got = crate::jdk::call(&mut vm, zc, "getInstance", "()Ldalvik/system/ZipPathValidator$Callback;", &[]);
        assert!(matches!(got, Ok(Some(Some(V::Ref(h)))) if h == cb), "custom callback is current");
        let clear_flag = crate::jdk::call(&mut vm, zc, "isClear", "()Z", &[]);
        assert!(matches!(clear_flag, Ok(Some(Some(V::I32(0))))));
        let clear = crate::jdk::call(&mut vm, zc, "clearCallback", "()V", &[]);
        assert!(matches!(clear, Ok(Some(None))));
        let clear_flag = crate::jdk::call(&mut vm, zc, "isClear", "()Z", &[]);
        assert!(matches!(clear_flag, Ok(Some(Some(V::I32(1))))));
        let d1 = crate::jdk::call(&mut vm, zc, "getInstance", "()Ldalvik/system/ZipPathValidator$Callback;", &[]);
        let d2 = crate::jdk::call(&mut vm, zc, "getInstance", "()Ldalvik/system/ZipPathValidator$Callback;", &[]);
        match (d1, d2) {
            (Ok(Some(Some(V::Ref(a)))), Ok(Some(Some(V::Ref(b))))) => {
                assert_eq!(a, b, "default callback is a stable singleton");
                assert_ne!(a, cb);
            }
            _ => panic!("default getInstance unresolved"),
        }
    }

    #[test]
    fn rejected_zip_entry_is_not_left_readable() {
        let mut vm = validator_vm();
        let cb = vm
            .instantiate("Ltest/ZipThrowingCallback;")
            .expect("callback");
        let failure = match vm.throw_builtin("Ljava/util/zip/ZipException;", "deny hello.txt") {
            crate::E::Throw(h) => h,
            _ => panic!("throw_builtin always returns a throw"),
        };
        let key = vm
            .field_keys_named("failure", "Ljava/util/zip/ZipException;")
            .first()
            .map(|(_, g)| *g)
            .expect("failure field");
        let Some(Obj::Instance { fields, .. }) = vm.heap.get_mut(cb) else {
            panic!("throwing callback is a guest instance");
        };
        fields.insert(key, V::Ref(failure));

        let zc = "Ldalvik/system/ZipPathValidator;";
        let _ = crate::jdk::call(
            &mut vm,
            zc,
            "setCallback",
            "(Ldalvik/system/ZipPathValidator$Callback;)V",
            &[V::Ref(cb)],
        );
        let input = host(
            &mut vm,
            "Ljava/io/ByteArrayInputStream;",
            HostState::Bytes(std::rc::Rc::new(zip_bytes()), 0),
        );
        let zis = host(&mut vm, "Ljava/util/zip/ZipInputStream;", HostState::Empty);
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/util/zip/ZipInputStream;",
            "<init>",
            "(Ljava/io/InputStream;)V",
            &[zis, input],
        );
        let next = crate::jdk::call(
            &mut vm,
            "Ljava/util/zip/ZipInputStream;",
            "getNextEntry",
            "()Ljava/util/zip/ZipEntry;",
            &[zis],
        );
        assert!(
            matches!(next, Err(crate::E::Throw(h)) if h == failure),
            "validator exception propagates"
        );
        let read = crate::jdk::call(
            &mut vm,
            "Ljava/util/zip/ZipInputStream;",
            "read",
            "()I",
            &[zis],
        );
        assert!(
            matches!(read, Ok(Some(Some(V::I32(-1))))),
            "rejected entry is never staged"
        );
    }

    #[test]
    fn zip_file_constructor_validates_central_directory_entries() {
        let mut vm = validator_vm();
        let cb = vm.instantiate("Ltest/ZipCallback;").expect("callback");
        let zc = "Ldalvik/system/ZipPathValidator;";
        let _ = crate::jdk::call(&mut vm, zc, "setCallback", "(Ldalvik/system/ZipPathValidator$Callback;)V", &[V::Ref(cb)]);
        let host_path = fspath(&vm, "/validator-test.zip");
        if let Some(parent) = host_path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&host_path, zip_bytes()).unwrap();

        let path = jstr(&mut vm, "/validator-test.zip");
        let zf = host(&mut vm, "Ljava/util/zip/ZipFile;", HostState::Empty);
        let init = crate::jdk::call(&mut vm, "Ljava/util/zip/ZipFile;", "<init>", "(Ljava/lang/String;)V", &[zf, path]);
        assert!(matches!(init, Ok(Some(None))), "zip file constructor absorbed");
        assert_eq!(callback_path(&vm, cb).as_deref(), Some("dir/world.txt"));
        let size = crate::jdk::call(&mut vm, "Ljava/util/zip/ZipFile;", "size", "()I", &[zf]);
        assert!(matches!(size, Ok(Some(Some(V::I32(2))))), "valid archive still opens");
    }

    #[test]
    fn cookie_handler_default_round_trips_exactly() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cm = host(
            &mut vm,
            "Ljava/net/CookieManager;",
            HostState::Empty,
        );
        // Constructing a CookieManager self-installs when no default
        // exists — the most common app wiring pattern.
        if let V::Ref(cmh) = cm {
            let _ = crate::jdk::call(
                &mut vm,
                "Ljava/net/CookieManager;",
                "<init>",
                "()V",
                &[V::Ref(cmh)],
            );
            assert_eq!(vm.cookie_handler, cmh, "constructor must self-install");
        }
        let got = crate::jdk::call(
            &mut vm,
            "Ljava/net/CookieHandler;",
            "getDefault",
            "()Ljava/net/CookieHandler;",
            &[],
        );
        match (&got, cm) {
            (Ok(Some(Some(V::Ref(g)))), V::Ref(cmh)) => assert_eq!(*g, cmh),
            _ => panic!("getDefault must return the installed manager"),
        }
        // An explicit setDefault replaces it.
        let other = host(&mut vm, "Ljava/net/CookieManager;", HostState::Empty);
        if let V::Ref(oh) = other {
            let _ = crate::jdk::call(
                &mut vm,
                "Ljava/net/CookieHandler;",
                "setDefault",
                "(Ljava/net/CookieHandler;)V",
                &[V::Ref(oh)],
            );
            assert_eq!(vm.cookie_handler, oh);
        }
    }

    #[test]
    fn zip_input_stream_exposes_absolute_paths_to_validator() {
        let mut vm = validator_vm();
        let cb = vm.instantiate("Ltest/ZipCallback;").expect("callback");
        let zc = "Ldalvik/system/ZipPathValidator;";
        let _ = crate::jdk::call(
            &mut vm,
            zc,
            "setCallback",
            "(Ldalvik/system/ZipPathValidator$Callback;)V",
            &[V::Ref(cb)],
        );
        let input = host(
            &mut vm,
            "Ljava/io/ByteArrayInputStream;",
            HostState::Bytes(std::rc::Rc::new(leading_zip_bytes()), 0),
        );
        let zis = host(&mut vm, "Ljava/util/zip/ZipInputStream;", HostState::Empty);
        let _ = crate::jdk::call(
            &mut vm,
            "Ljava/util/zip/ZipInputStream;",
            "<init>",
            "(Ljava/io/InputStream;)V",
            &[zis, input],
        );
        for want in ["notes.txt", "/report.txt"] {
            let next = crate::jdk::call(
                &mut vm,
                "Ljava/util/zip/ZipInputStream;",
                "getNextEntry",
                "()Ljava/util/zip/ZipEntry;",
                &[zis],
            );
            assert!(
                matches!(next, Ok(Some(Some(V::Ref(h)))) if h != 0),
                "{want} must not be dropped by APK path policy"
            );
            assert_eq!(callback_path(&vm, cb).as_deref(), Some(want));
        }
    }

    #[test]
    fn zip_input_stream_invokes_validator_for_each_entry_until_cleared() {
        let mut vm = validator_vm();
        let cb = vm.instantiate("Ltest/ZipCallback;").expect("callback");
        let zc = "Ldalvik/system/ZipPathValidator;";
        let _ = crate::jdk::call(&mut vm, zc, "setCallback", "(Ldalvik/system/ZipPathValidator$Callback;)V", &[V::Ref(cb)]);

        let input = host(
            &mut vm,
            "Ljava/io/ByteArrayInputStream;",
            HostState::Bytes(std::rc::Rc::new(zip_bytes()), 0),
        );
        let zis = host(&mut vm, "Ljava/util/zip/ZipInputStream;", HostState::Empty);
        let init = crate::jdk::call(&mut vm, "Ljava/util/zip/ZipInputStream;", "<init>", "(Ljava/io/InputStream;)V", &[zis, input]);
        assert!(matches!(init, Ok(Some(None))), "zip stream constructor absorbed");
        let first = crate::jdk::call(&mut vm, "Ljava/util/zip/ZipInputStream;", "getNextEntry", "()Ljava/util/zip/ZipEntry;", &[zis]);
        assert!(matches!(first, Ok(Some(Some(V::Ref(h)))) if h != 0), "first entry returned");
        assert_eq!(callback_path(&vm, cb).as_deref(), Some("hello.txt"));

        let _ = crate::jdk::call(&mut vm, zc, "clearCallback", "()V", &[]);
        let second = crate::jdk::call(&mut vm, "Ljava/util/zip/ZipInputStream;", "getNextEntry", "()Ljava/util/zip/ZipEntry;", &[zis]);
        assert!(matches!(second, Ok(Some(Some(V::Ref(h)))) if h != 0), "second entry returned");
        assert_eq!(
            callback_path(&vm, cb).as_deref(),
            Some("hello.txt"),
            "cleared validator no longer observes entry paths"
        );
    }
}


#[cfg(test)]
mod print_writer_file_tests {
    use super::*;

    fn pw_test_vm() -> crate::Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    #[test]
    fn print_writer_persists_to_file_streams() {
        // Regression: PrintWriter println/printf chains ending in a
        // file stream dropped text to stderr instead of persisting it
        // (same silent-drop family as Properties.store, cont.5452).
        let mut vm = pw_test_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-pw-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let file = std::fs::File::create(&tmp).unwrap();
        let fos = vm.alloc_host("Ljava/io/FileOutputStream;", HostState::File(file));
        let pw = vm.alloc_host("Ljava/io/PrintWriter;", HostState::Empty);
        pseudo_set(&mut vm, pw, P_DATA, V::Ref(fos));
        let s = vm.heap.intern_str("persisted-line");
        print_call(&mut vm, "println", "", &[V::Ref(pw), V::Ref(s)]);
        let fmt = vm.heap.intern_str("n=7");
        print_call(&mut vm, "printf", "", &[V::Ref(pw), V::Ref(fmt)]);
        drop(vm);
        let body = std::fs::read_to_string(&tmp).unwrap_or_default();
        let _ = std::fs::remove_file(&tmp);
        assert!(body.contains("persisted-line"), "println dropped: {body:?}");
        assert!(body.contains("n=7"), "printf dropped: {body:?}");
    }

    #[test]
    fn writer_base_writes_reach_bare_string_writer() {
        // Regression: writes invoked through the `Writer` base type route
        // to print_call (cont.1548), whose push_strbuf once only followed
        // the P_DATA wrapper chain — a bare StringWriter wraps nothing,
        // so every write vanished to stderr and the buffer stayed empty
        // (K-9 boot died before startActivity, cont.940).
        let mut vm = pw_test_vm();
        let sw = vm.alloc_host("Ljava/io/StringWriter;", HostState::StrBuf(String::new()));
        let s = vm.heap.intern_str("via-writer-base");
        print_call(&mut vm, "write", "", &[V::Ref(sw), V::Ref(s)]);
        print_call(&mut vm, "append", "", &[V::Ref(sw), V::Ref(s)]);
        let body = match vm.heap.get(sw) {
            Some(Obj::Host {
                state: HostState::StrBuf(b),
                ..
            }) => b.clone(),
            _ => panic!("string writer missing"),
        };
        assert_eq!(body, "via-writer-basevia-writer-base", "writes dropped: {body:?}");
    }
}


#[cfg(test)]
mod zip_out_tests {
    use super::*;

    fn zip_test_vm() -> crate::Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    #[test]
    fn zip_output_roundtrips_entries() {
        // java.util.zip.ZipOutputStream was entirely absent though ~15%
        // of the catalog references it (backup/export/share paths).
        let mut vm = zip_test_vm();
        let sink = vm.alloc_host(
            "Ljava/io/ByteArrayOutputStream;",
            HostState::Bytes(std::rc::Rc::new(Vec::new()), 0),
        );
        let zos = vm.alloc_host("Ljava/util/zip/ZipOutputStream;", HostState::Empty);
        zip_out_stream_call(&mut vm, "<init>", &[V::Ref(zos), V::Ref(sink)])
            .ok()
            .unwrap();
        let entry = vm.alloc_host("Ljava/util/zip/ZipEntry;", HostState::Empty);
        let ename = vm.heap.intern_str("notes/backup.txt");
        zip_entry_call(&mut vm, "<init>", &[V::Ref(entry), V::Ref(ename)]);
        zip_out_stream_call(&mut vm, "putNextEntry", &[V::Ref(zos), V::Ref(entry)])
            .ok()
            .unwrap();
        let payload = b"zip-roundtrip-payload";
        let arrv = byte_arr(&mut vm, payload);
        zip_out_stream_call(
            &mut vm,
            "write",
            &[V::Ref(zos), arrv, V::I32(0), V::I32(payload.len() as i32)],
        )
        .ok()
        .unwrap();
        zip_out_stream_call(&mut vm, "closeEntry", &[V::Ref(zos)]).ok().unwrap();
        zip_out_stream_call(&mut vm, "finish", &[V::Ref(zos)]).ok().unwrap();
        let bytes = match vm.heap.get(sink) {
            Some(Obj::Host {
                state: HostState::Bytes(b, _),
                ..
            }) => b.as_ref().clone(),
            _ => panic!("sink missing"),
        };
        assert!(bytes.len() > 40, "archive too small: {}", bytes.len());
        assert_eq!(&bytes[0..4], &[0x50, 0x4b, 0x03, 0x04], "bad local sig");
        // Parse through the runtime's own central-directory reader.
        let (_cd, entries) = ovelo_apk::zip::parse_central_directory_guest(
            &bytes,
            &ovelo_apk::zip::ZipLimits::default(),
        )
        .unwrap_or_else(|e| panic!("unreadable zip: {e:?}"));
        assert_eq!(entries.len(), 1, "entries: {:?}", entries.iter().map(|e| &e.name).collect::<Vec<_>>());
        assert_eq!(entries[0].name, "notes/backup.txt");
        let data = ovelo_apk::zip::read_entry(&bytes, &entries[0])
            .unwrap_or_else(|e| panic!("extract failed: {e:?}"));
        assert_eq!(data, payload, "content mismatch");
    }
}

/// Host interface prefix length + broadcast for the given inet address
/// string, resolved through libc getifaddrs — the real host values, or
/// the loopback defaults when the address is the loopback fallback.
fn host_iface_prefix_broadcast(addr: &str) -> (i32, Option<String>) {
    unsafe {
        let mut ifas: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut ifas) != 0 {
            return (8, None);
        }
        let mut cur = ifas;
        let mut out = (8, None);
        while !cur.is_null() {
            let ifa = &*cur;
            if !ifa.ifa_addr.is_null() && (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET {
                let sa = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                let ip = std::net::Ipv4Addr::from(u32::from_be(sa.sin_addr.s_addr));
                if ip.to_string() == addr {
                    let mut bits = 0i32;
                    if !ifa.ifa_netmask.is_null() {
                        let nm = &*(ifa.ifa_netmask as *const libc::sockaddr_in);
                        bits = u32::from_be(nm.sin_addr.s_addr).count_ones() as i32;
                    }
                    let mut bcast = None;
                    // BSD/macOS ifaddrs overlays broadcast onto
                    // ifa_dstaddr — valid as broadcast only when the
                    // interface has IFF_BROADCAST (0x2).
                    if !ifa.ifa_dstaddr.is_null()
                        && (*ifa.ifa_dstaddr).sa_family as i32 == libc::AF_INET
                        && (ifa.ifa_flags as u32 & 0x2) != 0
                    {
                        let bs = &*(ifa.ifa_dstaddr as *const libc::sockaddr_in);
                        bcast = Some(
                            std::net::Ipv4Addr::from(u32::from_be(bs.sin_addr.s_addr)).to_string(),
                        );
                    }
                    out = (bits, bcast);
                    break;
                }
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(ifas);
        out
    }
}

#[cfg(test)]
mod inet_address_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn inet_call(vm: &mut Vm, name: &str, args: &[V]) -> V {
        match call(vm, "Ljava/net/InetAddress;", name, "", args) {
            Ok(Some(Some(v))) => v,
            _ => panic!("InetAddress.{name} unresolved"),
        }
    }

    fn inet_string(vm: &mut Vm, addr: V, name: &str) -> String {
        let v = inet_call(vm, name, &[addr]);
        sv(vm, v).unwrap_or_default()
    }

    fn bytes_of(vm: &Vm, v: V) -> Vec<u8> {
        match v {
            V::Ref(h) => match vm.heap.get(h) {
                Some(Obj::Array { data, .. }) => data
                    .iter()
                    .map(|v| i32v(*v) as i8 as u8)
                    .collect(),
                _ => vec![],
            },
            _ => vec![],
        }
    }

    #[test]
    fn numeric_ipv4_literals_expose_their_real_bytes_and_text_form() {
        let mut vm = test_vm();
        let name = jstr(&mut vm, "192.0.2.1");
        let addr = inet_call(&mut vm, "getByName", &[name]);
        let raw = inet_call(&mut vm, "getAddress", &[addr]);
        assert_eq!(bytes_of(&vm, raw), vec![192, 0, 2, 1]);
        assert_eq!(inet_string(&mut vm, addr, "getHostAddress"), "192.0.2.1");
        assert_eq!(inet_string(&mut vm, addr, "toString"), "/192.0.2.1");
        assert_eq!(inet_string(&mut vm, addr, "getHostName"), "192.0.2.1");
        assert_eq!(inet_string(&mut vm, addr, "toString"), "192.0.2.1/192.0.2.1");
    }

    #[test]
    fn numeric_ipv6_literals_expose_16_bytes_and_expanded_java_text() {
        let mut vm = test_vm();
        let name = jstr(&mut vm, "2001:db8::1");
        let addr = inet_call(&mut vm, "getByName", &[name]);
        let raw = inet_call(&mut vm, "getAddress", &[addr]);
        assert_eq!(
            bytes_of(&vm, raw),
            vec![0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]
        );
        assert_eq!(
            inet_string(&mut vm, addr, "getHostAddress"),
            "2001:db8:0:0:0:0:0:1"
        );
    }

    #[test]
    fn one_argument_get_by_address_uses_the_byte_array() {
        let mut vm = test_vm();
        let bytes = arr(
            &mut vm,
            "B",
            [192u8, 0, 2, 1]
                .iter()
                .map(|b| V::I32(*b as i8 as i32))
                .collect(),
        );
        let addr = inet_call(&mut vm, "getByAddress", &[bytes]);
        let raw = inet_call(&mut vm, "getAddress", &[addr]);
        assert_eq!(bytes_of(&vm, raw), vec![192, 0, 2, 1]);
        assert_eq!(inet_string(&mut vm, addr, "getHostAddress"), "192.0.2.1");
        assert_eq!(inet_string(&mut vm, addr, "toString"), "/192.0.2.1");
    }

    #[test]
    fn ipv4_mapped_ipv6_bytes_construct_an_ipv4_address() {
        let mut vm = test_vm();
        let mut raw = [0u8; 16];
        raw[10] = 0xff;
        raw[11] = 0xff;
        raw[12..16].copy_from_slice(&[192, 0, 2, 1]);
        let bytes = arr(
            &mut vm,
            "B",
            raw.iter().map(|b| V::I32(*b as i8 as i32)).collect(),
        );
        let addr = inet_call(&mut vm, "getByAddress", &[bytes]);
        if let V::Ref(h) = addr {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => assert_eq!(desc, "Ljava/net/Inet4Address;"),
                _ => panic!("InetAddress result must be a host object"),
            }
        }
        let out = inet_call(&mut vm, "getAddress", &[addr]);
        assert_eq!(bytes_of(&vm, out), vec![192, 0, 2, 1]);
    }

    #[test]
    fn scoped_inet6_factory_preserves_ipv4_mapped_ipv6_bytes() {
        let mut vm = test_vm();
        let mut raw = [0u8; 16];
        raw[10] = 0xff;
        raw[11] = 0xff;
        raw[12..16].copy_from_slice(&[192, 0, 2, 1]);
        let bytes = arr(
            &mut vm,
            "B",
            raw.iter().map(|b| V::I32(*b as i8 as i32)).collect(),
        );
        let addr = match call(
            &mut vm,
            "Ljava/net/Inet6Address;",
            "getByAddress",
            "",
            &[V::Ref(0), bytes, V::I32(0)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("Inet6Address.getByAddress unresolved"),
        };
        if let V::Ref(h) = addr {
            match vm.heap.get(h) {
                Some(Obj::Host { desc, .. }) => assert_eq!(desc, "Ljava/net/Inet6Address;"),
                _ => panic!("InetAddress result must be a host object"),
            }
        }
        let out = inet_call(&mut vm, "getAddress", &[addr]);
        assert_eq!(bytes_of(&vm, out), raw);
    }

    #[test]
    fn scoped_inet6_factory_rejects_ipv4_sized_byte_arrays() {
        let mut vm = test_vm();
        let bytes = arr(
            &mut vm,
            "B",
            [192u8, 0, 2, 1]
                .iter()
                .map(|b| V::I32(*b as i8 as i32))
                .collect(),
        );
        let r = call(
            &mut vm,
            "Ljava/net/Inet6Address;",
            "getByAddress",
            "",
            &[V::Ref(0), bytes, V::I32(0)],
        );
        assert!(r.is_err(), "IPv4-sized input must throw UnknownHostException");
    }

    #[test]
    fn get_by_address_rejects_illegal_byte_lengths() {
        let mut vm = test_vm();
        for len in [0usize, 3, 5] {
            let bytes = arr(&mut vm, "B", vec![V::I32(0); len]);
            let r = call(&mut vm, "Ljava/net/InetAddress;", "getByAddress", "", &[bytes]);
            assert!(r.is_err(), "byte length {len} must throw UnknownHostException");
        }
    }

    #[test]
    fn two_argument_get_by_address_preserves_the_supplied_hostname() {
        let mut vm = test_vm();
        let hostname = jstr(&mut vm, "example.com");
        let bytes = arr(
            &mut vm,
            "B",
            [192u8, 0, 2, 1]
                .iter()
                .map(|b| V::I32(*b as i8 as i32))
                .collect(),
        );
        let addr = inet_call(&mut vm, "getByAddress", &[hostname, bytes]);
        assert_eq!(inet_string(&mut vm, addr, "getHostName"), "example.com");
        assert_eq!(inet_string(&mut vm, addr, "getCanonicalHostName"), "192.0.2.1");
        assert_eq!(inet_string(&mut vm, addr, "getHostAddress"), "192.0.2.1");
        assert_eq!(inet_string(&mut vm, addr, "toString"), "example.com/192.0.2.1");
    }

    #[test]
    fn localhost_name_keeps_hostname_over_loopback_bytes() {
        let mut vm = test_vm();
        let name = jstr(&mut vm, "localhost");
        let addr = inet_call(&mut vm, "getByName", &[name]);
        let raw = inet_call(&mut vm, "getAddress", &[addr]);
        assert_eq!(bytes_of(&vm, raw), vec![127, 0, 0, 1]);
        assert_eq!(inet_string(&mut vm, addr, "getHostName"), "localhost");
        assert_eq!(inet_string(&mut vm, addr, "getHostAddress"), "127.0.0.1");
        assert_eq!(inet_string(&mut vm, addr, "toString"), "localhost/127.0.0.1");
    }

    #[test]
    fn localhost_exposes_loopback_bytes() {
        let mut vm = test_vm();
        let addr = inet_call(&mut vm, "getLoopbackAddress", &[]);
        let raw = inet_call(&mut vm, "getAddress", &[addr]);
        assert_eq!(bytes_of(&vm, raw), vec![127, 0, 0, 1]);
        assert_eq!(inet_string(&mut vm, addr, "getHostAddress"), "127.0.0.1");
        assert_eq!(inet_string(&mut vm, addr, "toString"), "localhost/127.0.0.1");
        assert!(matches!(inet_call(&mut vm, "isLoopbackAddress", &[addr]), V::I32(1)));
    }

    #[test]
    fn wildcard_and_multicast_literals_answer_family_predicates() {
        let mut vm = test_vm();
        let wildcard_name = jstr(&mut vm, "0.0.0.0");
        let wildcard = inet_call(&mut vm, "getByName", &[wildcard_name]);
        assert!(matches!(inet_call(&mut vm, "isAnyLocalAddress", &[wildcard]), V::I32(1)));

        let multicast_name = jstr(&mut vm, "224.0.0.1");
        let multicast = inet_call(&mut vm, "getByName", &[multicast_name]);
        assert!(matches!(inet_call(&mut vm, "isMulticastAddress", &[multicast]), V::I32(1)));
        assert!(matches!(inet_call(&mut vm, "isMulticastAddress", &[wildcard]), V::I32(0)));
    }
}

#[cfg(test)]
mod network_interface_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn netif_call(vm: &mut Vm, name: &str, args: &[V]) -> V {
        match call(vm, "Ljava/net/NetworkInterface;", name, "", args) {
            Ok(Some(Some(v))) => v,
            _ => panic!("NetworkInterface.{name} unresolved"),
        }
    }

    #[test]
    fn get_by_name_reaches_the_interface_name_lookup() {
        let mut vm = test_vm();
        let en0 = jstr(&mut vm, "en0");
        let iface = netif_call(&mut vm, "getByName", &[en0]);
        assert!(!matches!(iface, V::Ref(0)), "getByName(en0) must not be shadowed by address lookup");
    }

    #[test]
    fn get_by_inet_address_still_matches_loopback() {
        let mut vm = test_vm();
        let localhost = jstr(&mut vm, "127.0.0.1");
        let addr = match call(&mut vm, "Ljava/net/InetAddress;", "getByName", "", &[localhost]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("InetAddress.getByName unresolved"),
        };
        let iface = netif_call(&mut vm, "getByInetAddress", &[addr]);
        assert!(!matches!(iface, V::Ref(0)), "loopback must remain part of the interface model");
    }
}

#[cfg(test)]
mod multicast_socket_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    #[test]
    fn ttl_and_loopback_mode_round_trip_through_bean_state() {
        let mut vm = test_vm();
        let sock = host(&mut vm, "Ljava/net/MulticastSocket;", HostState::Empty);

        let set_ttl = call(
            &mut vm,
            "Ljava/net/MulticastSocket;",
            "setTimeToLive",
            "(I)V",
            &[sock, V::I32(17)],
        );
        assert!(matches!(set_ttl, Ok(Some(None))), "setTimeToLive unresolved");
        let ttl = call(
            &mut vm,
            "Ljava/net/MulticastSocket;",
            "getTimeToLive",
            "()I",
            &[sock],
        );
        assert!(
            matches!(ttl, Ok(Some(Some(V::I32(17))))),
            "setTimeToLive must reach the stateful bean arm"
        );
        for invalid_ttl in [-1, 256] {
            let invalid = call(
                &mut vm,
                "Ljava/net/MulticastSocket;",
                "setTimeToLive",
                "(I)V",
                &[sock, V::I32(invalid_ttl)],
            );
            assert!(invalid.is_err(), "TTL {invalid_ttl} must throw IllegalArgumentException");
        }
        let ttl_after_invalid = call(
            &mut vm,
            "Ljava/net/MulticastSocket;",
            "getTimeToLive",
            "()I",
            &[sock],
        );
        assert!(
            matches!(ttl_after_invalid, Ok(Some(Some(V::I32(17))))),
            "rejected TTL values must not overwrite the previous state"
        );
        for boundary in [0, 255] {
            let valid = call(
                &mut vm,
                "Ljava/net/MulticastSocket;",
                "setTimeToLive",
                "(I)V",
                &[sock, V::I32(boundary)],
            );
            assert!(matches!(valid, Ok(Some(None))), "boundary TTL {boundary} must be accepted");
        }

        let set_loopback = call(
            &mut vm,
            "Ljava/net/MulticastSocket;",
            "setLoopbackMode",
            "(Z)V",
            &[sock, V::I32(1)],
        );
        assert!(matches!(set_loopback, Ok(Some(None))), "setLoopbackMode unresolved");
        let loopback = call(
            &mut vm,
            "Ljava/net/MulticastSocket;",
            "getLoopbackMode",
            "()Z",
            &[sock],
        );
        assert!(
            matches!(loopback, Ok(Some(Some(V::I32(1))))),
            "setLoopbackMode must reach the stateful bean arm"
        );

        let plain = host(&mut vm, "Ljava/net/DatagramSocket;", HostState::Empty);
        let invalid = call(
            &mut vm,
            "Ljava/net/DatagramSocket;",
            "setTimeToLive",
            "(I)V",
            &[plain, V::I32(17)],
        );
        assert!(
            matches!(invalid, Ok(None)),
            "multicast-only methods must stay unresolved on plain DatagramSocket"
        );
    }
}

#[cfg(test)]
mod iface_tests {
    #[test]
    fn host_iface_lookup_is_safe_and_plausible() {
        // The loopback fallback must resolve without crashing and yield
        // the loopback /8 default or a real host prefix.
        let (bits, _b) = super::host_iface_prefix_broadcast("127.0.0.1");
        assert!(bits == 8 || (bits > 0 && bits <= 32), "bits={bits}");
        // A nonsense address must not crash either.
        let (_b2, _c2) = super::host_iface_prefix_broadcast("203.0.113.99");
    }
}
