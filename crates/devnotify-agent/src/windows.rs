//! Windows primitives for a current-user-only local agent.

use crate::protocol::{self, Action, Request, Response};
use std::ffi::c_void;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Pipes::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

fn last_error() -> io::Error {
    io::Error::last_os_error()
}

fn context(stage: &str, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{stage}: {error}"))
}

fn owned(handle: HANDLE) -> OwnedHandle {
    // The caller has checked that the handle is valid and transfers ownership.
    unsafe { OwnedHandle::from_raw_handle(handle) }
}

fn current_sid() -> io::Result<String> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(last_error());
        }
        let _token = owned(token);
        let mut size = 0;
        GetTokenInformation(token, TokenUser, null_mut(), 0, &mut size);
        if size == 0 {
            return Err(last_error());
        }
        // TOKEN_USER contains pointers, so use pointer-aligned storage.
        let mut buffer = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        if GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &mut size,
        ) == 0
        {
            return Err(last_error());
        }
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut sid_string = null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut sid_string) == 0 {
            return Err(last_error());
        }
        let mut len = 0;
        while *sid_string.add(len) != 0 {
            len += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(sid_string, len));
        LocalFree(sid_string.cast());
        Ok(sid)
    }
}

struct SecurityDescriptor(*mut c_void);

impl SecurityDescriptor {
    fn for_user(sid: &str) -> io::Result<Self> {
        let sddl = wide(&format!("D:P(A;;GA;;;{sid})"));
        let mut descriptor = null_mut();
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                1,
                &mut descriptor,
                null_mut(),
            )
        };
        if ok == 0 {
            Err(last_error())
        } else {
            Ok(Self(descriptor))
        }
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}

fn pipe_name(sid: &str) -> String {
    format!(r"\\.\pipe\DevNotify.Agent.v1.{sid}")
}

fn acquire_instance(sid: &str, security: &SecurityDescriptor) -> io::Result<OwnedHandle> {
    let name = wide(&format!(r"Global\DevNotify.Agent.v1.{sid}"));
    let attributes = security.attributes();
    unsafe {
        let handle = CreateMutexW(&attributes, 0, name.as_ptr());
        let error = GetLastError();
        if handle.is_null() {
            return Err(io::Error::from_raw_os_error(error as i32));
        }
        let handle = owned(handle);
        if error == ERROR_ALREADY_EXISTS {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Agent already running.",
            ));
        }
        Ok(handle)
    }
}

fn create_pipe(pipe_path: &str, security: &SecurityDescriptor) -> io::Result<File> {
    let name = wide(pipe_path);
    let attributes = security.attributes();
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            8192,
            8192,
            1000,
            &attributes,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(last_error());
    }
    // Transfer the pipe handle to File for read/write and automatic cleanup.
    Ok(unsafe { File::from_raw_handle(handle) })
}

fn connect(pipe: &File) -> io::Result<()> {
    let ok = unsafe { ConnectNamedPipe(pipe.as_raw_handle(), null_mut()) };
    if ok == 0 {
        let error = unsafe { GetLastError() };
        if error != ERROR_PIPE_CONNECTED {
            return Err(io::Error::from_raw_os_error(error as i32));
        }
    }
    Ok(())
}

fn read_frame(pipe: &mut File) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut frame = Vec::new();
    let mut buffer = [0u8; 512];
    while Instant::now() < deadline {
        let mut available = 0;
        if unsafe {
            PeekNamedPipe(
                pipe.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut available,
                null_mut(),
            )
        } == 0
        {
            return Err(context("peek IPC", last_error()));
        }
        if available == 0 {
            sleep(Duration::from_millis(10));
            continue;
        }
        let count = buffer.len().min(available as usize);
        match pipe.read(&mut buffer[..count]) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                if let Some(end) = buffer[..n].iter().position(|&b| b == b'\n') {
                    frame.extend_from_slice(&buffer[..end]);
                    if frame.len() <= protocol::MAX_FRAME {
                        return Ok(frame);
                    }
                    break;
                }
                frame.extend_from_slice(&buffer[..n]);
                if frame.len() > protocol::MAX_FRAME {
                    break;
                }
            }
            Err(e) if e.raw_os_error() == Some(ERROR_NO_DATA as i32) => {
                sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(context("read IPC", e)),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid or timed out IPC frame.",
    ))
}

fn serve(sid: &str) -> io::Result<()> {
    let security = SecurityDescriptor::for_user(sid)?;
    let _instance = acquire_instance(sid, &security)?;
    let pipe = create_pipe(&pipe_name(sid), &security)?;
    serve_pipe(pipe)
}

