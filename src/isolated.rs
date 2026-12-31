//! Windows boundary for HTML conversion. No inherited environment or arbitrary handles.
use crate::{
    html::{self, Block},
    language::Language,
};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::{
    ffi::OsStrExt,
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Security::{
        FreeSid, GetTokenInformation,
        Isolation::{CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName},
        SECURITY_CAPABILITIES, TOKEN_QUERY, TokenIsAppContainer,
    },
    System::{
        Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
        JobObjects::*,
        Pipes::CreatePipe,
        Threading::*,
    },
};

const LIMIT: usize = crate::inline::MAX_BYTES;

struct Sid(*mut std::ffi::c_void);
impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: only constructed for a SID allocated by userenv.
        unsafe {
            FreeSid(self.0);
        }
    }
}
struct Attributes(Vec<usize>);
impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: buffer is initialized once and never resized.
        unsafe {
            DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast());
        }
    }
}
fn pipe() -> Option<(File, File)> {
    let (mut r, mut w) = (null_mut(), null_mut());
    // SAFETY: successful CreatePipe transfers two distinct owned handles.
    unsafe {
        if CreatePipe(&mut r, &mut w, null(), 0) == 0 {
            return None;
        }
        Some((File::from_raw_handle(r), File::from_raw_handle(w)))
    }
}

fn sandboxed() -> bool {
    let mut raw = null_mut();
    let (mut app, mut returned, mut in_job) = (0u32, 0u32, 0i32);
    // SAFETY: use an owned query-only process token and a DWORD-sized output.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) == 0 {
            return false;
        }
        let token = OwnedHandle::from_raw_handle(raw);
        GetTokenInformation(
            token.as_raw_handle(),
            TokenIsAppContainer,
            (&raw mut app).cast(),
            4,
            &mut returned,
        ) != 0
            && app == 1
            && IsProcessInJob(GetCurrentProcess(), null_mut(), &mut in_job) != 0
            && in_job != 0
    }
}

const DECODE_REJECTED: u8 = 2;
const REJECTED_STAGE: i32 = 23;

pub fn worker() -> u8 {
    if !sandboxed() {
        return 1;
    }
    std::panic::set_hook(Box::new(|_| {}));
    // Windows GUI applications may not have Rust console streams. Use only the inherited pipes.
    // SAFETY: this dedicated worker owns these distinct handles until it exits.
    let (reader, mut writer) = unsafe {
        let r = GetStdHandle(STD_INPUT_HANDLE);
        let w = GetStdHandle(STD_OUTPUT_HANDLE);
        if r == w
            || [r, w]
                .iter()
                .any(|h| h.is_null() || *h == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE)
        {
            return 1;
        }
        (File::from_raw_handle(r), File::from_raw_handle(w))
    };
    let mut data = Vec::new();
    if reader
        .take((LIMIT + 6) as u64)
        .read_to_end(&mut data)
        .is_err()
        || data.len() > LIMIT + 5
    {
        return 1;
    }
    let Some((&lang, bytes)) = data.split_first() else {
        return 1;
    };
    if matches!(lang, crate::inline::PNG | crate::inline::JPEG) && bytes.len() >= 4 {
        let remaining = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        let Some(frame) = crate::inline::decode(lang, &bytes[4..], remaining) else {
            return DECODE_REJECTED;
        };
        return u8::from(writer.write_all(&frame).is_err());
    }
    if lang > 1 || bytes.len() > LIMIT {
        return 1;
    }
    let Ok(input) = std::str::from_utf8(bytes) else {
        return 1;
    };
    let blocks = html::convert(
        input,
        if lang == 0 {
            Language::Cs
        } else {
            Language::En
        },
    );
    let Ok(output) = serde_json::to_vec(&blocks) else {
        return 1;
    };
    u8::from(output.len() > LIMIT || writer.write_all(&output).is_err())
}

