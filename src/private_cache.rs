//! Windows boundary for the experimental local verdict database.
use std::{
    ffi::c_void,
    fs,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, GetLastError, INVALID_HANDLE_VALUE,
        LocalFree,
    },
    Security::{Authorization::*, *},
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ALL_ACCESS,
        FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW, GetFileInformationByHandle,
    },
    System::Com::CoTaskMemFree,
    System::Threading::{GetCurrentProcess, OpenProcessToken},
    UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath},
};

pub(crate) fn local_root() -> Option<PathBuf> {
    let mut path = null_mut();
    // SAFETY: null token selects the current user. The returned UTF-16
    // string is copied before releasing the shell-owned allocation.
    unsafe {
        let result = SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, null_mut(), &mut path);
        if path.is_null() {
            return None;
        }
        let root = if result >= 0 {
            let mut len = 0;
            while *path.add(len) != 0 {
                len += 1;
            }
            Some(PathBuf::from(std::ffi::OsString::from_wide(
                std::slice::from_raw_parts(path, len),
            )))
        } else {
            None
        };
        CoTaskMemFree(path.cast());
        root
    }
}

struct Local(*mut c_void);
impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: only API-owned LocalAlloc outputs are wrapped here.
        unsafe {
            LocalFree(self.0);
        }
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn create_private(path: &[u16], sid: PSID, dir: bool) -> Option<()> {
    let mut text = null_mut();
    // SAFETY: sid is backed by the live TOKEN_USER buffer in prepare.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return None;
    }
    let _string = Local(text.cast());
    let mut len = 0;
    // SAFETY: successful conversion returns a null-terminated UTF-16 SID.
    let account = unsafe {
        while *text.add(len) != 0 {
            len += 1;
        }
        String::from_utf16(std::slice::from_raw_parts(text, len)).ok()?
    };
    // Elevated tokens can default to the Administrators group as file owner.
    // Assign the user explicitly on creation. Never repair an existing ACL.
    let flags = if dir { "OICI" } else { "" };
    let sddl: Vec<_> = format!("O:{account}D:P(A;{flags};FA;;;{account})\0")
        .encode_utf16()
        .collect();
    let mut sd = null_mut();
    // SAFETY: NUL-terminated input and a valid output pointer.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            null_mut(),
        )
    } == 0
    {
        return None;
    }
    let _descriptor = Local(sd);
    let attrs = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd,
        bInheritHandle: 0,
    };
    if !dir {
        // SAFETY: terminated path, live descriptor, no template handle.
        let handle = unsafe { CreateFileW(path.as_ptr(), 0, 0, &attrs, CREATE_NEW, 0, null_mut()) };
        if handle == INVALID_HANDLE_VALUE {
            // SAFETY: read the calling thread's last error immediately.
            return (unsafe { GetLastError() } == ERROR_FILE_EXISTS).then_some(());
        }
        // SAFETY: the unique successful creation handle is owned here.
        unsafe { CloseHandle(handle) };
        return Some(());
    }
    // SAFETY: path is terminated and the descriptor lives through creation.
    if unsafe { CreateDirectoryW(path.as_ptr(), &attrs) } == 0
        && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
    {
        return None;
    }
    Some(())
}

fn verify(path: &Path, sid: PSID, dir: bool) -> Option<()> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (dir && !meta.is_dir())
        || (!dir && !meta.is_file())
    {
        return None;
    }
    if !dir {
        let file = fs::File::open(path).ok()?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: file remains open, info is a writable output buffer.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
            || info.nNumberOfLinks != 1
        {
            return None;
        }
    }
    let mut owner = null_mut();
    let mut acl = null_mut();
    let mut sd = null_mut();
    // SAFETY: all returned pointers borrow the descriptor until LocalFree.
    if unsafe {
        GetNamedSecurityInfoW(
            wide(path).as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut sd,
        )
    } != 0
    {
        return None;
    }
    let _descriptor = Local(sd);
    if owner.is_null() || acl.is_null() {
        return None;
    }
    let mut control = 0;
    let mut revision = 0;
    let mut raw = null_mut();
    // SAFETY: OS supplied a valid security descriptor, owner and ACL.
    unsafe {
        if EqualSid(owner, sid) == 0
            || (*acl).AceCount != 1
            || GetSecurityDescriptorControl(sd, &mut control, &mut revision) == 0
            || (dir && control & SE_DACL_PROTECTED == 0)
            || GetAce(acl, 0, &mut raw) == 0
            || raw.is_null()
        {
            return None;
        }
        // Only ACCESS_ALLOWED_ACE (type 0) may be interpreted as this layout.
        let header = &*raw.cast::<ACE_HEADER>();
        if header.AceType != 0 || usize::from(header.AceSize) < size_of::<ACCESS_ALLOWED_ACE>() {
            return None;
        }
        let ace = &*raw.cast::<ACCESS_ALLOWED_ACE>();
        let flags = u32::from(header.AceFlags);
        if ace.Mask != FILE_ALL_ACCESS
            || (dir && flags != (CONTAINER_INHERIT_ACE | OBJECT_INHERIT_ACE))
            || (!dir && flags & !INHERITED_ACE != 0)
            || EqualSid(std::ptr::addr_of!(ace.SidStart).cast_mut().cast(), sid) == 0
        {
            return None;
        }
    }
    Some(())
}

pub(crate) fn prepare(parent: &Path) -> Option<PathBuf> {
    use std::path::{Component, Prefix};
    if !parent.is_absolute()
        || !matches!(parent.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        || fs::symlink_metadata(parent).ok()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return None;
    }
    let drive = parent.ancestors().last()?;
    // SAFETY: the drive root is a NUL-terminated absolute path. DRIVE_FIXED = 3.
    if unsafe { GetDriveTypeW(wide(drive).as_ptr()) } != 3 {
        return None;
    }
    let mut token = null_mut();
    // SAFETY: the current process pseudo-handle is valid; close only the token.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    // Aligned for TOKEN_USER with room for the maximum SID.
    let mut buf = [0usize; 64];
    let mut used = 0;
    // SAFETY: byte count matches the writable buffer. TokenUser has no handles.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as u32,
            &mut used,
        )
    };
    unsafe {
        CloseHandle(token);
    }
    if ok == 0 {
        return None;
    }
    // SAFETY: successful TokenUser returns the SID inside buf, live until return.
    let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let root = parent.join("PetrMail-Verdicts-v1");
    create_private(&wide(&root), sid, true)?;
    verify(&root, sid, true)?;
    for item in fs::read_dir(&root).ok()? {
        let path = item.ok()?.path();
        if !matches!(
            path.file_name()?.to_str()?,
            "verdict.db" | "verdict.db-journal"
        ) {
            return None;
        }
        verify(&path, sid, false)?;
    }
    let file = root.join("verdict.db");
    create_private(&wide(&file), sid, false)?;
    verify(&file, sid, false)?;
    Some(file)
}
