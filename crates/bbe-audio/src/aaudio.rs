use crate::{
    AudioBus, AudioClip, AudioCommandProducer, AudioError, AudioMixer, VoiceId,
    create_mixer_channel, load_ogg_bytes, load_wav_bytes,
};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;
pub const DEFAULT_QUEUE_CAPACITY: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioBackendKind {
    AndroidAAudio,
    HostPull,
}

impl AudioBackendKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AndroidAAudio => "android-aaudio",
            Self::HostPull => "host-pull",
        }
    }
}

#[cfg(target_os = "android")]
mod android_aaudio {
    use super::*;
    use std::ffi::c_void;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::ptr;

    #[repr(C)]
    pub(super) struct AAudioStreamBuilder {
        _private: [u8; 0],
    }

    #[repr(C)]
    pub(super) struct AAudioStream {
        _private: [u8; 0],
    }

    const AAUDIO_OK: i32 = 0;
    const AAUDIO_DIRECTION_OUTPUT: i32 = 0;
    const AAUDIO_SHARING_MODE_SHARED: i32 = 1;
    const AAUDIO_FORMAT_PCM_FLOAT: i32 = 2;
    const AAUDIO_PERFORMANCE_MODE_LOW_LATENCY: i32 = 12;
    const AAUDIO_CALLBACK_RESULT_CONTINUE: i32 = 0;

    type DataCallbackFn = unsafe extern "C" fn(
        stream: *mut AAudioStream,
        user_data: *mut c_void,
        audio_data: *mut c_void,
        num_frames: i32,
    ) -> i32;

    type ErrorCallbackFn = unsafe extern "C" fn(
        stream: *mut AAudioStream,
        user_data: *mut c_void,
        error: i32,
    );

    type FnCreateStreamBuilder = unsafe extern "C" fn(*mut *mut AAudioStreamBuilder) -> i32;
    type FnBuilderSetInt = unsafe extern "C" fn(*mut AAudioStreamBuilder, i32);
    type FnBuilderSetDataCb =
        unsafe extern "C" fn(*mut AAudioStreamBuilder, DataCallbackFn, *mut c_void);
    type FnBuilderSetErrorCb =
        unsafe extern "C" fn(*mut AAudioStreamBuilder, ErrorCallbackFn, *mut c_void);
    type FnBuilderOpenStream =
        unsafe extern "C" fn(*mut AAudioStreamBuilder, *mut *mut AAudioStream) -> i32;
    type FnBuilderDelete = unsafe extern "C" fn(*mut AAudioStreamBuilder) -> i32;
    type FnStreamGetInt = unsafe extern "C" fn(*mut AAudioStream) -> i32;
    type FnStreamOp = unsafe extern "C" fn(*mut AAudioStream) -> i32;

    struct AAudioApi {
        _lib_handle: *mut c_void,
        create_stream_builder: FnCreateStreamBuilder,
        builder_set_direction: FnBuilderSetInt,
        builder_set_sharing_mode: FnBuilderSetInt,
        builder_set_performance_mode: FnBuilderSetInt,
        builder_set_format: FnBuilderSetInt,
        builder_set_channel_count: FnBuilderSetInt,
        builder_set_sample_rate: FnBuilderSetInt,
        builder_set_data_callback: FnBuilderSetDataCb,
        builder_set_error_callback: FnBuilderSetErrorCb,
        builder_open_stream: FnBuilderOpenStream,
        builder_delete: FnBuilderDelete,
        stream_get_sample_rate: FnStreamGetInt,
        stream_get_channel_count: FnStreamGetInt,
        stream_request_start: FnStreamOp,
        stream_request_pause: FnStreamOp,
        stream_request_flush: FnStreamOp,
        stream_request_stop: FnStreamOp,
        stream_close: FnStreamOp,
    }

    // SAFETY: Function pointers resolved from libaaudio.so are process-global and thread-safe.
    unsafe impl Send for AAudioApi {}
    // SAFETY: Function pointers resolved from libaaudio.so are immutable after load.
    unsafe impl Sync for AAudioApi {}