pub fn read(input: String, lang: Language) -> Option<Vec<Block>> {
    project(input, lang, &mut 0)
}
pub fn probe() -> i32 {
    use crate::inline::{JPEG, PNG, TOTAL, jpeg_sample, sample};
    let mut stage = 10;
    for (base, kind, input, w, h) in [
        (100, PNG, sample(), 144, 48),
        (200, JPEG, jpeg_sample(), 4, 3),
    ] {
        let Some(frame) = checked_picture(kind, input, TOTAL, &mut stage) else {
            return base + stage;
        };
        if (frame.width, frame.height) != (w, h) || frame.cost != (w * h * 4) as usize {
            return base + 26;
        }
    }
    // A timeout, failed launch, or parent-side rejection does not establish
    // that the isolated decoder itself enforced its type or byte budget.
    for (base, kind, budget) in [(300, JPEG, TOTAL), (400, PNG, 144 * 48 * 4 - 1)] {
        if checked_picture(kind, sample(), budget, &mut stage).is_some() {
            return base + 27;
        }
        if stage != REJECTED_STAGE {
            return base + stage;
        }
    }
    for (index, input) in html::safety::SAMPLES.iter().enumerate() {
        let Some(blocks) = project((*input).to_owned(), Language::En, &mut stage) else {
            return stage;
        };
        if !html::safety::passes(index, &blocks, Language::En) {
            return 30 + index as i32;
        }
    }
    0
}
fn project(input: String, lang: Language, stage: &mut i32) -> Option<Vec<Block>> {
    let data = exchange(input.into_bytes(), u8::from(lang == Language::En), 0, stage)?;
    let mut blocks: Vec<Block> = serde_json::from_slice(&data).ok()?;
    *stage = 19;
    html::validate(&mut blocks).then(|| html::newsletter(blocks, lang))
}
pub(crate) fn picture(
    kind: u8,
    bytes: Vec<u8>,
    remaining: usize,
) -> Option<crate::inline::Picture> {
    checked_picture(kind, bytes, remaining, &mut 0)
}
fn checked_picture(
    kind: u8,
    bytes: Vec<u8>,
    remaining: usize,
    stage: &mut i32,
) -> Option<crate::inline::Picture> {
    *stage = 10;
    if !matches!(kind, crate::inline::PNG | crate::inline::JPEG) || remaining > crate::inline::TOTAL
    {
        return None;
    }
    let raw = exchange(bytes, kind, remaining, stage)?;
    *stage = 25;
    crate::inline::checked(&raw, remaining)
}
fn exchange(input: Vec<u8>, kind: u8, remaining: usize, stage: &mut i32) -> Option<Vec<u8>> {
    *stage = 10;
    let output_limit = if kind < 2 {
        LIMIT
    } else {
        crate::inline::RAW_LIMIT.min(remaining + 9)
    };
    if input.is_empty() || input.len() > LIMIT {
        return None;
    }
    let executable = std::env::current_exe().ok()?;
    let path: Vec<_> = executable.as_os_str().encode_wide().chain([0]).collect();
    let mut cmd: Vec<_> = "petr-mail.exe --convert-isolated\0"
        .encode_utf16()
        .collect();
    let sys = std::env::var("SystemRoot").ok()?;
    // Userenv needs both local and roaming profile paths to initialize an
    // AppContainer process. Never copy the caller's full environment.
    let mut env = Vec::new();
    for key in [
        "ALLUSERSPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramData",
        "ProgramFiles",
        "SystemDrive",
        "SystemRoot",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "windir",
    ] {
        if let Some(value) = std::env::var_os(key) {
            env.extend(key.encode_utf16());
            env.push(b'=' as u16);
            env.extend(value.encode_wide());
            env.push(0);
        }
    }
    env.push(0);
    let cwd: Vec<_> = format!("{sys}\\System32\0").encode_utf16().collect();
    let (child_in, mut writer) = pipe()?;
    let (reader, child_out) = pipe()?;
    let handles = [child_in.as_raw_handle(), child_out.as_raw_handle()];
    // SAFETY: the SID, job, attribute storage, handle list and command buffers
    // outlive CreateProcessW. No payload enters the child before confinement.
    let (job, process) = unsafe {
        for handle in handles {
            if SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                return None;
            }
        }
        let raw = CreateJobObjectW(null(), null());
        if raw.is_null() {
            return None;
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
            BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
                LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                    | JOB_OBJECT_LIMIT_PROCESS_MEMORY
                    | JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
                ActiveProcessLimit: 1,
                ..Default::default()
            },
            ProcessMemoryLimit: 128 * 1024 * 1024,
            ..Default::default()
        };
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        ) == 0
        {
            return None;
        }
        *stage = 11;
        let mut sid = null_mut();
        let name = windows_sys::w!("PetrMail.IsolatedReader.v1");
        // A derived SID alone does not provision the per-user sandbox.
        // Reuse the same capability-free profile across reader invocations.
        let mut status = CreateAppContainerProfile(
            name,
            windows_sys::w!("Petr Mail HTML"),
            windows_sys::w!("Petr Mail isolated document reader"),
            null(),
            0,
            &mut sid,
        );
        if status as u32 == 0x800700b7 {
            status = DeriveAppContainerSidFromAppContainerName(name, &mut sid);
        }
        if status < 0 || sid.is_null() {
            return None;
        }
        let sid = Sid(sid);
        let caps = SECURITY_CAPABILITIES {
            AppContainerSid: sid.0,
            ..Default::default()
        };
        *stage = 12;
        let mut bytes = 0;
        InitializeProcThreadAttributeList(null_mut(), 3, 0, &mut bytes);
        if bytes == 0 {
            return None;
        }
        let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        let ptr = storage.as_mut_ptr().cast();
        if InitializeProcThreadAttributeList(ptr, 3, 0, &mut bytes) == 0 {
            return None;
        }
        let _attributes = Attributes(storage);
        for (attr, value, size) in [
            (
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                (&raw const caps).cast(),
                size_of_val(&caps),
            ),
            (
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                handles.as_ptr().cast(),
                size_of_val(&handles),
            ),
            (
                PROC_THREAD_ATTRIBUTE_JOB_LIST,
                (&raw const raw).cast(),
                size_of::<HANDLE>(),
            ),
        ] {
            *stage += 1;
            if UpdateProcThreadAttribute(ptr, 0, attr as usize, value, size, null_mut(), null())
                == 0
            {
                return None;
            }
        }
        let start = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                dwFlags: STARTF_USESTDHANDLES,
                hStdInput: handles[0],
                hStdOutput: handles[1],
                hStdError: handles[1],
                ..Default::default()
            },
            lpAttributeList: ptr,
        };
        let mut info = PROCESS_INFORMATION::default();
        if CreateProcessW(
            path.as_ptr(),
            cmd.as_mut_ptr(),
            null(),
            null(),
            1,
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            env.as_ptr().cast(),
            cwd.as_ptr(),
            &start.StartupInfo,
            &mut info,
        ) == 0
        {
            *stage = 20;
            return None;
        }
        drop(OwnedHandle::from_raw_handle(info.hThread));
        (job, OwnedHandle::from_raw_handle(info.hProcess))
    };
    *stage = 16;
    drop((child_in, child_out));
    let io = std::thread::Builder::new()
        .spawn(move || {
            writer.write_all(&[kind]).ok()?;
            if kind >= 2 {
                writer.write_all(&(remaining as u32).to_le_bytes()).ok()?;
            }
            writer.write_all(&input).ok()?;
            drop(writer);
            let mut data = Vec::new();
            reader
                .take((output_limit + 1) as u64)
                .read_to_end(&mut data)
                .ok()?;
            (data.len() <= output_limit).then_some(data)
        })
        .ok()?;
    // SAFETY: the process handle remains owned through the exit-code query.
    let wait = unsafe { WaitForSingleObject(process.as_raw_handle(), 2000) };
    let mut code = 0;
    // SAFETY: code points to a writable DWORD and process is still open.
    let known = wait == WAIT_OBJECT_0
        && unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) } != 0;
    drop(job);
    if let Some(failure) = failure_stage(wait, known.then_some(code)) {
        *stage = failure;
        return None;
    }
    *stage = 18;
    io.join().ok()?
}

