use std::{
    env,
    ffi::OsString,
    fs::OpenOptions,
    io::{self, Write},
    os::windows::{
        ffi::OsStringExt,
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{ERROR_PIPE_BUSY, FILETIME, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Pipes::GetNamedPipeServerProcessId,
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        },
    },
};

fn session(pid: u32) -> io::Result<u32> {
    let mut id = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut id) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(id)
}

pub fn refresh(tags: &Path) -> io::Result<&'static str> {
    let username = env::var("USERNAME").map_err(io::Error::other)?;
    let local = env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("Нет LOCALAPPDATA"))?;
    let exe = PathBuf::from(local).join("rustyfiles/current/rustyfiles.exe");
    let pipe = format!(r"\\.\pipe\rustyfiles-search-{username}");
    let updated = tags.metadata()?.last_write_time();
    refresh_instance(&pipe, &exe, updated)
}

fn refresh_instance(pipe: &str, exe: &Path, updated: u64) -> io::Result<&'static str> {
    let mut retries = 10;
    let mut channel = loop {
        match OpenOptions::new().write(true).open(pipe) {
            Ok(file) => break file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok("RustyFiles не запущен. Метки появятся при открытии.")
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && retries > 0 => {
                retries -= 1;
                thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e),
        }
    };
    let mut pid = 0;
    if unsafe { GetNamedPipeServerProcessId(channel.as_raw_handle(), &mut pid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if session(pid)? != session(std::process::id())? {
        return Err(io::Error::other("Другая сессия Windows"));
    }
    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // Keep the original process handle until it exits, even if its PID gets reused.
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(raw, 0, path.as_mut_ptr(), &mut length) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let actual = PathBuf::from(OsString::from_wide(&path[..length as usize]));
    if actual.canonicalize()? != exe.canonicalize()? {
        return Err(io::Error::other("Другой экземпляр RustyFiles"));
    }
    let mut times = [FILETIME::default(); 4];
    let [start, end, kernel, user] = &mut times;
    if unsafe { GetProcessTimes(raw, start, end, kernel, user) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let started = ((start.dwHighDateTime as u64) << 32) | start.dwLowDateTime as u64;
    if started >= updated {
        return Ok("RustyFiles уже загрузил актуальные метки.");
    }
    // RustyFiles 1.3.3: search_pipe::ask_quit saves the session and exits even in tray mode.
    channel.write_all(b"\x01quit\n")?;
    drop(channel);
    match unsafe { WaitForSingleObject(process.as_raw_handle(), 30000) } {
        WAIT_OBJECT_0 => {}
        WAIT_TIMEOUT => return Err(io::Error::other("RustyFiles ещё завершает работу")),
        _ => return Err(io::Error::last_os_error()),
    }
    drop(process);
    Command::new(exe).spawn()?;
    Ok("RustyFiles перезапущен.")
}