    impl Drop for AAudioApi {
        fn drop(&mut self) {
            if !self._lib_handle.is_null() {
                // SAFETY: `self._lib_handle` came from libc::dlopen and AAudioStreamHandle::drop
                // closes the stream and joins callbacks strictly before fields (including `api`) drop.
                unsafe {
                    libc::dlclose(self._lib_handle);
                }
                self._lib_handle = ptr::null_mut();
            }
        }
    }

    impl AAudioApi {
        fn load() -> Result<Self, String> {
            // SAFETY: Static NUL-terminated library name passed to POSIX dlopen on Android.
            let handle = unsafe {
                libc::dlopen(
                    c"libaaudio.so".as_ptr(),
                    libc::RTLD_NOW | libc::RTLD_LOCAL,
                )
            };
            if handle.is_null() {
                return Err("dlopen(libaaudio.so) failed (requires Android API 26+)".to_string());
            }

            macro_rules! load_sym {
                ($name:literal, $ty:ty) => {{
                    // SAFETY: `handle` is non-null from dlopen and `$name` is NUL-terminated.
                    let sym = unsafe { libc::dlsym(handle, $name.as_ptr()) };
                    if sym.is_null() {
                        // SAFETY: Closing valid dlopen handle on partial symbol failure.
                        unsafe {
                            libc::dlclose(handle);
                        }
                        return Err(format!("missing libaaudio.so symbol {:?}", $name));
                    }
                    // SAFETY: Symbol signature matches Android NDK <aaudio/AAudio.h> C ABI.
                    unsafe { std::mem::transmute::<*mut c_void, $ty>(sym) }
                }};
            }

            Ok(Self {
                _lib_handle: handle,
                create_stream_builder: load_sym!(c"AAudio_createStreamBuilder", FnCreateStreamBuilder),
                builder_set_direction: load_sym!(c"AAudioStreamBuilder_setDirection", FnBuilderSetInt),
                builder_set_sharing_mode: load_sym!(c"AAudioStreamBuilder_setSharingMode", FnBuilderSetInt),
                builder_set_performance_mode: load_sym!(c"AAudioStreamBuilder_setPerformanceMode", FnBuilderSetInt),
                builder_set_format: load_sym!(c"AAudioStreamBuilder_setFormat", FnBuilderSetInt),
                builder_set_channel_count: load_sym!(c"AAudioStreamBuilder_setChannelCount", FnBuilderSetInt),
                builder_set_sample_rate: load_sym!(c"AAudioStreamBuilder_setSampleRate", FnBuilderSetInt),
                builder_set_data_callback: load_sym!(c"AAudioStreamBuilder_setDataCallback", FnBuilderSetDataCb),
                builder_set_error_callback: load_sym!(c"AAudioStreamBuilder_setErrorCallback", FnBuilderSetErrorCb),
                builder_open_stream: load_sym!(c"AAudioStreamBuilder_openStream", FnBuilderOpenStream),
                builder_delete: load_sym!(c"AAudioStreamBuilder_delete", FnBuilderDelete),
                stream_get_sample_rate: load_sym!(c"AAudioStream_getSampleRate", FnStreamGetInt),
                stream_get_channel_count: load_sym!(c"AAudioStream_getChannelCount", FnStreamGetInt),
                stream_request_start: load_sym!(c"AAudioStream_requestStart", FnStreamOp),
                stream_request_pause: load_sym!(c"AAudioStream_requestPause", FnStreamOp),
                stream_request_flush: load_sym!(c"AAudioStream_requestFlush", FnStreamOp),
                stream_request_stop: load_sym!(c"AAudioStream_requestStop", FnStreamOp),
                stream_close: load_sym!(c"AAudioStream_close", FnStreamOp),
            })
        }
    }

    pub(super) struct CallbackContext {
        mixer: AudioMixer,
        channels: usize,
        paused: Arc<AtomicBool>,
        needs_restart: Arc<AtomicBool>,
        last_error_code: Arc<AtomicI32>,
    }

