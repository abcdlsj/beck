use anyhow::{Result, anyhow};
use beck_core::platform_api::{PortProcessInfo, RunningProcessInfo};

/// Native macOS `libproc` listening-port scanner + process killer (DESIGN.md Section 1.2 & 4.1).
/// Zero subprocess overhead; uses exact verified Darwin `<sys/proc_info.h>` ABI offsets.
#[cfg(target_os = "macos")]
pub fn scan_listening_ports(filter_port: Option<u16>) -> Result<Vec<PortProcessInfo>> {
    use libc::{c_int, c_void};
    use std::collections::HashSet;
    use std::ffi::CStr;

    const PROC_PIDLISTFDS: c_int = 1;
    const PROC_PIDTASKINFO: c_int = 4;
    const PROC_PIDFDSOCKETINFO: c_int = 3;
    const PROX_FDTYPE_SOCKET: u32 = 2;
    const INI_IPV4: u8 = 0x1;
    const INI_IPV6: u8 = 0x2;
    const SOCKINFO_IN: c_int = 1;
    const SOCKINFO_TCP: c_int = 2;
    const TSI_S_LISTEN: c_int = 1;
    const PROC_PIDPATHINFO_MAXSIZE: u32 = 4096;

    // Verified Darwin <sys/proc_info.h> layout for `struct socket_fdinfo` (792 bytes)
    const SIZEOF_SOCKET_FDINFO: usize = 792;
    const OFF_SOI_KIND: usize = 24 + 232; // offset(psi) + offset(soi_kind)
    const OFF_SOI_PROTO: usize = 24 + 240; // offset(psi) + offset(soi_proto)
    const OFF_INSI_FPORT: usize = OFF_SOI_PROTO;
    const OFF_INSI_LPORT: usize = OFF_SOI_PROTO + 4;
    const OFF_INSI_VFLAG: usize = OFF_SOI_PROTO + 24;
    const OFF_INSI_LADDR: usize = OFF_SOI_PROTO + 48;
    const OFF_TCPSI_STATE: usize = OFF_SOI_PROTO + 80;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct ProcFdInfo {
        proc_fd: i32,
        proc_fdtype: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct ProcTaskInfo {
        pti_virtual_size: u64,
        pti_resident_size: u64,
        pti_total_user: u64,
        pti_total_system: u64,
        pti_threads_user: u64,
        pti_threads_system: u64,
        pti_policy: i32,
        pti_faults: i32,
        pti_pageins: i32,
        pti_cow_faults: i32,
        pti_messages_sent: i32,
        pti_messages_received: i32,
        pti_syscalls_mach: i32,
        pti_syscalls_unix: i32,
        pti_csw: i32,
        pti_threadnum: i32,
        pti_numrunning: i32,
        pti_priority: i32,
    }

    #[link(name = "proc")]
    unsafe extern "C" {
        fn proc_listallpids(buffer: *mut c_void, buffersize: c_int) -> c_int;
        fn proc_pidinfo(
            pid: c_int,
            flavor: c_int,
            arg: u64,
            buffer: *mut c_void,
            buffersize: c_int,
        ) -> c_int;
        fn proc_pidfdinfo(
            pid: c_int,
            fd: c_int,
            flavor: c_int,
            buffer: *mut c_void,
            buffersize: c_int,
        ) -> c_int;
        fn proc_name(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
        fn proc_pidpath(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
    }

    fn read_i32(buf: &[u8; SIZEOF_SOCKET_FDINFO], off: usize) -> i32 {
        i32::from_ne_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    fn format_addr(buf: &[u8; SIZEOF_SOCKET_FDINFO]) -> String {
        let vflag = buf[OFF_INSI_VFLAG];
        let addr = &buf[OFF_INSI_LADDR..OFF_INSI_LADDR + 16];
        if (vflag & INI_IPV4) != 0 {
            format!("{}.{}.{}.{}", addr[12], addr[13], addr[14], addr[15])
        } else if (vflag & INI_IPV6) != 0 {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(addr);
            std::net::Ipv6Addr::from(octets).to_string()
        } else {
            "*".to_string()
        }
    }

    let mut pids = vec![0i32; 4096];
    let count = unsafe {
        proc_listallpids(
            pids.as_mut_ptr() as *mut c_void,
            (pids.len() * std::mem::size_of::<i32>()) as c_int,
        )
    };
    if count <= 0 {
        return Ok(Vec::new());
    }
    pids.truncate(count as usize);

    let mut results = Vec::new();
    let mut seen = HashSet::new();
    let mut fds = vec![
        ProcFdInfo {
            proc_fd: 0,
            proc_fdtype: 0,
        };
        512
    ];

    for pid in pids {
        if pid <= 0 {
            continue;
        }
        let bytes = unsafe {
            proc_pidinfo(
                pid,
                PROC_PIDLISTFDS,
                0,
                fds.as_mut_ptr() as *mut c_void,
                (fds.len() * std::mem::size_of::<ProcFdInfo>()) as c_int,
            )
        };
        if bytes <= 0 {
            continue;
        }
        let fd_count = (bytes as usize) / std::mem::size_of::<ProcFdInfo>();

        let mut proc_name_cache: Option<String> = None;
        let mut proc_path_cache: Option<Option<String>> = None;
        let mut rss_cache: Option<u64> = None;

        for fd_info in &fds[..fd_count] {
            if fd_info.proc_fdtype != PROX_FDTYPE_SOCKET {
                continue;
            }
            let mut sbuf = [0u8; SIZEOF_SOCKET_FDINFO];
            let ret = unsafe {
                proc_pidfdinfo(
                    pid,
                    fd_info.proc_fd,
                    PROC_PIDFDSOCKETINFO,
                    sbuf.as_mut_ptr() as *mut c_void,
                    SIZEOF_SOCKET_FDINFO as c_int,
                )
            };
            if ret <= 0 {
                continue;
            }

            let soi_kind = read_i32(&sbuf, OFF_SOI_KIND);
            let fport = read_i32(&sbuf, OFF_INSI_FPORT);
            let lport_raw = read_i32(&sbuf, OFF_INSI_LPORT);

            let (port, protocol) = match soi_kind {
                SOCKINFO_TCP => {
                    let tcp_state = read_i32(&sbuf, OFF_TCPSI_STATE);
                    if tcp_state != TSI_S_LISTEN {
                        continue;
                    }
                    (u16::from_be(lport_raw as u16), "TCP")
                }
                SOCKINFO_IN => {
                    if fport != 0 || lport_raw == 0 {
                        continue;
                    }
                    (u16::from_be(lport_raw as u16), "UDP")
                }
                _ => continue,
            };

            if port == 0 {
                continue;
            }
            if let Some(target) = filter_port
                && port != target
            {
                continue;
            }
            if !seen.insert((pid, port, protocol)) {
                continue;
            }

            let addr = format_addr(&sbuf);
            let name = proc_name_cache.get_or_insert_with(|| unsafe {
                let mut buf = [0u8; 256];
                let n = proc_name(pid, buf.as_mut_ptr() as *mut c_void, buf.len() as u32);
                if n > 0 {
                    CStr::from_ptr(buf.as_ptr() as *const i8)
                        .to_string_lossy()
                        .to_string()
                } else {
                    format!("pid-{pid}")
                }
            });

            let command_path = proc_path_cache.get_or_insert_with(|| unsafe {
                let mut buf = vec![0u8; PROC_PIDPATHINFO_MAXSIZE as usize];
                let n = proc_pidpath(
                    pid,
                    buf.as_mut_ptr() as *mut c_void,
                    PROC_PIDPATHINFO_MAXSIZE,
                );
                if n > 0 {
                    Some(
                        CStr::from_ptr(buf.as_ptr() as *const i8)
                            .to_string_lossy()
                            .to_string(),
                    )
                } else {
                    None
                }
            });

            let rss = *rss_cache.get_or_insert_with(|| unsafe {
                let mut tinfo: ProcTaskInfo = std::mem::zeroed();
                let n = proc_pidinfo(
                    pid,
                    PROC_PIDTASKINFO,
                    0,
                    &mut tinfo as *mut ProcTaskInfo as *mut c_void,
                    std::mem::size_of::<ProcTaskInfo>() as c_int,
                );
                if n > 0 { tinfo.pti_resident_size } else { 0 }
            });

            results.push(PortProcessInfo {
                pid,
                name: name.clone(),
                port,
                protocol: protocol.to_string(),
                address: addr,
                rss_bytes: rss,
                command_path: command_path.clone(),
            });
        }
    }

    results.sort_by_key(|p| (p.port, p.pid));
    Ok(results)
}

#[cfg(not(target_os = "macos"))]
pub fn scan_listening_ports(_filter_port: Option<u16>) -> Result<Vec<PortProcessInfo>> {
    Ok(Vec::new())
}

/// Scans running user processes natively via macOS `libproc` + `sysctl(KERN_PROCARGS2)`.
/// Excludes PID <= 1, other-user system daemons, and the current Beck process itself.
#[cfg(target_os = "macos")]
pub fn scan_running_processes() -> Result<Vec<RunningProcessInfo>> {
    use libc::{c_int, c_void};
    use std::ffi::CStr;

    const PROC_PIDTASKALLINFO: c_int = 2;
    const PROC_PIDPATHINFO_MAXSIZE: u32 = 4096;
    const SIZEOF_PROC_TASKALLINFO: usize = 232;
    const OFF_PBI_PPID: usize = 16;
    const OFF_PBI_UID: usize = 20;
    const OFF_PBI_COMM: usize = 48;
    const OFF_PBI_NAME: usize = 64;
    const OFF_PTI_RESIDENT_SIZE: usize = 136 + 8;
    const OFF_PTI_THREADNUM: usize = 136 + 84;

    #[link(name = "proc")]
    unsafe extern "C" {
        fn proc_listallpids(buffer: *mut c_void, buffersize: c_int) -> c_int;
        fn proc_pidinfo(
            pid: c_int,
            flavor: c_int,
            arg: u64,
            buffer: *mut c_void,
            buffersize: c_int,
        ) -> c_int;
        fn proc_pidpath(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
    }

    fn read_u32(buf: &[u8; SIZEOF_PROC_TASKALLINFO], off: usize) -> u32 {
        u32::from_ne_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    fn read_i32(buf: &[u8; SIZEOF_PROC_TASKALLINFO], off: usize) -> i32 {
        i32::from_ne_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    }

    fn read_u64(buf: &[u8; SIZEOF_PROC_TASKALLINFO], off: usize) -> u64 {
        u64::from_ne_bytes([
            buf[off],
            buf[off + 1],
            buf[off + 2],
            buf[off + 3],
            buf[off + 4],
            buf[off + 5],
            buf[off + 6],
            buf[off + 7],
        ])
    }

    fn read_cstr_slice(slice: &[u8]) -> Option<String> {
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        if end == 0 {
            return None;
        }
        let s = String::from_utf8_lossy(&slice[..end]).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    fn read_command_line(pid: c_int) -> Option<String> {
        const CTL_KERN: c_int = 1;
        const KERN_PROCARGS2: c_int = 49;
        let mut mib = [CTL_KERN, KERN_PROCARGS2, pid];
        let mut size: libc::size_t = 0;
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                mib.len() as u32,
                std::ptr::null_mut(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || size < 4 {
            return None;
        }
        let cap = size.min(64 * 1024);
        let mut buf = vec![0u8; cap];
        let mut len = cap;
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                mib.len() as u32,
                buf.as_mut_ptr() as *mut c_void,
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || len < 4 {
            return None;
        }
        let argc = i32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]);
        if argc <= 0 {
            return None;
        }
        let data = &buf[4..len];
        // Skip exec_path (NUL-terminated) and any padding NUL bytes
        let exec_end = data.iter().position(|&b| b == 0)?;
        let mut pos = exec_end;
        while pos < data.len() && data[pos] == 0 {
            pos += 1;
        }
        let mut args = Vec::new();
        for _ in 0..argc {
            if pos >= data.len() {
                break;
            }
            let rel_end = data[pos..]
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(data.len() - pos);
            let arg = String::from_utf8_lossy(&data[pos..pos + rel_end]).to_string();
            if !arg.is_empty() {
                args.push(arg);
            }
            pos += rel_end + 1;
        }
        if args.is_empty() {
            None
        } else {
            Some(args.join(" "))
        }
    }

    let current_uid = unsafe { libc::getuid() };
    let self_pid = std::process::id() as i32;

    let mut pids = vec![0i32; 8192];
    let count = unsafe {
        proc_listallpids(
            pids.as_mut_ptr() as *mut c_void,
            (pids.len() * std::mem::size_of::<i32>()) as c_int,
        )
    };
    if count <= 0 {
        return Ok(Vec::new());
    }
    pids.truncate(count as usize);

    let mut path_buf = vec![0u8; PROC_PIDPATHINFO_MAXSIZE as usize];
    let mut results = Vec::new();

    for pid in pids {
        if pid <= 1 || pid == self_pid {
            continue;
        }
        let mut info_buf = [0u8; SIZEOF_PROC_TASKALLINFO];
        let ret = unsafe {
            proc_pidinfo(
                pid,
                PROC_PIDTASKALLINFO,
                0,
                info_buf.as_mut_ptr() as *mut c_void,
                SIZEOF_PROC_TASKALLINFO as c_int,
            )
        };
        if ret < SIZEOF_PROC_TASKALLINFO as c_int {
            continue;
        }

        let uid = read_u32(&info_buf, OFF_PBI_UID);
        if uid != current_uid {
            continue;
        }

        let ppid = read_u32(&info_buf, OFF_PBI_PPID) as i32;
        let rss_bytes = read_u64(&info_buf, OFF_PTI_RESIDENT_SIZE);
        let threads = read_i32(&info_buf, OFF_PTI_THREADNUM);

        let command_path = unsafe {
            let n = proc_pidpath(
                pid,
                path_buf.as_mut_ptr() as *mut c_void,
                PROC_PIDPATHINFO_MAXSIZE,
            );
            if n > 0 {
                let s = CStr::from_ptr(path_buf.as_ptr() as *const i8)
                    .to_string_lossy()
                    .to_string();
                if s.is_empty() { None } else { Some(s) }
            } else {
                None
            }
        };

        let name = read_cstr_slice(&info_buf[OFF_PBI_NAME..OFF_PBI_NAME + 32])
            .or_else(|| read_cstr_slice(&info_buf[OFF_PBI_COMM..OFF_PBI_COMM + 16]))
            .or_else(|| {
                command_path.as_deref().and_then(|p| {
                    std::path::Path::new(p)
                        .file_name()
                        .and_then(|f| f.to_str())
                        .map(str::to_string)
                })
            })
            .unwrap_or_else(|| format!("pid-{pid}"));

        let command_line = read_command_line(pid);

        results.push(RunningProcessInfo {
            pid,
            ppid,
            uid,
            name,
            rss_bytes,
            threads,
            command_path,
            command_line,
        });
    }

    results.sort_by(|a, b| {
        b.rss_bytes
            .cmp(&a.rss_bytes)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    Ok(results)
}

#[cfg(not(target_os = "macos"))]
pub fn scan_running_processes() -> Result<Vec<RunningProcessInfo>> {
    Ok(Vec::new())
}

/// Sends SIGTERM (Enter) or SIGKILL (⌘↵) to a process.
pub fn terminate_process(pid: i32, force: bool) -> Result<()> {
    if pid <= 1 {
        return Err(anyhow!("refusing to terminate system pid {pid}"));
    }
    let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
    let rc = unsafe { libc::kill(pid, sig) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        return Err(anyhow!("kill({pid}, {sig}) failed: {err}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn libproc_detects_bound_listening_port() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let found = scan_listening_ports(Some(port)).unwrap();
        assert!(
            found
                .iter()
                .any(|p| p.port == port && p.pid == std::process::id() as i32 && p.address == "127.0.0.1"),
            "expected to find current process listening on 127.0.0.1:{port}, got {:?}",
            found
        );
        drop(listener);
    }

    #[test]
    fn libproc_scans_and_terminates_spawned_child() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("60")
            .spawn()
            .expect("spawn /bin/sleep");
        let child_pid = child.id() as i32;

        let procs = scan_running_processes().expect("scan_running_processes");
        let self_pid = std::process::id() as i32;
        assert!(
            !procs.iter().any(|p| p.pid == self_pid || p.pid <= 1),
            "scan must exclude self and system pids <= 1"
        );
        let found = procs
            .iter()
            .find(|p| p.pid == child_pid)
            .expect("expected spawned sleep process in running process list");
        assert_eq!(found.ppid, self_pid);
        assert!(
            found.name.to_ascii_lowercase().contains("sleep"),
            "unexpected process name: {}",
            found.name
        );

        terminate_process(child_pid, false).expect("SIGTERM child");
        let status = child.wait().expect("reap child");
        assert!(!status.success());
    }
}
