//! GStreamer 1.x C ABI. The application loads the system codec only on its media worker.
use crate::platform::background_media::MissingVideoCodec;
use anyhow::{Context, Result, ensure};
use libloading::Library;
use std::{
    ffi::{CStr, CString, c_char, c_int, c_uint, c_void},
    ptr::{self, NonNull},
    sync::OnceLock,
};

type Ptr = *mut c_void;

#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

macro_rules! functions {
    ($core:ident, $app:ident; $($library:ident . $name:ident : ($($arg:ty),*) -> $result:ty;)+) => {
        struct Api {
            $($name: unsafe extern "C" fn($($arg),*) -> $result,)+
            _libraries: [Library; 2],
        }

        impl Api {
            fn load() -> Result<Self> {
                // GStreamer publishes a stable 1.x ABI. The handles outlive the copied
                // symbols and the plugin registry remains resident after initialization.
                unsafe {
                    let $core = Library::new("libgstreamer-1.0.so.0")?;
                    let $app = Library::new("libgstapp-1.0.so.0")?;
                    Ok(Self {
                        $($name: *$library.get(concat!(stringify!($name), "\0").as_bytes())?,)+
                        _libraries: [$core, $app],
                    })
                }
            }
        }
    }
}

functions! {
    core, app;
    core.gst_init_check: (*mut c_int, *mut *mut *mut c_char, *mut *mut GError) -> c_int;
    core.gst_parse_launch: (*const c_char, *mut *mut GError) -> Ptr;
    core.gst_bin_get_by_name: (Ptr, *const c_char) -> Ptr;
    core.gst_element_set_state: (Ptr, c_int) -> c_int;
    core.gst_element_seek_simple: (Ptr, c_int, c_int, i64) -> c_int;
    core.gst_element_get_bus: (Ptr) -> Ptr;
    core.gst_bus_pop_filtered: (Ptr, c_uint) -> Ptr;
    core.gst_message_parse_error: (Ptr, *mut *mut GError, *mut *mut c_char) -> ();
    core.gst_message_unref: (Ptr) -> ();
    core.gst_sample_get_caps: (Ptr) -> Ptr;
    core.gst_caps_get_structure: (Ptr, c_uint) -> Ptr;
    core.gst_structure_get_int: (Ptr, *const c_char, *mut c_int) -> c_int;
    core.gst_structure_get_fraction: (Ptr, *const c_char, *mut c_int, *mut c_int) -> c_int;
    core.gst_sample_get_buffer: (Ptr) -> Ptr;
    core.gst_buffer_get_size: (Ptr) -> usize;
    core.gst_buffer_extract: (Ptr, usize, *mut c_void, usize) -> usize;
    core.gst_object_unref: (Ptr) -> ();
    core.gst_sample_unref: (Ptr) -> ();
    core.g_error_free: (*mut GError) -> ();
    app.gst_app_sink_try_pull_sample: (Ptr, u64) -> Ptr;
    app.gst_app_sink_is_eos: (Ptr) -> c_int;
}

impl Api {
    fn system() -> Result<&'static Self> {
        static API: OnceLock<Api> = OnceLock::new();
        if let Some(api) = API.get() {
            return Ok(api);
        }
        let api = Self::load().context(MissingVideoCodec)?;
        let mut error = ptr::null_mut();
        if unsafe { (api.gst_init_check)(ptr::null_mut(), ptr::null_mut(), &mut error) } == 0 {
            anyhow::bail!("GStreamer initialization: {}", api.error(error));
        }
        Ok(API.get_or_init(move || api))
    }

    fn error(&self, error: *mut GError) -> String {
        let Some(error) = NonNull::new(error) else { return "no diagnostic".into() };
        // GLib owns the NUL-terminated message until g_error_free.
        unsafe {
            let message = CStr::from_ptr(error.as_ref().message).to_string_lossy().into_owned();
            (self.g_error_free)(error.as_ptr());
            message
        }
    }
}

struct Owned {
    ptr: NonNull<c_void>,
    unref: unsafe extern "C" fn(Ptr),
}

impl Owned {
    fn new(ptr: Ptr, unref: unsafe extern "C" fn(Ptr)) -> Option<Self> {
        Some(Self { ptr: NonNull::new(ptr)?, unref })
    }

    fn ptr(&self) -> Ptr {
        self.ptr.as_ptr()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // Each constructor takes one full native reference.
        unsafe { (self.unref)(self.ptr()) }
    }
}

pub(super) struct Pipeline {
    api: &'static Api,
    pipeline: Owned,
    sink: Owned,
    bus: Owned,
}