    unsafe extern "C" fn aaudio_data_callback(
        _stream: *mut AAudioStream,
        user_data: *mut c_void,
        audio_data: *mut c_void,
        num_frames: i32,
    ) -> i32 {
        if user_data.is_null() || audio_data.is_null() || num_frames <= 0 {
            return AAUDIO_CALLBACK_RESULT_CONTINUE;
        }
        // SAFETY: `user_data` is a pinned Box<CallbackContext> owned by AAudioStreamHandle
        // and only freed after AAudioStream_close joins the callback thread.
        // AAudio invokes data_callback on a single real-time audio thread sequentially.
        let ctx = unsafe { &mut *(user_data as *mut CallbackContext) };
        let sample_count = (num_frames as usize).saturating_mul(ctx.channels.max(1));
        // SAFETY: AAudio guarantees `audio_data` holds at least `num_frames * channels` f32 samples
        // because the stream was opened with AAUDIO_FORMAT_PCM_FLOAT.
        let out = unsafe { std::slice::from_raw_parts_mut(audio_data as *mut f32, sample_count) };

        if ctx.paused.load(Ordering::Acquire) {
            out.fill(0.0);
            return AAUDIO_CALLBACK_RESULT_CONTINUE;
        }

        let res = catch_unwind(AssertUnwindSafe(|| {
            mix_into_channels(&mut ctx.mixer, out, ctx.channels);
        }));
        if res.is_err() {
            out.fill(0.0);
            ctx.needs_restart.store(true, Ordering::Release);
        }
        AAUDIO_CALLBACK_RESULT_CONTINUE
    }

    unsafe extern "C" fn aaudio_error_callback(
        _stream: *mut AAudioStream,
        user_data: *mut c_void,
        error: i32,
    ) {
        if user_data.is_null() {
            return;
        }
        // SAFETY: `user_data` points to live CallbackContext; only atomic fields are touched here
        // so concurrent access with data_callback is data-race-free.
        let ctx = unsafe { &*(user_data as *const CallbackContext) };
        ctx.last_error_code.store(error, Ordering::Release);
        ctx.needs_restart.store(true, Ordering::Release);
    }

    pub(super) struct AAudioStreamHandle {
        api: AAudioApi,
        stream: *mut AAudioStream,
        ctx_ptr: *mut CallbackContext,
        sample_rate: u32,
        paused: Arc<AtomicBool>,
        needs_restart: Arc<AtomicBool>,
        last_error_code: Arc<AtomicI32>,
    }

    // SAFETY: AAudioStreamHandle is owned under Mutex and AAudio stream control APIs are thread-safe.
    unsafe impl Send for AAudioStreamHandle {}

