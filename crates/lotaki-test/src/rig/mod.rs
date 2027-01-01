//! Power-cut and failed-flush test rig for `lotaki-store`.

use lotaki_store::StoreError;
use std::fmt;

mod cuts;
mod damage;
mod kill;
mod record;

pub use cuts::{
    ExpectedFaultBehavior, ExpectedState, FailedFlushReport, FaultSite, OpenOutcome,
    PowerCutConfig, PowerCutReport, WorkloadOutcome, run_power_cuts, sweep_failed_flushes,
};
pub use damage::{
    DamageCase, DamageConfig, DamageKind, DamageOutcome, DamageReport, sweep_damage,
    sweep_damage_while_open,
};
pub use kill::{KillAck, KillConfig, KillReport, KillVerify, run_kill_loop};
pub use record::{
    CutSpec, DiskOp, DiskOrder, FaultKind, KernelWriteModel, MaterializeState, PoisonMark,
    RecordedTrace, RecordingDisk, TearGranularity, UnflushedRange,
};

/// Error returned when the rig itself cannot run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RigError {
    /// Underlying filesystem or simulated disk I/O error.
    Io(String),
    /// Error returned by a store operation during rig setup or validation.
    Store(StoreError),
    /// Invalid configuration, trace, cut spec, or path mapping.
    InvalidConfig(String),
    /// Current platform does not support the requested operation.
    UnsupportedPlatform,
}

impl fmt::Display for RigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "io error: {msg}"),
            Self::Store(err) => write!(f, "store error: {err}"),
            Self::InvalidConfig(msg) => write!(f, "invalid config: {msg}"),
            Self::UnsupportedPlatform => f.write_str("unsupported platform"),
        }
    }
}

impl std::error::Error for RigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(err) => Some(err),
            Self::Io(_) | Self::InvalidConfig(_) | Self::UnsupportedPlatform => None,
        }
    }
}
