//! Everything between the update machine (`alder-update-kernel`) and bootc that can be tested
//! without bootc: the ports and their fake, the `bootc status` parser, the persisted record and
//! the driver. Nothing here starts a process or opens a connection, and nothing runs it yet: the
//! service that implements the ports is #154.
#![forbid(unsafe_code)]

mod digest;
mod driver;
mod fake;
mod notice;
mod port;
mod record;
mod status;

pub use alder_update_kernel::{
    Command, Conditions, Event, Health, MAX_FAILED_SIGN_INS, Phase, Record, State,
};
pub use digest::{from_kernel, to_kernel};
pub use driver::{Driver, DriverError, Input, Step};
pub use fake::{Call, FakeSystem, Fault};
pub use notice::{ActiveNotice, NoticeAction, NoticeState};
pub use port::{Announce, Deployments, PortError, Registry};
pub use record::{Loaded, RECORD_VERSION, RecordFile};
pub use status::{BootcStatus, Deployment, Origin, Signature, StatusError};
