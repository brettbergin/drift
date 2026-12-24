//! Directories for the assistant's history, task journal and temporary
//! copies. A protected inheritable DACL is part of CreateDirectoryW.
//! Check the owner and every grant before reusing an existing location.
use std::{
    ffi::c_void,
    fs, io,
    mem::size_of,
    os::windows::{
        ffi::OsStrExt,
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null_mut, read_unaligned},
};

type Ptr = *mut c_void;

#[repr(C)]
struct Attributes {
    length: u32,
    descriptor: Ptr,
    inherit: i32,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        attributes: *const Attributes,
        disposition: u32,
        flags: u32,
        template: Ptr,
    ) -> Ptr;
    fn GetCurrentProcess() -> Ptr;
    fn LocalFree(p: Ptr) -> Ptr;
    fn CreateDirectoryW(name: *const u16, attrs: *const Attributes) -> i32;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(p: Ptr, access: u32, token: *mut Ptr) -> i32;
    fn GetTokenInformation(token: Ptr, class: u32, buf: Ptr, size: u32, needed: *mut u32) -> i32;
    fn ConvertSidToStringSidW(sid: Ptr, out: *mut Ptr) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        text: *const u16,
        version: u32,
        sd: *mut Ptr,
        size: *mut u32,
    ) -> i32;
    fn GetNamedSecurityInfoW(
        name: *const u16,
        kind: u32,
        info: u32,
        owner: *mut Ptr,
        group: *mut Ptr,
        dacl: *mut Ptr,
        sacl: *mut Ptr,
        sd: *mut Ptr,
    ) -> u32;
    fn GetAce(acl: Ptr, index: u32, ace: *mut Ptr) -> i32;
    fn EqualSid(a: Ptr, b: Ptr) -> i32;
    fn IsWellKnownSid(sid: Ptr, kind: i32) -> i32;
    fn IsValidSid(sid: Ptr) -> i32;
}
struct Local(Ptr);
impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: allocated by one of the security APIs below.
        unsafe {
            LocalFree(self.0);
        }
    }
}
fn checked(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn user_sid() -> io::Result<Vec<usize>> {
    let mut token = null_mut();
    // SAFETY: TOKEN_QUERY on our process. TOKEN_USER and its pointed-to
    // SID stay in this aligned buffer even after closing the token handle.
    unsafe {
        checked(OpenProcessToken(GetCurrentProcess(), 8, &mut token))?;
        let token = OwnedHandle::from_raw_handle(token);
        let mut buf = vec![0usize; 128];
        let mut size = 0;
        checked(GetTokenInformation(
            token.as_raw_handle(),
            1,
            buf.as_mut_ptr().cast(),
            (buf.len() * size_of::<usize>()) as u32,
            &mut size,
        ))?;
        Ok(buf)
    }
}
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
    if name.contains(&0) || !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    name.push(0);
    Ok(name)
}
fn protected<T>(f: impl FnOnce(&Attributes) -> io::Result<T>) -> io::Result<T> {
    let token = user_sid()?;
    let mut text = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: the user SID, descriptor and string remain alive throughout
    // creation. OI and CI propagate the grants to files and folders.
    unsafe {
        checked(ConvertSidToStringSidW(token[0] as Ptr, &mut text))?;
        let sid = Local(text);
        // An elevated token's default owner can be a group. Set the
        // same user SID we require on reopen, even on the first create.
        let mut sddl: Vec<u16> = "O:".encode_utf16().collect();
        let start = sddl.len();
        let mut p = sid.0.cast::<u16>();
        while *p != 0 {
            sddl.push(*p);
            p = p.add(1);
        }
        let owner = start..sddl.len();
        sddl.extend("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;".encode_utf16());
        sddl.extend_from_within(owner);
        sddl.extend([b')' as u16, 0]);
        checked(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            null_mut(),
        ))?;
        let sd = Local(descriptor);
        let attributes = Attributes {
            length: size_of::<Attributes>() as u32,
            descriptor: sd.0,
            inherit: 0,
        };
        f(&attributes)
    }
}
fn check(path: &Path, dir: bool) -> io::Result<()> {
    let meta = path.symlink_metadata()?;
    let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
    if meta.file_attributes() & 0x400 != 0
        || if dir {
            !meta.is_dir()
        } else {
            !meta.is_file() || super::identity(path)?.2 != 1
        }
    {
        return Err(denied());
    }
    let name = wide(path)?;
    let token = user_sid()?;
    let user = token[0] as Ptr;
    let (mut owner, mut acl, mut sd) = (null_mut(), null_mut(), null_mut());
    // SAFETY: GetNamedSecurityInfoW returns pointers within one descriptor.
    // ACL.AceCount follows its first four bytes. An ACCESS_ALLOWED_ACE
    // starts with a four-byte header and a four-byte mask, then the SID.
    unsafe {
        let status = GetNamedSecurityInfoW(
            name.as_ptr(),
            1,
            5,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut sd,
        );
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let _descriptor = Local(sd);
        if owner.is_null() || EqualSid(owner, user) == 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Private state must belong to the current user.",
            ));
        }
        if acl.is_null() {
            return Err(denied());
        }
        let count = read_unaligned(acl.byte_add(4).cast::<u16>());
        let mut own = false;
        let mut inherited = false;
        for index in 0..u32::from(count) {
            let mut ace = null_mut();
            checked(GetAce(acl, index, &mut ace))?;
            if *ace.cast::<u8>() != 0
                || read_unaligned(ace.byte_add(2).cast::<u16>()) < 16
                || IsValidSid(ace.byte_add(8)) == 0
            {
                return Err(denied());
            }
            // WinLocalSystemSid. No other account may read the data.
            if IsWellKnownSid(ace.byte_add(8), 22) != 0 {
                continue;
            }
            if EqualSid(ace.byte_add(8), user) == 0 {
                return Err(denied());
            }
            own = true;
            inherited |= *ace.byte_add(1).cast::<u8>() & 3 == 3;
        }
        if !own || (dir && !inherited) {
            return Err(denied());
        }
    }
    Ok(())
}