    impl AAudioStreamHandle {
        pub(super) fn open(
            requested_sample_rate: u32,
            paused: Arc<AtomicBool>,
            needs_restart: Arc<AtomicBool>,
            last_error_code: Arc<AtomicI32>,
        ) -> Result<(Self, AudioCommandProducer), String> {
            let api = AAudioApi::load()?;

            let mut builder: *mut AAudioStreamBuilder = ptr::null_mut();
            // SAFETY: `builder` is a valid out-pointer to receive the AAudioStreamBuilder.
            let create_rc = unsafe { (api.create_stream_builder)(&mut builder) };
            if create_rc != AAUDIO_OK || builder.is_null() {
                return Err(format!("AAudio_createStreamBuilder failed: {create_rc}"));
            }

            let initial_rate = if requested_sample_rate > 0 {
                requested_sample_rate
            } else {
                DEFAULT_SAMPLE_RATE
            };
            let (producer, mixer) = create_mixer_channel(initial_rate, DEFAULT_QUEUE_CAPACITY);

            let ctx_box = Box::new(CallbackContext {
                mixer,
                channels: 2,
                paused: Arc::clone(&paused),
                needs_restart: Arc::clone(&needs_restart),
                last_error_code: Arc::clone(&last_error_code),
            });
            let ctx_ptr = Box::into_raw(ctx_box);

            // SAFETY: `builder` is valid and non-null; constants match NDK <aaudio/AAudio.h>.
            unsafe {
                (api.builder_set_direction)(builder, AAUDIO_DIRECTION_OUTPUT);
                (api.builder_set_sharing_mode)(builder, AAUDIO_SHARING_MODE_SHARED);
                (api.builder_set_performance_mode)(builder, AAUDIO_PERFORMANCE_MODE_LOW_LATENCY);
                (api.builder_set_format)(builder, AAUDIO_FORMAT_PCM_FLOAT);
                (api.builder_set_channel_count)(builder, 2);
                if requested_sample_rate > 0 {
                    (api.builder_set_sample_rate)(builder, requested_sample_rate as i32);
                }
                (api.builder_set_data_callback)(builder, aaudio_data_callback, ctx_ptr as *mut c_void);
                (api.builder_set_error_callback)(builder, aaudio_error_callback, ctx_ptr as *mut c_void);
            }

            let mut stream: *mut AAudioStream = ptr::null_mut();
            // SAFETY: `builder` and `stream` out-pointer are valid.
            let open_rc = unsafe { (api.builder_open_stream)(builder, &mut stream) };
            // SAFETY: Delete builder immediately after openStream regardless of result.
            unsafe {
                (api.builder_delete)(builder);
            }

            if open_rc != AAUDIO_OK || stream.is_null() {
                // SAFETY: Stream was not opened, so no callback thread holds `ctx_ptr`.
                unsafe {
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err(format!("AAudioStreamBuilder_openStream failed: {open_rc}"));
            }

            // SAFETY: `stream` is valid and opened; query actual hardware rate and channel count.
            let actual_rate = unsafe { (api.stream_get_sample_rate)(stream) };
            let actual_channels = unsafe { (api.stream_get_channel_count)(stream) };
            let effective_rate = if actual_rate > 0 {
                actual_rate as u32
            } else {
                initial_rate
            };
            let effective_channels = if actual_channels > 0 {
                actual_channels as usize
            } else {
                2
            };

            let final_producer = if effective_rate != initial_rate || effective_channels != 2 {
                let (new_prod, new_mixer) =
                    create_mixer_channel(effective_rate, DEFAULT_QUEUE_CAPACITY);
                // SAFETY: Stream has not been started yet, so we have exclusive access to `ctx_ptr`.
                unsafe {
                    (*ctx_ptr).mixer = new_mixer;
                    (*ctx_ptr).channels = effective_channels;
                }
                new_prod
            } else {
                producer
            };

            // SAFETY: `stream` is valid; start playback callback thread.
            let start_rc = unsafe { (api.stream_request_start)(stream) };
            if start_rc != AAUDIO_OK {
                // SAFETY: Close stream before freeing `ctx_ptr`.
                unsafe {
                    (api.stream_close)(stream);
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err(format!("AAudioStream_requestStart failed: {start_rc}"));
            }

            Ok((
                Self {
                    api,
                    stream,
                    ctx_ptr,
                    sample_rate: effective_rate,
                    paused,
                    needs_restart,
                    last_error_code,
                },
                final_producer,
            ))
        }

        pub(super) fn sample_rate(&self) -> u32 {
            self.sample_rate
        }

        pub(super) fn pause(&self) {
            self.paused.store(true, Ordering::Release);
            // SAFETY: `self.stream` is valid while `self` is alive.
            unsafe {
                let _ = (self.api.stream_request_pause)(self.stream);
                let _ = (self.api.stream_request_flush)(self.stream);
            }
        }

        pub(super) fn resume(&self) {
            self.paused.store(false, Ordering::Release);
            // SAFETY: `self.stream` is valid while `self` is alive.
            unsafe {
                let _ = (self.api.stream_request_start)(self.stream);
            }
        }
    }

    impl Drop for AAudioStreamHandle {
        fn drop(&mut self) {
            self.paused.store(true, Ordering::Release);
            // SAFETY: Stop and close stream before freeing CallbackContext so no callback
            // thread can dereference `ctx_ptr` after deallocation.
            unsafe {
                if !self.stream.is_null() {
                    let _ = (self.api.stream_request_stop)(self.stream);
                    let _ = (self.api.stream_close)(self.stream);
                    self.stream = ptr::null_mut();
                }
                if !self.ctx_ptr.is_null() {
                    drop(Box::from_raw(self.ctx_ptr));
                    self.ctx_ptr = ptr::null_mut();
                }
            }
        }
    }
}

enum RuntimeBackend {
    HostPull {
        mixer: AudioMixer,
    },
    #[cfg(target_os = "android")]
    AndroidAAudio(android_aaudio::AAudioStreamHandle),
}

pub struct AudioRuntime {
    producer: AudioCommandProducer,
    backend: RuntimeBackend,
    clips: HashMap<u32, Arc<AudioClip>>,
    fallback_cues: HashMap<u32, Arc<AudioClip>>,
    sample_rate: u32,
    master_gain: f32,
    paused: Arc<AtomicBool>,
    needs_restart: Arc<AtomicBool>,
    last_error_code: Arc<AtomicI32>,
    last_error_msg: Option<String>,
}

impl AudioRuntime {
    pub fn new_host(sample_rate: u32) -> Self {
        let rate = if sample_rate > 0 {
            sample_rate
        } else {
            DEFAULT_SAMPLE_RATE
        };
        let (producer, mixer) = create_mixer_channel(rate, DEFAULT_QUEUE_CAPACITY);
        Self {
            producer,
            backend: RuntimeBackend::HostPull { mixer },
            clips: HashMap::new(),
            fallback_cues: HashMap::new(),
            sample_rate: rate,
            master_gain: 1.0,
            paused: Arc::new(AtomicBool::new(false)),
            needs_restart: Arc::new(AtomicBool::new(false)),
            last_error_code: Arc::new(AtomicI32::new(0)),
            last_error_msg: None,
        }
    }

