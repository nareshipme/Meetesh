//! macOS system-audio capture with a Core Audio process tap (macOS 14.4 or newer).
//!
//! A tap hears what the computer plays without ScreenCaptureKit, so it needs the "System Audio Recording Only"
//! permission (its own prompt, in its own list in System Settings) and not "Screen & System Audio Recording",
//! which on a managed Mac is often locked by a profile or needs an administrator. Like ScreenCaptureKit it
//! installs nothing and captures audio only.
//!
//! How it works: a global stereo tap of every process is made, put into a private aggregate device together
//! with the default output device (that gives it a clock), and an IO block on that device receives the audio.
//! macOS asks for permission the first time the device is started; a refused permission is NOT an error:
//! the buffers simply hold silence (nothing in the API says otherwise).
//!
//! A capture belongs to the output device it was started with; `follow` starts a new one when `clock` changes.
//!
//! The tap functions and the `CATapDescription` class only exist from macOS 14.2. They are looked up when
//! needed (`dlsym`), never linked, so the app still starts on older systems; `available()` says whether to
//! use this at all.

use std::any::Any;
use std::ffi::{c_void, CStr};
use std::mem::size_of;
use std::ptr::{null, NonNull};
use std::slice;
use std::sync::Mutex;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::{AllocAnyThread, Message};
use objc2_core_audio::{
    kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceMainSubDeviceKey, kAudioAggregateDeviceNameKey,
    kAudioAggregateDeviceSubDeviceListKey, kAudioAggregateDeviceTapAutoStartKey, kAudioAggregateDeviceTapListKey,
    kAudioAggregateDeviceUIDKey, kAudioDevicePropertyDeviceUID, kAudioDevicePropertyNominalSampleRate, kAudioHardwarePropertyDefaultSystemOutputDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject, kAudioSubDeviceUIDKey,
    kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey, kAudioTapPropertyFormat, AudioDeviceCreateIOProcIDWithBlock,
    AudioDeviceDestroyIOProcID, AudioDeviceIOProcID, AudioDeviceStart, AudioDeviceStop, AudioHardwareCreateAggregateDevice,
    AudioHardwareDestroyAggregateDevice, AudioObjectGetPropertyData, AudioObjectPropertyAddress, CATapDescription,
};
use objc2_core_audio_types::{
    kAudioFormatFlagIsFloat, kAudioFormatFlagIsNonInterleaved, AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp,
};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObject, NSOperatingSystemVersion, NSProcessInfo, NSString};

use super::interleave::interleave_buffers;

pub type StopFn = Box<dyn FnOnce() + Send>;

/// Called for every buffer with interleaved samples, the sample rate and the channel count.
pub type OnAudio = Box<dyn FnMut(&[f32], u32, u16) + Send>;

type CreateTap = unsafe extern "C-unwind" fn(*const CATapDescription, *mut u32) -> i32;
type DestroyTap = unsafe extern "C-unwind" fn(u32) -> i32;

/// A function from the system's libraries by name, or none when this macOS does not have it.
unsafe fn symbol<T: Copy>(name: &CStr) -> Option<T> {
    let p = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr());
    if p.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy::<*mut c_void, T>(&p))
    }
}

/// Can this computer capture with a tap? (macOS 14.4 or newer, where "System Audio Recording Only" exists.)
pub fn available() -> bool {
    let wanted = NSOperatingSystemVersion { majorVersion: 14, minorVersion: 4, patchVersion: 0 };
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(wanted)
        && AnyClass::get(c"CATapDescription").is_some()
        && unsafe { symbol::<CreateTap>(c"AudioHardwareCreateProcessTap").is_some() && symbol::<DestroyTap>(c"AudioHardwareDestroyProcessTap").is_some() }
}

/// Everything created along the way, so that it is all torn down again, in the right order, on success and
/// on every failure.
struct Session {
    tap: u32,
    agg: u32,
    proc_id: AudioDeviceIOProcID,
    started: bool,
    destroy_tap: DestroyTap,
    /// The IO block and its queue, kept alive for as long as the device runs.
    _keep: Option<Box<dyn Any>>,
}

/// The session moves into the stop function, which runs on another thread.
struct SendBox<T>(T);
unsafe impl<T> Send for SendBox<T> {}
impl<T> SendBox<T> {
    fn into_inner(self) -> T {
        self.0
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            if self.started {
                AudioDeviceStop(self.agg, self.proc_id);
            }
            if self.proc_id.is_some() {
                AudioDeviceDestroyIOProcID(self.agg, self.proc_id);
            }
            if self.agg != 0 {
                AudioHardwareDestroyAggregateDevice(self.agg);
            }
            if self.tap != 0 {
                (self.destroy_tap)(self.tap);
            }
        }
    }
}

fn fail(what: &str, status: i32) -> String {
    format!("Could not capture system audio: {what} failed (macOS error {status})")
}

fn address(selector: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain }
}