impl Pipeline {
    pub(super) fn start(description: CString) -> Result<Self> {
        let api = Api::system()?;
        let mut error = ptr::null_mut();
        unsafe {
            let pipeline = Owned::new(
                (api.gst_parse_launch)(description.as_ptr(), &mut error),
                api.gst_object_unref,
            );
            if !error.is_null() {
                return Err(anyhow::anyhow!("{}", api.error(error)).context(MissingVideoCodec));
            }
            let pipeline = pipeline.context("GStreamer could not construct the H.264 pipeline")?;
            let sink = Owned::new(
                (api.gst_bin_get_by_name)(pipeline.ptr(), c"frames".as_ptr()),
                api.gst_object_unref,
            )
            .context("missing BGRA appsink")?;
            let bus = Owned::new((api.gst_element_get_bus)(pipeline.ptr()), api.gst_object_unref)
                .context("missing GStreamer message bus")?;
            let state = Self { api, pipeline, sink, bus };
            const PLAYING: c_int = 4;
            ensure!(
                (api.gst_element_set_state)(state.pipeline.ptr(), PLAYING) != 0,
                "GStreamer failed to play"
            );
            Ok(state)
        }
    }

    pub(super) fn pull(&self) -> Result<Option<Sample>> {
        let api = self.api;
        unsafe {
            const ERROR: c_uint = 1 << 1;
            if let Some(error) =
                Owned::new((api.gst_bus_pop_filtered)(self.bus.ptr(), ERROR), api.gst_message_unref)
            {
                let mut native_error = ptr::null_mut();
                (api.gst_message_parse_error)(error.ptr(), &mut native_error, ptr::null_mut());
                anyhow::bail!("GStreamer decode: {}", api.error(native_error));
            }
            let sample = (api.gst_app_sink_try_pull_sample)(self.sink.ptr(), 50_000_000);
            Ok(Owned::new(sample, api.gst_sample_unref).map(|sample| Sample { api, sample }))
        }
    }

    pub(super) fn ended(&self) -> bool {
        unsafe { (self.api.gst_app_sink_is_eos)(self.sink.ptr()) != 0 }
    }

    pub(super) fn rewind(&self) -> Result<()> {
        const TIME: c_int = 3;
        const FLUSH_AND_KEY_UNIT: c_int = 1 | 4;
        ensure!(
            unsafe {
                (self.api.gst_element_seek_simple)(self.pipeline.ptr(), TIME, FLUSH_AND_KEY_UNIT, 0)
            } != 0,
            "GStreamer could not rewind local video"
        );
        Ok(())
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        const NULL: c_int = 1;
        unsafe {
            (self.api.gst_element_set_state)(self.pipeline.ptr(), NULL);
        }
    }
}

pub(super) struct Sample {
    api: &'static Api,
    sample: Owned,
}

impl Sample {
    pub(super) fn layout(&self) -> Result<(u32, u32, u32, u32)> {
        let api = self.api;
        unsafe {
            let caps = (api.gst_sample_get_caps)(self.sample.ptr());
            ensure!(!caps.is_null(), "missing decoded caps");
            let structure = (api.gst_caps_get_structure)(caps, 0);
            ensure!(!structure.is_null(), "empty decoded caps");
            let (mut width, mut height, mut rate, mut scale) = (0, 0, 0, 0);
            ensure!(
                (api.gst_structure_get_int)(structure, c"width".as_ptr(), &mut width) != 0
                    && (api.gst_structure_get_int)(structure, c"height".as_ptr(), &mut height) != 0
                    && (api.gst_structure_get_fraction)(
                        structure,
                        c"framerate".as_ptr(),
                        &mut rate,
                        &mut scale
                    ) != 0
                    && width > 0
                    && height > 0
                    && rate > 0
                    && scale > 0,
                "invalid decoded caps"
            );
            Ok((width as u32, height as u32, rate as u32, scale as u32))
        }
    }

    pub(super) fn copy_into(&self, output: &mut [u8]) -> Result<()> {
        unsafe {
            let buffer = (self.api.gst_sample_get_buffer)(self.sample.ptr());
            ensure!(
                !buffer.is_null() && (self.api.gst_buffer_get_size)(buffer) == output.len(),
                "unexpected BGRA storage layout"
            );
            ensure!(
                (self.api.gst_buffer_extract)(buffer, 0, output.as_mut_ptr().cast(), output.len())
                    == output.len(),
                "incomplete BGRA sample"
            );
        }
        Ok(())
    }
}