/// Create a private directory, optionally accepting a previously protected one.
/// # Errors
/// Refuse linked paths, other owners, additional grants and unavailable ACLs.
pub fn directory(path: &Path, reuse: bool) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    if parent.symlink_metadata()?.file_attributes() & 0x400 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let name = wide(path)?;
    // SAFETY: both pointers remain valid until creation returns.
    match protected(|attrs| unsafe { checked(CreateDirectoryW(name.as_ptr(), attrs)) }) {
        Err(e) if reuse && e.kind() == io::ErrorKind::AlreadyExists => (),
        result => result?,
    }
    check(path, true)
}

/// Verify a private file before it is read, written or used for a lock.
/// # Errors
/// Refuse reparse points, multiple links, other owners and additional grants.
pub fn file(path: &Path) -> io::Result<()> {
    check(path, false)
}

/// Atomically create a new private file. Never adopt an existing file.
/// # Errors
/// Refuse existing files, missing permissions or unsupported filesystems.
pub fn create_file(path: &Path) -> io::Result<fs::File> {
    let name = wide(path)?;
    let handle = protected(|attrs| {
        // SAFETY: the descriptor outlives CreateFileW. CREATE_NEW fails
        // for an existing file. Only a valid, owned handle is returned.
        unsafe {
            let raw = CreateFileW(name.as_ptr(), 0x4000_0000, 7, attrs, 1, 128, null_mut());
            if raw as isize == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(fs::File::from_raw_handle(raw))
        }
    })?;
    file(path)?;
    Ok(handle)
}

/// Open an instance of a nonblocking, local-only Drift control pipe.
/// The owner + SYSTEM ACL is applied before the name becomes visible.
///
/// # Errors
/// Fails if the suffix is invalid, the first instance is already in use,
/// or Windows cannot protect or create the pipe.
pub fn control_pipe(suffix: &str, first: bool) -> io::Result<fs::File> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(
            name: *const u16,
            access: u32,
            mode: u32,
            count: u32,
            output: u32,
            input: u32,
            timeout: u32,
            security: *const Attributes,
        ) -> Ptr;
    }
    if suffix.is_empty()
        || suffix.len() > 128
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let name: Vec<_> = format!(r"\\.\pipe\drift-{suffix}")
        .encode_utf16()
        .chain([0])
        .collect();
    const DUPLEX: u32 = 3;
    const FIRST: u32 = 0x0008_0000;
    const NOWAIT: u32 = 1;
    const REJECT_REMOTE: u32 = 8;
    protected(|attrs| {
        // SAFETY: name is nul-terminated and both borrows outlive creation.
        // A successful, non-inheritable handle is transferred to File once.
        unsafe {
            let handle = CreateNamedPipeW(
                name.as_ptr(),
                DUPLEX | if first { FIRST } else { 0 },
                NOWAIT | REJECT_REMOTE,
                32,
                65536,
                65536,
                0,
                attrs,
            );
            if handle as isize == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(fs::File::from_raw_handle(handle))
        }
    })
}