/// Read one fixed-size property of an audio object.
unsafe fn property<T>(object: u32, selector: u32, out: &mut T) -> Result<(), i32> {
    let addr = address(selector);
    let mut size = size_of::<T>() as u32;
    let status = AudioObjectGetPropertyData(
        object,
        NonNull::from(&addr),
        0,
        null(),
        NonNull::from(&mut size),
        NonNull::from(out).cast::<c_void>(),
    );
    if status == 0 {
        Ok(())
    } else {
        Err(status)
    }
}

/// The default output device (what the aggregate device takes its clock from).
unsafe fn default_output() -> Result<u32, String> {
    let mut device: u32 = 0;
    property(kAudioObjectSystemObject as u32, kAudioHardwarePropertyDefaultSystemOutputDevice, &mut device)
        .map_err(|s| fail("finding the speakers", s))?;
    Ok(device)
}

/// The unique id of an output device.
unsafe fn output_uid(device: u32) -> Result<String, String> {
    let mut uid: *const CFString = null();
    property(device, kAudioDevicePropertyDeviceUID, &mut uid).map_err(|s| fail("reading the speakers' name", s))?;
    let uid = NonNull::new(uid as *mut CFString).ok_or_else(|| "Could not capture system audio: the speakers have no id".to_string())?;
    Ok(CFRetained::from_raw(uid).to_string()) // the property is returned retained; released when this drops
}

/// What a capture started now would hang on: the default output device and its sample rate. A capture stays on the
/// device it was started with, and stops hearing anything when that one is disconnected; and Bluetooth headphones
/// change their rate when their microphone is opened. So when this changes, the capture must be started again.
pub fn clock() -> Option<String> {
    unsafe {
        let device = default_output().ok()?;
        let uid = output_uid(device).ok()?;
        let mut rate: f64 = 0.0;
        property(device, kAudioDevicePropertyNominalSampleRate, &mut rate).ok()?;
        Some(format!("{uid} at {rate} Hz"))
    }
}

fn object<T: Message>(value: Retained<T>) -> Retained<NSObject> {
    // Every Objective-C object is an NSObject; the dictionaries below only hold such values.
    unsafe { Retained::cast_unchecked::<NSObject>(value) }
}

fn dictionary(pairs: Vec<(&CStr, Retained<NSObject>)>) -> Retained<NSDictionary<NSString, NSObject>> {
    let keys: Vec<Retained<NSString>> = pairs.iter().map(|(k, _)| NSString::from_str(k.to_str().unwrap_or_default())).collect();
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<Retained<NSObject>> = pairs.into_iter().map(|(_, v)| v).collect();
    NSDictionary::from_retained_objects(&key_refs, &values)
}