fn serve_pipe(mut pipe: File) -> io::Result<()> {
    loop {
        match connect(&pipe) {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(ERROR_NO_DATA as i32) => {
                unsafe {
                    DisconnectNamedPipe(pipe.as_raw_handle());
                }
                continue;
            }
            Err(e) => return Err(e),
        }
        let request = read_frame(&mut pipe)
            .ok()
            .and_then(|frame| protocol::parse(&frame));
        let stop = matches!(request.as_ref().map(|r| &r.action), Some(Action::Stop));
        let response = Response {
            version: 1,
            ok: request.is_some(),
        };
        if let Ok(mut bytes) = serde_json::to_vec(&response) {
            bytes.push(b'\n');
            let _ = pipe.write_all(&bytes);
        }
        // Let the client consume the response before disconnecting. Never wait indefinitely.
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline {
            let ok = unsafe {
                PeekNamedPipe(
                    pipe.as_raw_handle(),
                    null_mut(),
                    0,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if ok == 0 {
                break;
            }
            sleep(Duration::from_millis(10));
        }
        unsafe {
            DisconnectNamedPipe(pipe.as_raw_handle());
        }
        if stop {
            return Ok(());
        }
    }
}

fn request(pipe_path: &str, action: Action) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut pipe = loop {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(pipe_path)
        {
            Ok(pipe) => break pipe,
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                    && Instant::now() < deadline =>
            {
                sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(context("open IPC", e)),
        }
    };
    let req = Request { version: 1, action };
    let mut bytes = serde_json::to_vec(&req).map_err(io::Error::other)?;
    bytes.push(b'\n');
    pipe.write_all(&bytes)
        .map_err(|e| context("write IPC", e))?;
    let frame = read_frame(&mut pipe)?;
    let response: Response = serde_json::from_slice(&frame).map_err(io::Error::other)?;
    if response.version != 1 || !response.ok {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Agent rejected the request.",
        ));
    }
    Ok(())
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "DevNotifyAgent";

struct RegistryKey(HKEY);
impl Drop for RegistryKey {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

fn run_key() -> io::Result<RegistryKey> {
    let mut key = null_mut();
    let result = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            null(),
            &mut key,
            null_mut(),
        )
    };
    if result != 0 {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    Ok(RegistryKey(key))
}

fn startup_value(key: &RegistryKey) -> io::Result<Option<String>> {
    let name = wide(RUN_VALUE);
    let mut size = 0;
    let mut kind = 0;
    let result = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            null(),
            &mut kind,
            null_mut(),
            &mut size,
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if result != 0 {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    if kind != REG_SZ || size % 2 != 0 || size > 65536 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unexpected startup value.",
        ));
    }
    let mut data = vec![0u16; size as usize / 2];
    let result = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            null(),
            &mut kind,
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result != 0 {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    while data.last() == Some(&0) {
        data.pop();
    }
    String::from_utf16(&data)
        .map(Some)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}

fn startup(install: bool) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let path = exe
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Invalid executable path."))?;
    let value = format!("\"{path}\" run");
    let key = run_key()?;
    let existing = startup_value(&key)?;
    if existing.as_ref().is_some_and(|v| v != &value) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "A different DevNotifyAgent startup entry exists.",
        ));
    }
    let name = wide(RUN_VALUE);
    if install {
        let data = wide(&value);
        let result = unsafe {
            RegSetValueExW(
                key.0,
                name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
    } else if existing.is_some() {
        let result = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
    }
    Ok(())
}

pub fn execute(command: &str) -> Result<(), String> {
    let result = match command {
        "run" => current_sid().and_then(|sid| serve(&sid)),
        "status" | "stop" => current_sid().and_then(|sid| {
            request(
                &pipe_name(&sid),
                if command == "stop" {
                    Action::Stop
                } else {
                    Action::Status
                },
            )
        }),
        "install" => startup(true),
        "uninstall" => startup(false),
        _ => unreachable!(),
    };
    result.map_err(|e| format!("DevNotify agent: {e}"))?;
    if command != "run" {
        println!("DevNotify agent: {command} succeeded.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_instance_and_ipc_lifecycle() -> io::Result<()> {
        let sid = current_sid()?;
        let security = SecurityDescriptor::for_user(&sid)?;
        // Isolated names keep tests away from the user's running agent.
        let test_id = format!("{sid}.test.{}", std::process::id());
        let _instance = acquire_instance(&test_id, &security)?;
        assert_eq!(
            acquire_instance(&test_id, &security).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        let path = pipe_name(&test_id);
        let pipe = create_pipe(&path, &security)?;
        let server = std::thread::spawn(move || serve_pipe(pipe));
        request(&path, Action::Status)?;
        request(&path, Action::Status)?;
        request(&path, Action::Stop)?;
        server.join().expect("pipe server panicked")?;
        Ok(())
    }
}