fn failure_stage(wait: u32, code: Option<u32>) -> Option<i32> {
    match (wait, code) {
        (WAIT_TIMEOUT, _) => Some(21),
        (WAIT_OBJECT_0, Some(0)) => None,
        (WAIT_OBJECT_0, Some(1)) => Some(17),
        (WAIT_OBJECT_0, Some(value)) if value == u32::from(DECODE_REJECTED) => Some(REJECTED_STAGE),
        (WAIT_OBJECT_0, Some(_)) => Some(24),
        _ => Some(22),
    }
}

#[test]
fn only_explicit_decoder_rejection_passes_negative_probe() {
    assert_eq!(failure_stage(WAIT_OBJECT_0, Some(0)), None);
    assert_eq!(failure_stage(WAIT_OBJECT_0, Some(2)), Some(REJECTED_STAGE));
    assert_eq!(failure_stage(WAIT_OBJECT_0, Some(1)), Some(17));
    assert_eq!(failure_stage(WAIT_OBJECT_0, Some(u32::MAX)), Some(24));
    assert_eq!(failure_stage(WAIT_OBJECT_0, None), Some(22));
    assert_eq!(failure_stage(WAIT_TIMEOUT, Some(2)), Some(21));
    assert_eq!(failure_stage(u32::MAX, Some(0)), Some(22));
}
