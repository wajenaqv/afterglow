// Sound outputs on Windows (sound.rs decides, this does).
//
// Listing outputs and which programs have sound open is Windows' ordinary Core
// Audio. Choosing them is not: Windows has no public way to change the default
// output, or one app's, though its own Settings does both. Two interfaces
// nobody outside Microsoft documents are used here, the same ones every sound
// switcher uses: IPolicyConfig (the default) and AudioPolicyConfig (one app).
// A Windows update could change them; then `set_default` and `set_app` say so
// and nothing else breaks.

use std::ffi::c_void;

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ};
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::core::{GUID, HRESULT, HSTRING, IInspectable, IUnknown, Interface, PCWSTR, Result, h};

pub struct Device {
    pub id: String,
    pub name: String,
}

/// COM on this thread (saying so twice is harmless)
fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    com();
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn id_of(d: &IMMDevice) -> Result<String> {
    unsafe {
        let id = d.GetId()?;
        let text = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as *const c_void));
        Ok(text)
    }
}

fn active() -> Result<Vec<IMMDevice>> {
    unsafe {
        let list = enumerator()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        (0..list.GetCount()?).map(|i| list.Item(i)).collect()
    }
}

/// The outputs that are plugged in and switched on
pub fn devices() -> Vec<Device> {
    let read = |d: &IMMDevice| -> Result<Device> {
        let name = unsafe { d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)? };
        Ok(Device { id: id_of(d)?, name: name.to_string() })
    };
    active().unwrap_or_default().iter().filter_map(|d| read(d).ok()).collect()
}

/// The one Windows plays on
pub fn default() -> Option<String> {
    let d = unsafe { enumerator().ok()?.GetDefaultAudioEndpoint(eRender, eConsole) }.ok()?;
    id_of(&d).ok()
}

/// The programs with sound open: (process, its program's file name). One can
/// be there without making a sound right now.
pub fn playing() -> Vec<(u32, String)> {
    let mut found: Vec<(u32, String)> = Vec::new();
    for d in active().unwrap_or_default() {
        let _ = (|| -> Result<()> {
            unsafe {
                let manager: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
                let sessions = manager.GetSessionEnumerator()?;
                for i in 0..sessions.GetCount()? {
                    let one: IAudioSessionControl2 = sessions.GetSession(i)?.cast()?;
                    let pid = one.GetProcessId().unwrap_or(0);
                    if pid != 0 && !found.iter().any(|f| f.0 == pid) && let Some(exe) = program(pid) {
                        found.push((pid, exe));
                    }
                }
            }
            Ok(())
        })();
    }
    found
}

/// A process's program, "Overwatch.exe"
fn program(pid: u32) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let done = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        done.ok()?;
        String::from_utf16_lossy(&path[..len as usize]).rsplit('\\').next().map(str::to_string)
    }
}

/// The function at `n` in a COM object's table
unsafe fn method(object: *mut c_void, n: usize) -> *const c_void {
    unsafe { *(*(object as *const *const *const c_void)).add(n) }
}

/// Play on this output from now on: for sound, music and calls (Windows keeps
/// the three apart)
pub fn set_default(id: &str) -> Result<()> {
    const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    type SetDefaultEndpoint = unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT;
    com();
    let id = HSTRING::from(id);
    unsafe {
        let made: IUnknown = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        let mut policy = std::ptr::null_mut();
        made.query(&IPOLICY_CONFIG, &mut policy).ok()?;
        // (owned from here, so it's let go at the end)
        let policy = IUnknown::from_raw(policy);
        let set: SetDefaultEndpoint = std::mem::transmute(method(policy.as_raw(), 13));
        (0..3).try_for_each(|role| set(policy.as_raw(), PCWSTR(id.as_ptr()), role).ok())
    }
}

/// Play one process's program on this output (None: on the default again).
/// Windows keeps it for the program, also after it's closed.
pub fn set_app(pid: u32, id: Option<&str>) -> Result<()> {
    // the interface's id has changed once, with Windows 10 21H2
    const IDS: [GUID; 2] = [GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324), GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258)];
    type SetPersistedDefaultAudioEndpoint = unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut c_void) -> HRESULT;
    com();
    let id = id.map_or_else(HSTRING::new, |id| HSTRING::from(format!("\\\\?\\SWD#MMDEVAPI#{id}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}")));
    unsafe {
        let factory: IInspectable = RoGetActivationFactory(h!("Windows.Media.Internal.AudioPolicyConfig"))?;
        let mut config = std::ptr::null_mut();
        IDS.iter().map(|iid| factory.query(iid, &mut config)).find(|r| r.is_ok()).unwrap_or(windows::Win32::Foundation::E_NOINTERFACE).ok()?;
        let config = IUnknown::from_raw(config);
        let set: SetPersistedDefaultAudioEndpoint = std::mem::transmute(method(config.as_raw(), 25));
        // (an HSTRING is one pointer; it stays ours)
        let id: *mut c_void = std::mem::transmute_copy(&id);
        // for sound and for music; calls follow the app's own settings
        (0..2).try_for_each(|role| set(config.as_raw(), pid, eRender.0, role, id).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This PC's outputs, and that both unofficial ways are there. The default
    /// is set to what it already is, so nothing changes:
    /// `cargo test --lib live_sound -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_sound() {
        let main = default().expect("an output");
        for d in devices() {
            println!("{} {} {}", if d.id == main { "●" } else { "○" }, d.name, d.id);
        }
        println!("playing: {:?}", playing());
        set_default(&main).expect("the default can be set");
        // this test itself makes no sound: back to the default is no change
        set_app(std::process::id(), None).expect("an app's output can be set");
    }
}