    pub fn new_system(requested_sample_rate: u32) -> Self {
        #[cfg(target_os = "android")]
        {
            let paused = Arc::new(AtomicBool::new(false));
            let needs_restart = Arc::new(AtomicBool::new(false));
            let last_error_code = Arc::new(AtomicI32::new(0));
            match android_aaudio::AAudioStreamHandle::open(
                requested_sample_rate,
                Arc::clone(&paused),
                Arc::clone(&needs_restart),
                Arc::clone(&last_error_code),
            ) {
                Ok((handle, mut producer)) => {
                    let _ = producer.set_soft_limiter(true);
                    let rate = handle.sample_rate();
                    return Self {
                        producer,
                        backend: RuntimeBackend::AndroidAAudio(handle),
                        clips: HashMap::new(),
                        fallback_cues: HashMap::new(),
                        sample_rate: rate,
                        master_gain: 1.0,
                        paused,
                        needs_restart,
                        last_error_code,
                        last_error_msg: None,
                    };
                }
                Err(err) => {
                    let mut fallback = Self::new_host(requested_sample_rate);
                    fallback.last_error_msg = Some(err);
                    return fallback;
                }
            }
        }

        #[cfg(not(target_os = "android"))]
        {
            let mut host = Self::new_host(requested_sample_rate);
            let _ = host.producer.set_soft_limiter(true);
            host
        }
    }

    pub fn backend_kind(&self) -> AudioBackendKind {
        match &self.backend {
            RuntimeBackend::HostPull { .. } => AudioBackendKind::HostPull,
            #[cfg(target_os = "android")]
            RuntimeBackend::AndroidAAudio(_) => AudioBackendKind::AndroidAAudio,
        }
    }