/// Start capturing everything the computer plays.
pub fn start(on_audio: OnAudio) -> Result<StopFn, String> {
    unsafe {
        let create_tap = symbol::<CreateTap>(c"AudioHardwareCreateProcessTap").ok_or("Could not capture system audio: this macOS has no audio taps (it needs 14.4 or newer)")?;
        let destroy_tap = symbol::<DestroyTap>(c"AudioHardwareDestroyProcessTap").ok_or("Could not capture system audio: this macOS has no audio taps")?;
        let mut session = Session { tap: 0, agg: 0, proc_id: None, started: false, destroy_tap, _keep: None };

        // 1. A global stereo tap of every process, private to this app (it appears in no other app's device list).
        let nobody: Retained<NSArray<NSNumber>> = NSArray::new();
        let description = CATapDescription::initStereoGlobalTapButExcludeProcesses(CATapDescription::alloc(), &nobody);
        description.setName(&NSString::from_str("Meetesh system audio"));
        description.setPrivate(true);
        let tap_uid = description.UUID().UUIDString().to_string();
        let status = create_tap(&*description, &mut session.tap);
        if status != 0 {
            session.tap = 0;
            return Err(fail("creating the audio tap", status));
        }

        // 2. What the tap delivers.
        let mut format: AudioStreamBasicDescription = std::mem::zeroed();
        property(session.tap, kAudioTapPropertyFormat, &mut format).map_err(|s| fail("reading the audio format", s))?;
        let is_float = format.mFormatFlags & kAudioFormatFlagIsFloat != 0 && format.mBitsPerChannel == 32;
        let channels = format.mChannelsPerFrame as usize;
        let planar_flag = format.mFormatFlags & kAudioFormatFlagIsNonInterleaved != 0;
        if !is_float || channels == 0 {
            return Err("Could not capture system audio: macOS gave an audio format Meetesh does not read".into());
        }
        let rate = format.mSampleRate as u32;
        log::info!("system audio tap: format {rate} Hz, {channels} channel(s), non-interleaved flag {planar_flag}");

        // 3. A private aggregate device holding the tap and the default speakers.
        let output_uid = output_uid(default_output()?)?;
        let yes = || object(NSNumber::new_bool(true));
        let sub_device = dictionary(vec![(kAudioSubDeviceUIDKey, object(NSString::from_str(&output_uid)))]);
        let sub_tap = dictionary(vec![
            (kAudioSubTapUIDKey, object(NSString::from_str(&tap_uid))),
            (kAudioSubTapDriftCompensationKey, yes()),
        ]);
        let description = dictionary(vec![
            (kAudioAggregateDeviceNameKey, object(NSString::from_str("Meetesh system audio"))),
            (kAudioAggregateDeviceUIDKey, object(NSString::from_str(&format!("app.meetesh.tap.{tap_uid}")))),
            (kAudioAggregateDeviceMainSubDeviceKey, object(NSString::from_str(&output_uid))),
            (kAudioAggregateDeviceIsPrivateKey, yes()),
            (kAudioAggregateDeviceTapAutoStartKey, yes()),
            (kAudioAggregateDeviceSubDeviceListKey, object(NSArray::from_retained_slice(&[sub_device]))),
            (kAudioAggregateDeviceTapListKey, object(NSArray::from_retained_slice(&[sub_tap]))),
        ]);
        // An NSDictionary is a CFDictionary (toll-free bridged).
        let as_cf = &*(Retained::as_ptr(&description) as *const CFDictionary);
        let status = AudioHardwareCreateAggregateDevice(as_cf, NonNull::from(&mut session.agg));
        if status != 0 {
            session.agg = 0;
            return Err(fail("creating the audio device", status));
        }

        // 4. The block that receives the audio. Samples go to the callback as interleaved f32. How much sound arrives is
        //    logged now and then (levels and counts only, never the sound itself): a refused permission delivers
        //    silence without any error, and this is the only way to tell that from a call that is quiet.
        struct Stats {
            started: std::time::Instant,
            last_log: std::time::Instant,
            first_layout_logged: bool,
            buffers: u64,
            samples: u64,
            peak: f32,
        }
        let on_audio = Mutex::new(on_audio);
        let scratch = Mutex::new(Vec::<f32>::new());
        let now = std::time::Instant::now();
        let stats = Mutex::new(Stats { started: now, last_log: now, first_layout_logged: false, buffers: 0, samples: 0, peak: 0.0 });
        let block = RcBlock::new(
            move |_now: NonNull<AudioTimeStamp>,
                  input: NonNull<AudioBufferList>,
                  _input_time: NonNull<AudioTimeStamp>,
                  _output: NonNull<AudioBufferList>,
                  _output_time: NonNull<AudioTimeStamp>| {
                let list = input.as_ref();
                let buffers = slice::from_raw_parts(list.mBuffers.as_ptr(), list.mNumberBuffers as usize);
                let parts: Vec<(usize, &[f32])> = buffers
                    .iter()
                    .filter(|b| !b.mData.is_null())
                    .map(|b| (b.mNumberChannels as usize, slice::from_raw_parts(b.mData as *const f32, b.mDataByteSize as usize / size_of::<f32>())))
                    .collect();
                if let (Ok(mut out), Ok(mut deliver), Ok(mut st)) = (scratch.lock(), on_audio.lock(), stats.lock()) {
                    if !st.first_layout_logged {
                        st.first_layout_logged = true;
                        log::info!("system audio tap: first buffer list has {} buffer(s) with {:?} channel(s) each", parts.len(), parts.iter().map(|p| p.0).collect::<Vec<_>>());
                    }
                    if let Some(out_ch) = interleave_buffers(&parts, 2, &mut out) {
                        if !out.is_empty() {
                            st.buffers += 1;
                            st.samples += out.len() as u64;
                            st.peak = out.iter().fold(st.peak, |m, s| m.max(s.abs()));
                            (deliver)(&out, rate, out_ch as u16);
                        }
                    }
                    // once after a few seconds, then every half minute
                    let due = if st.buffers > 0 && st.last_log == st.started { st.started.elapsed().as_secs() >= 4 } else { st.last_log.elapsed().as_secs() >= 30 };
                    if due {
                        log::info!("system audio tap: {} buffers, {} samples, peak level {:.4}{}", st.buffers, st.samples, st.peak, if st.peak == 0.0 { " (all silence: nothing is playing, or macOS has not allowed it)" } else { "" });
                        st.last_log = std::time::Instant::now();
                        st.peak = 0.0;
                    }
                }
            },
        );
        let queue = DispatchQueue::new("app.meetesh.system-audio-tap", None);
        let status = AudioDeviceCreateIOProcIDWithBlock(NonNull::from(&mut session.proc_id), session.agg, Some(&queue), RcBlock::as_ptr(&block));
        if status != 0 {
            session.proc_id = None;
            return Err(fail("receiving the audio", status));
        }
        session._keep = Some(Box::new((block, queue)));

        // 5. Go. This is where macOS asks for permission the first time.
        let status = AudioDeviceStart(session.agg, session.proc_id);
        if status != 0 {
            return Err(fail("starting the capture", status));
        }
        session.started = true;

        let keep = SendBox(session);
        Ok(Box::new(move || drop(keep.into_inner()))) // Drop stops and destroys everything
    }
}
