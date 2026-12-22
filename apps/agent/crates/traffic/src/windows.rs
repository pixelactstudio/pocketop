//! Listens to the events that the network stack of Windows reports for each transfer.
//! <https://learn.microsoft.com/windows/win32/etw/event-tracing-portal>

use crate::Totals;
use crate::windows_events::parse;
use std::mem::offset_of;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_NO_SYSTEM_RESOURCES, WIN32_ERROR,
};
use windows::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, EVENT_CONTROL_CODE_ENABLE_PROVIDER,
    EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES,
    EVENT_TRACE_REAL_TIME_MODE, EnableTraceEx2, OpenTraceW, PROCESS_TRACE_MODE_EVENT_RECORD,
    PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE, ProcessTrace, StartTraceW,
    TRACE_LEVEL_INFORMATION, WNODE_FLAG_TRACED_GUID,
};
use windows::core::{Error, GUID, PCWSTR, PWSTR, w};

/// Windows keeps a session after its program has crashed. The fixed name lets the next start find
/// and end it.
const SESSION: PCWSTR = w!("Pocketop network meter");
/// Microsoft-Windows-Kernel-Network
pub const PROVIDER: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
/// KERNEL_NETWORK_KEYWORD_IPV4 and KERNEL_NETWORK_KEYWORD_IPV6
const KEYWORDS: u64 = 0x10 | 0x20;

pub struct Meter {
    trace: PROCESSTRACE_HANDLE,
    /// Runs `on_event` until the trace is closed.
    listener: Option<JoinHandle<()>>,
    totals: Arc<Mutex<Totals>>,
    /// Ends after the listener.
    _session: Session,
}

impl Meter {
    pub fn start() -> Result<Self, String> {
        let session = Session::start().map_err(explain)?;
        let totals = Arc::new(Mutex::new(Totals::default()));

        let mut source = EVENT_TRACE_LOGFILEW {
            LoggerName: PWSTR(SESSION.0.cast_mut()),
            Context: Arc::as_ptr(&totals).cast_mut().cast(),
            ..Default::default()
        };
        source.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        source.Anonymous2.EventRecordCallback = Some(on_event);
        // SAFETY: the name is constant, and `Drop` keeps the totals until the listener has ended.
        let trace = unsafe { OpenTraceW(&mut source) };
        if trace.Value == u64::MAX {
            let error = Error::from_thread();
            return Err(format!(
                "Windows does not let the network meter listen: {error}"
            ));
        }
        let listener = std::thread::Builder::new().spawn(move || {
            // SAFETY: the handle was just opened.
            let _ = unsafe { ProcessTrace(&[trace], None, None) };
        });
        let listener = listener.map_err(|error| {
            // SAFETY: opened above, and nothing listens to it.
            let _ = unsafe { CloseTrace(trace) };
            format!("The network meter cannot start: {error}")
        })?;
        Ok(Self {
            trace,
            listener: Some(listener),
            totals,
            _session: session,
        })
    }

    pub fn read(&mut self, totals: &mut Totals) {
        std::mem::swap(totals, &mut lock(&self.totals));
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        // SAFETY: opened in `start` and closed only here. The listener then handles what already
        // arrived, and ends.
        let _ = unsafe { CloseTrace(self.trace) };
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
    }
}

/// Windows calls this for each transfer of each process.
unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    // SAFETY: the record is valid during the call. Its context is the one from `Meter::start`.
    let (record, totals) = unsafe {
        let record = &*record;
        (record, &*record.UserContext.cast::<Mutex<Totals>>())
    };
    if record.EventHeader.ProviderId != PROVIDER || record.UserData.is_null() {
        return;
    }
    // SAFETY: Windows says how long the data is.
    let data =
        unsafe { std::slice::from_raw_parts(record.UserData.cast(), record.UserDataLength.into()) };
    let event = &record.EventHeader.EventDescriptor;
    if let Some(t) = parse(event.Id, event.Version, data) {
        lock(totals).add(t.pid, t.remote, t.down, t.up);
    }
}

fn lock(totals: &Mutex<Totals>) -> MutexGuard<'_, Totals> {
    totals.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Session(CONTROLTRACE_HANDLE);

impl Session {
    fn start() -> Result<Self, WIN32_ERROR> {
        let mut handle = CONTROLTRACE_HANDLE::default();
        let mut start = || {
            let mut properties = Properties::new();
            // SAFETY: the properties say how large they are and have room for the name.
            check(unsafe { StartTraceW(&mut handle, SESSION, (&raw mut properties).cast()) })
        };
        if let Err(error) = start() {
            if error != ERROR_ALREADY_EXISTS {
                return Err(error);
            }
            stop();
            start()?;
        }
        let session = Self(handle);
        // SAFETY: the session was just started, and the provider is constant.
        check(unsafe {
            EnableTraceEx2(
                session.0,
                &PROVIDER,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                TRACE_LEVEL_INFORMATION as u8,
                KEYWORDS,
                0,
                0,
                None,
            )
        })?;
        Ok(session)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        stop();
    }
}

fn stop() {
    let none = CONTROLTRACE_HANDLE::default();
    let mut all = Properties::new();
    let properties = (&raw mut all).cast();
    // SAFETY: as in `Session::start`.
    let _ = unsafe { ControlTraceW(none, SESSION, properties, EVENT_TRACE_CONTROL_STOP) };
}

/// Windows writes the name of the session behind the properties.
#[repr(C)]
struct Properties {
    properties: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

impl Properties {
    fn new() -> Self {
        let mut properties = EVENT_TRACE_PROPERTIES {
            // In KB. Windows decides how many there are.
            BufferSize: 64,
            LogFileMode: EVENT_TRACE_REAL_TIME_MODE,
            // Report at least every second.
            FlushTimer: 1,
            LoggerNameOffset: offset_of!(Properties, name) as u32,
            ..Default::default()
        };
        properties.Wnode.BufferSize = size_of::<Self>() as u32;
        properties.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        // The clock with the least cost, the times are not used.
        properties.Wnode.ClientContext = 1;
        Self {
            properties,
            name: [0; 64],
        }
    }
}

fn check(result: WIN32_ERROR) -> Result<(), WIN32_ERROR> {
    if result.is_ok() { Ok(()) } else { Err(result) }
}

fn explain(error: WIN32_ERROR) -> String {
    match error {
        ERROR_ACCESS_DENIED => "Network use per process needs more rights. Run `pocketop \
            install`, or run Pocketop as administrator."
            .into(),
        ERROR_NO_SYSTEM_RESOURCES => "Windows allows no more event tracing sessions. Close other \
            monitoring programs to see network use per process."
            .into(),
        _ => format!(
            "Windows cannot report network use per process: {}",
            Error::from_hresult(error.to_hresult())
        ),
    }
}
