/// 1:1 translation of com.fumbbl.ffb.server.net.ReceivedCommand, at Java's package path: the
/// command (a client or an internal command) and the session it arrived on. The type lives in
/// `crate::model::received_command`, where the dispatch uses it; this module names it here.
pub use crate::model::received_command::{ReceivedCommand, ReceivedNetCommand, SessionId};
