// SPDX-License-Identifier: GPL-3.0-only
//! Linux-PAM. The real uid determines the only account that may unlock.
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    ptr,
};
use zeroize::Zeroizing;

pub struct User {
    pub login: CString,
    pub name: String,
}
pub fn user() -> Option<User> {
    // SAFETY: getpwuid_r writes to caller-owned storage. Copy strings before it drops.
    unsafe {
        let uid = libc::getuid();
        if uid == 0 || uid != libc::geteuid() {
            return None;
        }
        let mut buf = [0i8; 16384];
        let mut pwd = std::mem::zeroed();
        let mut out = ptr::null_mut();
        if libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut out) != 0
            || out.is_null()
            || pwd.pw_name.is_null()
        {
            return None;
        }
        let login = CStr::from_ptr(pwd.pw_name).to_owned();
        let name = if pwd.pw_gecos.is_null() {
            String::new()
        } else {
            CStr::from_ptr(pwd.pw_gecos)
                .to_string_lossy()
                .split(',')
                .next()?
                .trim()
                .to_owned()
        };
        let name = if name.is_empty() {
            login.to_str().ok()?.to_string()
        } else {
            name
        };
        Some(User { login, name })
    }
}
#[repr(C)]
struct Prompt {
    style: c_int,
    text: *const c_char,
}
#[repr(C)]
struct Response {
    answer: *mut c_char,
    code: c_int,
}
#[repr(C)]
struct Conversation {
    reply:
        unsafe extern "C" fn(c_int, *const *const Prompt, *mut *mut Response, *mut c_void) -> c_int,
    data: *mut c_void,
}
#[link(name = "libpam.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conv: *const Conversation,
        pamh: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_get_item(pamh: *mut c_void, item: c_int, value: *mut *const c_void) -> c_int;
    fn pam_acct_mgmt(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(pamh: *mut c_void, status: c_int) -> c_int;
    #[cfg(test)]
    fn pam_start_confdir(
        service: *const c_char,
        user: *const c_char,
        conv: *const Conversation,
        confdir: *const c_char,
        pamh: *mut *mut c_void,
    ) -> c_int;
}
struct Input {
    secret: Zeroizing<String>,
    sent: bool,
}
const CONV_ERR: c_int = 19;
const DISALLOW_NULL: c_int = 1;
const PAM_USER: c_int = 2;

// PAM owns successful responses. Only respond to a single hidden prompt.
// A second factor, a visible prompt, or an unknown message must fail closed.
unsafe extern "C" fn reply(
    n: c_int,
    p: *const *const Prompt,
    result: *mut *mut Response,
    ctx: *mut c_void,
) -> c_int {
    if !(1..=32).contains(&n) || p.is_null() || result.is_null() || ctx.is_null() {
        return CONV_ERR;
    }
    // SAFETY: Linux-PAM supplies n message pointers. ctx lives through pam_end.
    unsafe {
        *result = ptr::null_mut();
        let state = &mut *ctx.cast::<Input>();
        let mut prompt = None;
        for i in 0..n as usize {
            let m = *p.add(i);
            if m.is_null() {
                return CONV_ERR;
            }
            match (*m).style {
                1 if !state.sent && prompt.is_none() => prompt = Some(i),
                3 | 4 => (),
                _ => return CONV_ERR,
            }
        }
        let a = libc::calloc(n as usize, size_of::<Response>()).cast::<Response>();
        if a.is_null() {
            return CONV_ERR;
        }
        if let Some(i) = prompt {
            let len = state.secret.len();
            let data = libc::calloc(len + 1, 1).cast::<u8>();
            if data.is_null() {
                libc::free(a.cast());
                return CONV_ERR;
            }
            ptr::copy_nonoverlapping(state.secret.as_ptr(), data, len);
            (*a.add(i)).answer = data.cast();
            state.sent = true;
        }
        *result = a;
    }
    0
}
pub fn verify(secret: Zeroizing<String>) -> bool {
    let Some(account) = user() else { return false };
    if secret.is_empty() || secret.as_bytes().contains(&0) {
        return false;
    }
    let mut state = Input {
        secret,
        sent: false,
    };
    let conv = Conversation {
        reply,
        data: ptr::from_mut(&mut state).cast(),
    };
    let mut handle = ptr::null_mut();
    // SAFETY: PAM borrows the stable login and conversation for this synchronous transaction.
    unsafe {
        if pam_start(
            c"cosmic-greeter".as_ptr(),
            account.login.as_ptr(),
            &conv,
            &mut handle,
        ) != 0
        {
            return false;
        }
        finish(handle, &account.login)
    }
}
unsafe fn finish(handle: *mut c_void, user: &CStr) -> bool {
    if handle.is_null() {
        return false;
    }
    // SAFETY: handle is a successful pam_start result. End it exactly once.
    unsafe {
        let mut status = pam_authenticate(handle, DISALLOW_NULL);
        if status == 0 {
            status = pam_acct_mgmt(handle, DISALLOW_NULL)
        }
        let mut ptr = ptr::null();
        let same = status == 0
            && pam_get_item(handle, PAM_USER, &mut ptr) == 0
            && !ptr.is_null()
            && CStr::from_ptr(ptr.cast()) == user;
        pam_end(handle, status) == 0 && same
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_hidden_prompt() {
        let mut input = Input {
            secret: Zeroizing::new("example".into()),
            sent: false,
        };
        let ctx = ptr::from_mut(&mut input).cast();
        let hidden = Prompt {
            style: 1,
            text: ptr::null(),
        };
        let visible = Prompt {
            style: 2,
            text: ptr::null(),
        };
        let mut result = ptr::null_mut();
        unsafe {
            assert_eq!(
                reply(1, &ptr::from_ref(&visible), &mut result, ctx),
                CONV_ERR
            );
            assert!(result.is_null());
            assert_eq!(reply(1, &ptr::from_ref(&hidden), &mut result, ctx), 0);
            assert_eq!(CStr::from_ptr((*result).answer), c"example");
            libc::free((*result).answer.cast());
            libc::free(result.cast());
            assert_eq!(
                reply(1, &ptr::from_ref(&hidden), &mut result, ctx),
                CONV_ERR
            );
            assert!(result.is_null());
        }
    }
    #[test]
    fn pam_requires_both_steps() {
        let root = tempfile::tempdir().unwrap();
        let dir = CString::new(root.path().as_os_str().as_encoded_bytes()).unwrap();
        for (auth, account, ok) in [
            ("deny", "permit", false),
            ("permit", "deny", false),
            ("permit", "permit", true),
        ] {
            std::fs::write(
                root.path().join("test"),
                format!("auth required pam_{auth}.so\naccount required pam_{account}.so\n"),
            )
            .unwrap();
            let mut handle = ptr::null_mut();
            let conv = Conversation {
                reply,
                data: ptr::null_mut(),
            };
            // Test-only service, no real passwords, no system PAM configuration.
            unsafe {
                assert_eq!(
                    pam_start_confdir(
                        c"test".as_ptr(),
                        c"dummy".as_ptr(),
                        &conv,
                        dir.as_ptr(),
                        &mut handle
                    ),
                    0
                );
                assert_eq!(finish(handle, c"dummy"), ok)
            }
        }
    }
}
