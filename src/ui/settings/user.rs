//! Settings I/O runs with the invoking user's filesystem credentials on macOS.

use std::{
    env,
    ffi::{CStr, OsStr},
    io,
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt as _,
    path::PathBuf,
    ptr, thread,
};

#[derive(Clone, Copy)]
pub(super) enum FileUser {
    Current,
    Invoker(libc::uid_t, libc::gid_t),
}

// Darwin's per-thread credential API, declared by <unistd.h>. It replaces the
// thread's UID and group credentials without altering other threads.
unsafe extern "C" {
    fn pthread_setugid_np(uid: libc::uid_t, gid: libc::gid_t) -> libc::c_int;
}

impl FileUser {
    pub(super) fn resolve() -> io::Result<(Self, Option<PathBuf>)> {
        // SAFETY: geteuid has no preconditions.
        if unsafe { libc::geteuid() } != 0 {
            return Ok((Self::Current, env::home_dir()));
        }
        // SAFETY: getuid has no preconditions.
        let real_uid = unsafe { libc::getuid() };
        // A setuid launch identifies the caller by real UID, not by an
        // environment variable it controls. sudo sets both process UIDs to
        // root, and supplies SUDO_UID for the invoking account.
        let uid = if real_uid == 0 {
            invoking_uid(real_uid, env::var("SUDO_UID").ok().as_deref())?
        } else {
            invoking_uid(real_uid, None)?
        };
        let (gid, home) = account(uid)?;
        Ok((Self::Invoker(uid, gid), Some(home)))
    }

    pub(super) fn with_credentials<T: Send + 'static>(
        self,
        operation: impl FnOnce() -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        match self {
            Self::Current => operation(),
            // A fresh thread keeps the changed identity until it exits. In
            // particular, it can never leak back onto an async worker pool.
            Self::Invoker(uid, gid) => thread::Builder::new()
                .name("pumas-settings".into())
                .spawn(move || {
                    // SAFETY: only called on this new thread with numeric IDs
                    // from the invoking account. Never continue as root on error.
                    match unsafe { pthread_setugid_np(uid, gid) } {
                        0 => operation(),
                        -1 => Err(io::Error::last_os_error()),
                        code => Err(io::Error::from_raw_os_error(code)),
                    }
                })?
                .join()
                .map_err(|_| io::Error::other("settings worker panicked"))?,
        }
    }
}

fn invoking_uid(real_uid: libc::uid_t, sudo_uid: Option<&str>) -> io::Result<libc::uid_t> {
    let candidate = if real_uid != 0 {
        Some(real_uid)
    } else {
        sudo_uid.and_then(|value| value.parse().ok())
    };
    candidate
        .filter(|&uid| uid != 0 && uid != libc::uid_t::MAX)
        .ok_or_else(|| io::Error::other("no non-root invoking user"))
}

fn account(uid: libc::uid_t) -> io::Result<(libc::gid_t, PathBuf)> {
    let mut buffer = vec![0u8; 4096];
    loop {
        let mut pwd = MaybeUninit::<libc::passwd>::uninit();
        let mut result = ptr::null_mut();
        // SAFETY: all output pointers are writable and the buffer length is
        // correct. `result` points to `pwd` only after a successful lookup.
        let code = unsafe {
            libc::getpwuid_r(
                uid,
                pwd.as_mut_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                &raw mut result,
            )
        };
        match code {
            libc::ERANGE if buffer.len() < 1024 * 1024 => buffer.resize(buffer.len() * 2, 0),
            0 if !result.is_null() => {
                // SAFETY: success with a non-null result initialized pwd. The
                // home string points into the live buffer; copy it out now.
                let pwd = unsafe { pwd.assume_init() };
                if pwd.pw_dir.is_null() || pwd.pw_gid == libc::gid_t::MAX {
                    return Err(io::Error::other(
                        "invoking user has an incomplete account record",
                    ));
                }
                // SAFETY: getpwuid_r returned a NUL-terminated home string.
                let home = unsafe { CStr::from_ptr(pwd.pw_dir) };
                return Ok((pwd.pw_gid, OsStr::from_bytes(home.to_bytes()).into()));
            }
            0 => return Err(io::Error::other("invoking user not found")),
            _ => return Err(io::Error::from_raw_os_error(code)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sudo_identity_requires_a_non_root_uid() {
        for value in [None, Some(""), Some("root"), Some("0"), Some("4294967295")] {
            assert!(invoking_uid(0, value).is_err());
        }
        assert_eq!(invoking_uid(0, Some("501")).unwrap(), 501);
    }

    #[test]
    fn setuid_identity_ignores_sudo_uid() {
        assert_eq!(invoking_uid(502, Some("501")).unwrap(), 502);
        assert_eq!(invoking_uid(502, None).unwrap(), 502);
    }
}
