//! Windows default audio endpoint state via Core Audio COM:
//! output volume and default microphone mute.

#![cfg(windows)]

use windows::core::{GUID, HRESULT, Interface, PCWSTR};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::Audio::{IMMDevice, DEVICE_STATE_ACTIVE};
use windows::Win32::System::Com::{CoTaskMemFree, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use crate::model::AudioOutput;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{EDataFlow, ERole, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct AudioState {
    pub volume_percent: Option<f64>,
    pub output_muted: Option<bool>,
    pub mic_muted: Option<bool>,
    pub output: Option<AudioOutput>,
}

pub struct ComThread {
    uninitialize: bool,
}

impl Drop for ComThread {
    fn drop(&mut self) {
        if self.uninitialize {
            unsafe { CoUninitialize() };
        }
    }
}

/// Initialize COM once for the provider thread. S_OK and S_FALSE both require
/// a matching CoUninitialize; RPC_E_CHANGED_MODE means COM is already usable.
pub fn initialize_thread() -> Result<ComThread, String> {
    let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if result.is_ok() {
        Ok(ComThread { uninitialize: true })
    } else if result == RPC_E_CHANGED_MODE {
        Ok(ComThread {
            uninitialize: false,
        })
    } else {
        Err(format!(
            "initialize COM: {}",
            windows::core::Error::from(result)
        ))
    }
}

fn endpoint_volume(dataflow: EDataFlow) -> windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(dataflow, ERole(1))?; // eMultimedia
        device.Activate(CLSCTX_ALL, None)
    }
}

pub fn read() -> Result<AudioState, String> {
    unsafe {
        let output = endpoint_volume(EDataFlow(0));
        let output_muted = output.as_ref().ok()
            .and_then(|endpoint| endpoint.GetMute().ok())
            .map(|mute| mute.as_bool());
        let volume = output.and_then(|endpoint| endpoint.GetMasterVolumeLevelScalar());
        let mute = endpoint_volume(EDataFlow(1)).and_then(|mic| mic.GetMute());
        if let (Err(output), Err(input)) = (&volume, &mute) {
            if output_muted.is_none() {
                return Err(format!("output volume: {output}; microphone mute: {input}"));
            }
        }
        Ok(AudioState {
            volume_percent: volume
                .ok()
                .map(|volume| (f64::from(volume) * 100.0).clamp(0.0, 100.0)),
            output_muted,
            mic_muted: mute.ok().map(|mute| mute.as_bool()),
            output: default_output().ok(),
        })
    }
}

const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

// Restrict selection to the two explicitly requested playback endpoints.
fn classify_output(name: &str) -> AudioOutput {
    let name = name.trim().to_lowercase();
    if name.ends_with("(jbl quantum 400 game)") {
        AudioOutput::Headphones
    } else if name.ends_with("(realtek(r) audio)")
        && (name.starts_with("динамики") || name.starts_with("speakers"))
    {
        AudioOutput::Speakers
    } else {
        AudioOutput::Other
    }
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn device_name(device: &IMMDevice) -> windows::core::Result<String> {
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ)?;
        let value = store.GetValue(&FRIENDLY_NAME)?;
        Ok(windows::core::BSTR::try_from(&value)?.to_string())
    }
}

fn device_id(device: &IMMDevice) -> windows::core::Result<String> {
    unsafe {
        let id = device.GetId()?;
        let result = String::from_utf16_lossy(id.as_wide());
        CoTaskMemFree(Some(id.0.cast()));
        Ok(result)
    }
}

fn default_output() -> windows::core::Result<AudioOutput> {
    let device = unsafe { enumerator()?.GetDefaultAudioEndpoint(EDataFlow(0), ERole(1))? };
    Ok(classify_output(&device_name(&device)?))
}

// Undocumented Windows audio policy COM interface. Only SetDefaultEndpoint
// is invoked. A failure is logged instead of selecting an unrelated endpoint.
#[repr(transparent)]
#[derive(Clone)]
struct IPolicyConfig(windows::core::IUnknown);
unsafe impl Interface for IPolicyConfig {
    type Vtable = IPolicyConfig_Vtbl;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}
#[repr(C)]
#[allow(non_camel_case_types)]
pub struct IPolicyConfig_Vtbl {
    base: windows::core::IUnknown_Vtbl,
    unused: [usize; 10],
    set_default_endpoint: unsafe extern "system" fn(
        *mut core::ffi::c_void, PCWSTR, ERole
    ) -> HRESULT,
}
const POLICY_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Toggle only the active Realtek speakers and JBL Game playback endpoints.
/// Keep the communications role and independent microphone untouched.
pub fn toggle_output() -> Result<(), String> {
    let _com = initialize_thread()?;
    let e = enumerator().map_err(|err| err.to_string())?;
    let current = unsafe { e.GetDefaultAudioEndpoint(EDataFlow(0), ERole(1)) }
        .map_err(|err| err.to_string())?;
    let output = classify_output(&device_name(&current).map_err(|err| err.to_string())?);
    let target = if output == AudioOutput::Speakers {
        AudioOutput::Headphones
    } else {
        AudioOutput::Speakers
    };
    let active = unsafe { e.EnumAudioEndpoints(EDataFlow(0), DEVICE_STATE_ACTIVE) }
        .map_err(|err| err.to_string())?;
    let mut matches = Vec::new();
    for index in 0..unsafe { active.GetCount() }.map_err(|err| err.to_string())? {
        let device = unsafe { active.Item(index) }.map_err(|err| err.to_string())?;
        if device_name(&device).map(|name| classify_output(&name)).ok() == Some(target) {
            matches.push(device_id(&device).map_err(|err| err.to_string())?);
        }
    }
    if matches.len() != 1 {
        return Err(format!("expected one {:?} endpoint, found {}", target, matches.len()));
    }
    let id: Vec<u16> = matches[0].encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY_CLIENT, None, CLSCTX_ALL)
            .map_err(|err| err.to_string())?;
        let set = policy.vtable().set_default_endpoint;
        // Console and multimedia are used by ordinary Windows playback;
        // do not explicitly change communications or any capture endpoint.
        for role in [ERole(1), ERole(0)] {
            set(policy.as_raw(), PCWSTR(id.as_ptr()), role)
                .ok().map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod switch_tests {
    use super::*;
    #[test]
    fn audio_switch_only_matches_requested_endpoints() {
        assert_eq!(classify_output("Динамики (Realtek(R) Audio)"), AudioOutput::Speakers);
        assert_eq!(classify_output("Speakers (Realtek(R) Audio)"), AudioOutput::Speakers);
        assert_eq!(classify_output("Динамики (JBL Quantum 400 Game)"), AudioOutput::Headphones);
        for name in [
            "Realtek Digital Output (Realtek(R) Audio)",
            "Динамики (Sonic Studio Virtual Mixer)",
            "BenQ XL2430T (NVIDIA High Definition Audio)",
            "JBL Quantum 400 Chat", "Headphones (Realtek(R) Audio)",
        ] {
            assert_eq!(classify_output(name), AudioOutput::Other);
        }
    }
}
