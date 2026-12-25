// The browser behind AfterGlow's webviews (Settings and the tools' panel) ends
// when AfterGlow does.
//
// On Windows it's a process of its own (WebView2). When AfterGlow was killed
// or crashed it lived on for half a minute or more, and an AfterGlow started
// in that time was refused its windows (0x8007139F or 0x800700AA in the log).
// A Windows job closes that gap: the browser is put in one that ends whatever
// is in it when its last handle goes, and ours goes with the process, however
// it ends.

#[cfg(windows)]
pub fn ends_with_us(window: &tauri::WebviewWindow) {
    let _ = window.with_webview(|w| {
        let made = unsafe { w.controller().CoreWebView2() }.map_err(|e| e.to_string()).and_then(|web| {
            let mut id = 0u32;
            unsafe { web.BrowserProcessId(&mut id) }.map_err(|e| e.to_string())?;
            tie(id).map_err(|e| e.to_string())
        });
        if let Err(e) = made {
            crate::alog!("afterglow: the browser behind Settings may outlive AfterGlow: {e}");
        }
    });
}

#[cfg(windows)]
fn tie(process: u32) -> windows::core::Result<()> {
    use std::sync::Mutex;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::*;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

    /// the browser in the job, and the job (never closed by hand: that would end the browser)
    static TIED: Mutex<Option<(u32, isize)>> = Mutex::new(None);

    let mut tied = TIED.lock().unwrap();
    // (Settings and the panel share one browser)
    if tied.is_some_and(|(id, _)| id == process) {
        return Ok(());
    }
    unsafe {
        let job = match *tied {
            Some((_, job)) => HANDLE(job as _),
            None => {
                let job = CreateJobObjectW(None, None)?;
                let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as _, size_of_val(&limits) as u32)?;
                job
            }
        };
        *tied = Some((0, job.0 as isize));
        let browser = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, process)?;
        let put = AssignProcessToJobObject(job, browser);
        let _ = CloseHandle(browser);
        put?;
        *tied = Some((process, job.0 as isize));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn ends_with_us(_window: &tauri::WebviewWindow) {}