    pub fn is_hardware_active(&self) -> bool {
        self.backend_kind() == AudioBackendKind::AndroidAAudio
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    pub fn master_gain(&self) -> f32 {
        self.master_gain
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error_msg.as_deref()
    }

    pub fn last_error_code(&self) -> i32 {
        self.last_error_code.load(Ordering::Acquire)
    }

    pub fn producer_mut(&mut self) -> &mut AudioCommandProducer {
        &mut self.producer
    }

    pub fn register_clip(&mut self, sound_id: u32, clip: Arc<AudioClip>) {
        self.clips.insert(sound_id, clip);
    }

    pub fn load_wav_clip(&mut self, sound_id: u32, bytes: &[u8]) -> Result<(), AudioError> {
        let clip = Arc::new(load_wav_bytes(bytes)?);
        self.clips.insert(sound_id, clip);
        Ok(())
    }

    pub fn load_ogg_clip(&mut self, sound_id: u32, bytes: &[u8]) -> Result<(), AudioError> {
        let clip = Arc::new(load_ogg_bytes(bytes)?);
        self.clips.insert(sound_id, clip);
        Ok(())
    }

    pub fn load_auto_clip(&mut self, sound_id: u32, bytes: &[u8]) -> Result<(), AudioError> {
        if bytes.len() >= 4 && &bytes[..4] == b"OggS" {
            self.load_ogg_clip(sound_id, bytes)
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
            self.load_wav_clip(sound_id, bytes)
        } else {
            Err(AudioError::UnsupportedFormat(
                "unrecognized audio container header (expected RIFF/WAVE or OggS)".to_string(),
            ))
        }
    }

    pub fn has_registered_clip(&self, sound_id: u32) -> bool {
        self.clips.contains_key(&sound_id)
    }

    pub fn play_cue(
        &mut self,
        sound_id: u32,
        volume: f32,
        pitch: f32,
        looping: bool,
    ) -> Result<VoiceId, AudioError> {
        self.poll_device_recovery();
        let gain = if volume.is_finite() {
            volume.clamp(0.0, 4.0)
        } else {
            0.0
        };
        let safe_pitch = if pitch.is_finite() {
            pitch.clamp(0.125, 8.0)
        } else {
            1.0
        };
        let clip = if let Some(registered) = self.clips.get(&sound_id) {
            Arc::clone(registered)
        } else {
            let variant = sound_id % 5;
            let sample_rate = self.sample_rate;
            Arc::clone(
                self.fallback_cues
                    .entry(variant)
                    .or_insert_with(|| build_fallback_cue_clip(variant, sample_rate)),
            )
        };
        self.producer
            .play_on_bus(clip, gain, safe_pitch, looping, AudioBus::Sfx, None)
    }

    pub fn stop_all(&mut self) {
        let _ = self.producer.stop_all();
        self.producer.drain_retired_clips();
    }

    pub fn set_master_gain(&mut self, gain: f32) {
        let clamped = if gain.is_finite() {
            gain.clamp(0.0, 4.0)
        } else {
            0.0
        };
        self.master_gain = clamped;
        let _ = self.producer.set_master_gain(clamped);
    }

    pub fn pause(&mut self) {
        self.paused.store(true, Ordering::Release);
        #[cfg(target_os = "android")]
        if let RuntimeBackend::AndroidAAudio(ref handle) = self.backend {
            handle.pause();
        }
    }

    pub fn resume(&mut self) {
        self.paused.store(false, Ordering::Release);
        self.poll_device_recovery();
        #[cfg(target_os = "android")]
        if let RuntimeBackend::AndroidAAudio(ref handle) = self.backend {
            handle.resume();
        }
    }

    pub fn poll_device_recovery(&mut self) -> bool {
        if !self.needs_restart.swap(false, Ordering::AcqRel) {
            return false;
        }
        #[cfg(target_os = "android")]
        {
            let prev_gain = self.master_gain;
            let was_paused = self.paused.load(Ordering::Acquire);
            if let RuntimeBackend::AndroidAAudio(_) = self.backend {
                self.backend = RuntimeBackend::HostPull {
                    mixer: create_mixer_channel(self.sample_rate, 16).1,
                };
            }
            match android_aaudio::AAudioStreamHandle::open(
                self.sample_rate,
                Arc::clone(&self.paused),
                Arc::clone(&self.needs_restart),
                Arc::clone(&self.last_error_code),
            ) {
                Ok((handle, mut producer)) => {
                    let _ = producer.set_soft_limiter(true);
                    let _ = producer.set_master_gain(prev_gain);
                    self.sample_rate = handle.sample_rate();
                    if was_paused {
                        handle.pause();
                    }
                    self.producer = producer;
                    self.backend = RuntimeBackend::AndroidAAudio(handle);
                    self.last_error_msg = None;
                    return true;
                }
                Err(err) => {
                    self.last_error_msg = Some(err);
                    return false;
                }
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            true
        }
    }

    pub fn pull_interleaved_f32(&mut self, output: &mut [f32]) -> bool {
        match &mut self.backend {
            RuntimeBackend::HostPull { mixer } => {
                if self.paused.load(Ordering::Acquire) {
                    output.fill(0.0);
                } else {
                    mixer.mix_interleaved_f32(output);
                }
                self.producer.drain_retired_clips();
                true
            }
            #[cfg(target_os = "android")]
            RuntimeBackend::AndroidAAudio(_) => false,
        }
    }
}

fn build_fallback_cue_clip(variant: u32, sample_rate: u32) -> Arc<AudioClip> {
    let rate = sample_rate.max(8_000);
    let duration_sec = match variant % 5 {
        0 => 0.24_f32,
        1 => 0.20_f32,
        2 => 0.16_f32,
        3 => 0.30_f32,
        _ => 0.22_f32,
    };
    let frames = ((rate as f32 * duration_sec).round() as usize).max(256);
    let mut samples = Vec::with_capacity(frames);
    let mut phase = 0.0_f32;
    let inv_rate = 1.0 / rate as f32;
    for i in 0..frames {
        let t = i as f32 * inv_rate;
        let progress = i as f32 / frames as f32;
        let freq = match variant % 5 {
            0 => {
                if progress > 0.45 {
                    784.88
                } else {
                    523.25
                }
            }
            1 => 660.0 * (1.0 + 0.35 * progress),
            2 => 320.0 * (1.0 - 0.55 * progress),
            3 => 180.0 * (1.0 - 0.40 * progress),
            _ => 440.0,
        };
        let env = (-5.5 * progress).exp() * (1.0 - (-90.0 * t).exp());
        phase += TAU * freq * inv_rate;
        let wave = match variant % 5 {
            1 => (phase.sin() + 0.35 * (phase * 2.0).sin()) * 0.72,
            3 => (phase.sin() + 0.40 * (phase * 0.5).sin()) * 0.70,
            _ => phase.sin(),
        };
        samples.push((wave * env * 0.65).clamp(-1.0, 1.0));
    }
    Arc::new(
        AudioClip::from_pcm_f32(samples, rate, 1)
            .unwrap_or_else(|_| AudioClip::silence(DEFAULT_SAMPLE_RATE)),
    )
}

pub fn mix_into_channels(mixer: &mut AudioMixer, out: &mut [f32], channels: usize) {
    if channels == 0 || out.is_empty() {
        return;
    }
    if channels == 2 {
        mixer.mix_interleaved_f32(out);
        return;
    }
    const CHUNK_FRAMES: usize = 256;
    let mut scratch = [0.0f32; CHUNK_FRAMES * 2];
    let total_frames = out.len() / channels;
    let mut frame_offset = 0usize;
    while frame_offset < total_frames {
        let chunk = (total_frames - frame_offset).min(CHUNK_FRAMES);
        let stereo_slice = &mut scratch[..chunk * 2];
        mixer.mix_interleaved_f32(stereo_slice);
        if channels == 1 {
            for i in 0..chunk {
                out[frame_offset + i] = 0.5 * (stereo_slice[i * 2] + stereo_slice[i * 2 + 1]);
            }
        } else {
            for i in 0..chunk {
                let dst_base = (frame_offset + i) * channels;
                out[dst_base] = stereo_slice[i * 2];
                out[dst_base + 1] = stereo_slice[i * 2 + 1];
                for ch in 2..channels {
                    out[dst_base + ch] = 0.0;
                }
            }
        }
        frame_offset += chunk;
    }
    let trailing_start = total_frames * channels;
    if trailing_start < out.len() {
        out[trailing_start..].fill(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{SampleFormat, WavSpec, WavWriter};

    fn make_test_wav_bytes(sample_rate: u32, frames: usize, value: i16) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        let spec = WavSpec {
            channels: 1,
            sample_rate,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        {
            let mut writer = WavWriter::new(&mut cursor, spec).expect("wav writer");
            for _ in 0..frames {
                writer.write_sample(value).expect("write sample");
            }
            writer.finalize().expect("finalize wav");
        }
        cursor.into_inner()
    }

    #[test]
    fn runtime_loads_wav_and_mixes_stereo_with_pause_resume_and_ducking() {
        let mut rt = AudioRuntime::new_host(48_000);
        assert_eq!(rt.backend_kind(), AudioBackendKind::HostPull);
        assert_eq!(rt.sample_rate(), 48_000);

        let wav = make_test_wav_bytes(48_000, 1024, 16_384);
        rt.load_auto_clip(42, &wav).expect("load wav");
        assert!(rt.has_registered_clip(42));

        rt.play_cue(42, 1.0, 1.0, false).expect("play cue");

        let mut buf = vec![0.0f32; 64];
        assert!(rt.pull_interleaved_f32(&mut buf));
        let peak_full = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(
            peak_full > 0.4 && peak_full < 0.6,
            "expected ~0.5 PCM peak from 16384/32768 WAV, got {peak_full}"
        );

        rt.pause();
        assert!(rt.is_paused());
        assert!(rt.pull_interleaved_f32(&mut buf));
        assert!(
            buf.iter().all(|&s| s == 0.0),
            "paused runtime must output digital silence"
        );

        rt.set_master_gain(0.25);
        rt.resume();
        assert!(!rt.is_paused());
        assert!(rt.pull_interleaved_f32(&mut buf));
        let peak_ducked = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(
            peak_ducked > 0.10 && peak_ducked < 0.16,
            "expected ~0.125 ducked PCM peak after resume, got {peak_ducked}"
        );

        rt.stop_all();
        assert!(rt.pull_interleaved_f32(&mut buf));
        assert!(
            buf.iter().all(|&s| s == 0.0),
            "stop_all must silence all active voices"
        );
    }

    #[test]
    fn runtime_rejects_corrupt_container_and_handles_edge_inputs() {
        let mut rt = AudioRuntime::new_host(48_000);
        assert!(rt.load_auto_clip(7, b"NOT_AUDIO_DATA").is_err());
        assert!(rt.load_auto_clip(8, b"RIFF\x00\x00\x00\x00WAVEcorrupt").is_err());
        assert!(!rt.has_registered_clip(7));

        rt.play_cue(99, f32::NAN, f32::INFINITY, false)
            .expect("nan volume/pitch sanitized");
        let mut buf = vec![0.0f32; 128];
        rt.pull_interleaved_f32(&mut buf);
        assert!(buf.iter().all(|s| s.is_finite()));

        rt.play_cue(1, 0.8, 1.25, false)
            .expect("fallback cue mixes through AudioMixer");
        rt.pull_interleaved_f32(&mut buf);
        let peak = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.01 && buf.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn mix_into_channels_handles_mono_stereo_and_multichannel_without_muting() {
        let clip = Arc::new(
            AudioClip::from_pcm_f32(vec![0.4, 0.8].repeat(512), 48_000, 2).expect("stereo clip"),
        );

        let (mut prod_m, mut mix_m) = create_mixer_channel(48_000, 16);
        prod_m.play(Arc::clone(&clip), 1.0, false, None).expect("play mono");
        let mut mono_out = vec![0.0f32; 300];
        mix_into_channels(&mut mix_m, &mut mono_out, 1);
        assert!(
            (mono_out[0] - 0.6).abs() < 1e-4 && (mono_out[299] - 0.6).abs() < 1e-4,
            "mono downmix must average L/R (expected 0.6, got {}, {})",
            mono_out[0],
            mono_out[299]
        );

        let (mut prod_q, mut mix_q) = create_mixer_channel(48_000, 16);
        prod_q.play(clip, 1.0, false, None).expect("play quad");
        let mut quad_out = vec![9.0f32; 4 * 300];
        mix_into_channels(&mut mix_q, &mut quad_out, 4);
        assert!((quad_out[0] - 0.4).abs() < 1e-4);
        assert!((quad_out[1] - 0.8).abs() < 1e-4);
        assert_eq!(quad_out[2], 0.0);
        assert_eq!(quad_out[3], 0.0);
        assert!((quad_out[4 * 299] - 0.4).abs() < 1e-4);
        assert!((quad_out[4 * 299 + 1] - 0.8).abs() < 1e-4);
        assert_eq!(quad_out[4 * 299 + 2], 0.0);
        assert_eq!(quad_out[4 * 299 + 3], 0.0);
    }
}
