//! Soft WASAPI audio ducking while local dictation is active.
//! Lowers other active audio sessions to 25% of their current volume and restores them on drop.
use windows::Win32::{
    Media::Audio::{
        eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        ISimpleAudioVolume, MMDeviceEnumerator,
    },
    System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
};
use windows::core::Interface;

pub struct DuckGuard {
    saved: Vec<(u32, f32)>,
    com_init: bool,
}

impl DuckGuard {
    pub fn acquire() -> Self {
        let mut saved = Vec::new();
        let com_init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        let my_pid = std::process::id();
        unsafe {
            if let Ok(enumerator) =
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                && let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)
                && let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                && let Ok(sessions) = mgr.GetSessionEnumerator()
                && let Ok(count) = sessions.GetCount()
            {
                for i in 0..count {
                    if let Ok(ctrl) = sessions.GetSession(i)
                        && let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>()
                        && let Ok(pid) = ctrl2.GetProcessId()
                        && pid != 0
                        && pid != my_pid
                        && let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>()
                        && let Ok(level) = vol.GetMasterVolume()
                        && level > 0.25
                    {
                        if vol.SetMasterVolume(level * 0.25, std::ptr::null()).is_ok() {
                            saved.push((pid, level));
                        }
                    }
                }
            }
        }
        Self { saved, com_init }
    }
}

impl Drop for DuckGuard {
    fn drop(&mut self) {
        if !self.saved.is_empty() {
            unsafe {
                if let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(
                    &MMDeviceEnumerator,
                    None,
                    CLSCTX_ALL,
                ) && let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)
                    && let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                    && let Ok(sessions) = mgr.GetSessionEnumerator()
                    && let Ok(count) = sessions.GetCount()
                {
                    for i in 0..count {
                        if let Ok(ctrl) = sessions.GetSession(i)
                            && let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>()
                            && let Ok(pid) = ctrl2.GetProcessId()
                            && let Some((_, old)) = self.saved.iter().find(|(p, _)| *p == pid)
                            && let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>()
                        {
                            let _ = vol.SetMasterVolume(*old, std::ptr::null());
                        }
                    }
                }
            }
        }
        if self.com_init {
            unsafe { CoUninitialize() };
        }
    }
}
