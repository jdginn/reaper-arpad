use crate::{OscRoute, Reaper, RouteError};
use rosc::{OscMessage, OscPacket, OscType};

/// @osc-doc
/// @readable
/// Sent periodically by the server, alerting clients that the server is still alive. Functions both
/// as the beginning of a handshake and a heartbeat message.
/// OSC Address: /server/hello
pub struct HelloRoute;
impl HelloRoute {
    pub fn build_packet() -> OscPacket {
        OscPacket::Message(OscMessage {
            addr: "/server/hello".to_string(),
            args: vec![OscType::Nil],
        })
    }
}

/// @osc-doc
/// @readable
/// Sent by the server when it shuts down.
/// OSC Address: /server/goodbye
pub struct GoodbyeRoute;
impl GoodbyeRoute {
    fn build_packets() -> OscPacket {
        OscPacket::Message(OscMessage {
            addr: "/server/goodbye".to_string(),
            args: vec![OscType::Nil],
        })
    }
}

/// @osc-doc
/// @readable
/// Sent by the server to indicate that all currently accumulated state is invalid. Practically,
/// this happens when we open a new Reaper project.
/// OSC Address: /server/reset
pub struct ResetRoute;
impl OscRoute for ResetRoute {
    type Selector = ();
    type Data = ();

    fn build_packets(_: Self::Selector, _: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: "/server/reset".to_string(),
            args: vec![OscType::Nil],
        })]
    }

    fn collect_send_params(_: &Self::Data, _: &Reaper) -> Result<Self::Selector, RouteError> {
        Ok(())
    }
}
