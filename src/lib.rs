use std::cell::RefCell;
use std::collections::HashSet;
use std::error::Error;
use std::net::{SocketAddrV4, UdpSocket};
use std::str::FromStr;
use std::sync::OnceLock;

use reaper_low::PluginContext;
use reaper_macros::reaper_extension_plugin;
use reaper_medium::ProjectContext::CurrentProject;
use reaper_medium::{
    ControlSurface, Reaper, ReaperFunctionError, ReaperSession, TrackAttributeKey,
};

use fragile::Fragile;

use rosc::{encoder, OscMessage, OscPacket};

use crossbeam_channel::{bounded, Receiver, Sender};
use std::thread;

mod utils;
use utils::{get_track_by_guid, get_track_guid, get_track_idx};

mod registries;

mod server_routes;
use server_routes::*;

mod track_routes;
use track_routes::*;

mod fx_routes;
use fx_routes::*;

mod polling;
use polling::*;

use crate::utils::guid_to_string;

fn reaper_string_lossy(rs: reaper_medium::ReaperString) -> String {
    let cstr = rs.into_inner(); // CString
    cstr.to_string_lossy().into_owned() // replaces invalid UTF-8 with �
}

#[derive(Debug)]
pub enum RouteError {
    GuidNotFound(String),
    ValueNotFound(String),
}

#[derive(Debug)]
pub enum ReceiverError {
    Route(RouteError),
    BadValue(String),
    Reaper(reaper_medium::ReaperFunctionError),
}

impl From<RouteError> for ReceiverError {
    fn from(e: RouteError) -> Self {
        ReceiverError::Route(e)
    }
}

impl From<reaper_medium::ReaperFunctionError> for ReceiverError {
    fn from(e: ReaperFunctionError) -> Self {
        ReceiverError::Reaper(e)
    }
}

impl std::fmt::Display for RouteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RouteError::GuidNotFound(guid) => write!(f, "GUID not found: {}", guid),
            RouteError::ValueNotFound(value) => write!(f, "Value not found: {}", value),
        }
    }
}

pub(crate) trait OscRoute {
    type Data;
    type Selector;

    fn extract_selector(_segments: &[&str]) -> Option<Self::Selector> {
        // Default case is to do nothing if not @writeable or @queryable
        None
    }
    fn receive(
        _selector: Self::Selector,
        _msg: &OscMessage,
        _reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        // Default case is do nothing if not @writeable
        Ok(())
    }
    fn build_packets(data: Self::Data, reaper: &Reaper) -> Vec<OscPacket> {
        // Default case is to do nothing if not @readable or @queryable
        vec![]
    }

    /// Given receive params and reaper, build the corresponding SendParams for query
    fn collect_data(selector: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        // Default case is to do nothing if not @readable or @queryable
        Err(RouteError::ValueNotFound(
            "collect_data not implemented for this route".to_string(),
        ))
    }
}

fn dispatch_route<T: OscRoute>(
    segments: &[&str],
    msg: &OscMessage,
    reaper: &Reaper,
    osc_sender: &Sender<OscPacket>,
) {
    let is_query = segments.last() == Some(&"?");
    let match_segments = if is_query {
        &segments[..segments.len() - 1]
    } else {
        segments
    };

    if let Some(selector_params) = T::extract_selector(match_segments) {
        if is_query {
            match T::collect_data(&selector_params, reaper) {
                Ok(send_params) => {
                    T::build_packets(send_params, reaper)
                        .into_iter()
                        .for_each(|packet| {
                            osc_sender.send(packet).unwrap();
                        });
                }
                Err(e) => {
                    eprintln!("Query failed: {:?}", e);
                }
            }
        } else {
            T::receive(selector_params, msg, reaper).unwrap_or_else(|e| {
                eprintln!("Receive failed: {:?}", e);
            });
        }
    }
}

struct ArpadSurface {
    osc_sender: Sender<OscPacket>,
    sock: UdpSocket,
    reaper: Reaper,
    poll_manager: PollManager,
    known_track_guids: RefCell<HashSet<String>>,
    known_fx_guids: RefCell<HashSet<String>>,
}

impl std::fmt::Debug for ArpadSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("ArpadSurface")
            .field("osc_sender", &"...")
            .field("sock", &"...")
            .field("reaper", &"...")
            .field("poll_manager", &"[PollManager omitted]")
            .finish()
    }
}

impl ControlSurface for ArpadSurface {
    fn set_track_list_change(&self) {
        let mut temp_guids = HashSet::new();
        for i in 0..self.reaper.count_tracks(CurrentProject) {
            let track = self.reaper.get_track(CurrentProject, i).unwrap();
            let guid = get_track_guid(&self.reaper, track);
            temp_guids.insert(guid.clone());
            let track_idx = get_track_idx(&self.reaper, track);
            TrackIndexRoute::build_packets(
                TrackIndexData {
                    track,
                    index: track_idx as i32,
                },
                &self.reaper,
            )
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
            unsafe {
                for i in 0..self
                    .reaper
                    .get_track_num_sends(track, reaper_medium::TrackSendCategory::Send)
                {
                    let dest = self
                        .reaper
                        .get_track_send_info_desttrack(
                            track,
                            reaper_medium::TrackSendDirection::Send,
                            i,
                        )
                        .unwrap();
                    TrackSendGuidRoute::build_packets(
                        TrackSendGuidArgs {
                            track,
                            send_index: i as i32,
                            send_guid: get_track_guid(&self.reaper, dest),
                        },
                        &self.reaper,
                    )
                    .into_iter()
                    .for_each(|packet| {
                        self.osc_sender.send(packet).unwrap();
                    });
                }
            }
        }
        let mut known_guids = self.known_track_guids.borrow_mut();
        for guid in known_guids.difference(&temp_guids) {
            TrackDeleteRoute::build_packets(guid.clone(), &self.reaper)
                .into_iter()
                .for_each(|packet| {
                    self.osc_sender.send(packet).unwrap();
                });
        }
        known_guids.clear();
        known_guids.extend(temp_guids.iter().cloned());
    }
    // This is also called when track color changes!
    fn set_track_title(&self, args: reaper_medium::SetTrackTitleArgs) {
        TrackNameRoute::build_packets(
            TrackNameData {
                track: args.track,
                name: args.name.to_string(),
            },
            &self.reaper,
        )
        .into_iter()
        .for_each(|packet| {
            self.osc_sender.send(packet).unwrap();
        });
        let color = unsafe {
            self.reaper
                .get_set_media_track_info_get_custom_color(args.track)
                .color
        };
        let rgb_color = self.reaper.color_from_native(color);
        TrackColorRoute::build_packets(
            TrackColorArgs {
                track: args.track,
                r: rgb_color.r,
                g: rgb_color.g,
                b: rgb_color.b,
            },
            &self.reaper,
        )
        .into_iter()
        .for_each(|packet| {
            self.osc_sender.send(packet).unwrap();
        });
    }
    fn set_surface_volume(&self, args: reaper_medium::SetSurfaceVolumeArgs) {
        TrackVolumeRoute::build_packets(args, &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
    }
    fn set_surface_pan(&self, args: reaper_medium::SetSurfacePanArgs) {
        TrackPanRoute::build_packets(args, &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
    }
    fn set_surface_mute(&self, args: reaper_medium::SetSurfaceMuteArgs) {
        TrackMuteRoute::build_packets(args, &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
    }
    fn set_surface_solo(&self, args: reaper_medium::SetSurfaceSoloArgs) {
        TrackSoloRoute::build_packets(args, &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
    }
    fn set_surface_rec_arm(&self, args: reaper_medium::SetSurfaceRecArmArgs) {
        TrackRecArmRoute::build_packets(args, &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
    }
    fn set_surface_selected(&self, args: reaper_medium::SetSurfaceSelectedArgs) {
        TrackSelectedRoute::build_packets(args, &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
    }
    fn ext_set_send_volume(&self, args: reaper_medium::ExtSetSendVolumeArgs) -> i32 {
        TrackSendVolumeRoute::build_packets(args, &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
        0
    }
    fn ext_set_send_pan(&self, args: reaper_medium::ExtSetSendPanArgs) -> i32 {
        TrackSendPanRoute::build_packets(args, &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
        0
    }
    fn ext_set_fx_param(&self, args: reaper_medium::ExtSetFxParamArgs) -> i32 {
        let fx_name = unsafe {
            self.reaper
                .track_fx_get_fx_name(
                    args.track,
                    reaper_medium::TrackFxLocation::NormalFxChain(args.fx_index),
                    512,
                )
                .unwrap_or_default()
        };
        let param_name = unsafe {
            self.reaper
                .track_fx_get_param_name(
                    args.track,
                    reaper_medium::TrackFxLocation::NormalFxChain(args.fx_index),
                    args.param_index,
                    512,
                )
                .unwrap_or_default()
        };
        // let value_normalized = unsafe {
        //     self.reaper.track_fx_get_param_normalized(
        //         args.track,
        //         reaper_medium::TrackFxLocation::NormalFxChain(args.fx_index),
        //         args.param_index,
        //     )
        // };
        let formatted_value = match unsafe {
            self.reaper.track_fx_get_formatted_param_value(
                args.track,
                reaper_medium::TrackFxLocation::NormalFxChain(args.fx_index),
                args.param_index,
                512,
            )
        } {
            Ok(value) => Some(reaper_string_lossy(value)),
            Err(..) => None,
        };
        let step_size = unsafe {
            self.reaper.track_fx_get_parameter_step_sizes(
                args.track,
                reaper_medium::TrackFxLocation::NormalFxChain(args.fx_index),
                args.param_index,
            )
        };
        let (is_toggle, normal_step, small_step, large_step) = match step_size {
            Some(step_size) => match step_size {
                reaper_medium::GetParameterStepSizesResult::Normal {
                    normal_step,
                    small_step,
                    large_step,
                } => (false, Some(normal_step), small_step, large_step),
                reaper_medium::GetParameterStepSizesResult::Toggle => (true, None, None, None),
            },
            None => (false, None, None, None),
        };
        let ex_result = unsafe {
            self.reaper.track_fx_get_param_ex(
                args.track,
                reaper_medium::TrackFxLocation::NormalFxChain(args.fx_index),
                args.param_index,
            )
        };
        let named_config_value = match unsafe {
            self.reaper.track_fx_get_named_config_parm_as_string(
                args.track,
                reaper_medium::TrackFxLocation::NormalFxChain(args.fx_index),
                param_name.clone(),
                512,
            )
        } {
            Ok(value) => Some(value.to_string()),
            Err(..) => None,
        };
        // TODO: there is too much stuff in this struct
        let param_data = TrackFXParamData {
            track_guid: get_track_guid(&self.reaper, args.track),
            fx_idx: args.fx_index,
            param_idx: args.param_index,
            param_info: ParamInfo {
                fx_name: fx_name.into_string(),
                name: param_name.into_string(),
                value: ex_result.current_value,
                value_normalized: args.param_value.get(),
                formatted_value,
                named_config_value,
                toggle: is_toggle,
                toggle_true_val: None,
                toggle_false_val: None,
                normal_step,
                large_step,
                small_step,
                min: ex_result.min_value,
                max: ex_result.max_value,
                mid: ex_result.mid_value,
            },
        };
        TrackFXParamValueNormalizedRoute::build_packets(param_data.clone(), &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
        TrackFXParamFormattedValueRoute::build_packets(param_data, &self.reaper)
            .into_iter()
            .for_each(|packet| {
                self.osc_sender.send(packet).unwrap();
            });
        0 // TODO: is this correct?
    }
    fn ext_set_fx_change(&self, args: reaper_medium::ExtSetFxChangeArgs) -> i32 {
        let fx_count = unsafe { self.reaper.track_fx_get_count(args.track) };
        // Used to mark fx GUIDs  as deleted
        let temp_guids = &mut HashSet::new();
        for fx_idx in 0..fx_count {
            let data = TrackFXGuidRoute::collect_data(
                &TrackFXSelector {
                    track_guid: get_track_guid(&self.reaper, args.track),
                    fx_idx,
                },
                &self.reaper,
            )
            .unwrap();
            TrackFXGuidRoute::build_packets(data.clone(), &self.reaper)
                .into_iter()
                .for_each(|packet| {
                    self.osc_sender.send(packet).unwrap();
                });
            temp_guids.insert(data.1.clone());
            let data = TrackFXNameRoute::collect_data(
                &TrackFXSelector {
                    track_guid: get_track_guid(&self.reaper, args.track),
                    fx_idx,
                },
                &self.reaper,
            )
            .unwrap_or_else(|e| {
                println!("fx_id: {}", fx_idx);
                eprintln!("Error: {:?}", e);
                panic!("Failed to collect data for TrackFXNameRoute");
            });
            TrackFXNameRoute::build_packets(data, &self.reaper)
                .into_iter()
                .for_each(|packet| {
                    self.osc_sender.send(packet).unwrap();
                });
            let data = TrackFXEnabledRoute::collect_data(
                &TrackFXSelector {
                    track_guid: get_track_guid(&self.reaper, args.track),
                    fx_idx,
                },
                &self.reaper,
            )
            .unwrap();
            TrackFXEnabledRoute::build_packets(data, &self.reaper)
                .into_iter()
                .for_each(|packet| {
                    self.osc_sender.send(packet).unwrap();
                });
        }
        let mut known_guids = self.known_fx_guids.borrow_mut();
        for guid in known_guids.difference(temp_guids) {
            FxDeleteRoute::build_packets(guid.clone(), &self.reaper)
                .into_iter()
                .for_each(|packet| {
                    self.osc_sender.send(packet).unwrap();
                });
        }
        known_guids.clear();
        known_guids.extend(temp_guids.iter().cloned());
        0
    }
    fn ext_set_fx_enabled(&self, args: reaper_medium::ExtSetFxEnabledArgs) -> i32 {
        let fx_idx = match args.fx_location {
            reaper_medium::VersionDependentTrackFxLocation::Old(idx) => idx,
            reaper_medium::VersionDependentTrackFxLocation::New(location) => match location {
                reaper_medium::TrackFxLocation::NormalFxChain(idx) => idx,
                _ => {
                    eprintln!("Unsupported fx_location: {:?}", location);
                    return 0;
                }
            },
        };
        let fx_guid = unsafe {
            self.reaper
                .track_fx_get_fx_guid(
                    args.track,
                    reaper_medium::TrackFxLocation::NormalFxChain(fx_idx),
                )
                .unwrap()
        };

        TrackFXEnabledRoute::build_packets(
            (
                TrackFXSelector {
                    track_guid: get_track_guid(&self.reaper, args.track),
                    fx_idx,
                },
                args.is_enabled,
                guid_to_string(fx_guid),
            ),
            &self.reaper,
        )
        .into_iter()
        .for_each(|packet| {
            self.osc_sender.send(packet).unwrap();
        });
        0
    }
    fn run(&mut self) {
        self.poll_manager.poll_all(&self.osc_sender);
        let mut buf = [0u8; rosc::decoder::MTU];
        loop {
            match self.sock.recv_from(&mut buf) {
                Ok((size, _addr)) => {
                    if let Ok((_addr, packet)) = rosc::decoder::decode_udp(&buf[..size]) {
                        handle_packet(self.reaper.clone(), packet, &self.osc_sender);
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    // No data available, exit loop
                    break;
                }
                Err(e) => {
                    eprintln!("OSC receive error: {:?}", e);
                    break;
                }
            }
        }
    }
}

// Spawn the OSC sending thread
fn start_sender_thread(dev_addr: SocketAddrV4, sock: UdpSocket, osc_receiver: Receiver<OscPacket>) {
    thread::spawn(move || {
        for msg in osc_receiver.iter() {
            println!("OSC send: {:?}", msg);
            if let Ok(buf) = encoder::encode(&msg) {
                match sock.send_to(buf.as_slice(), dev_addr) {
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("OSC send error: {:?}", e);
                    }
                }
            }
        }
    });
}

fn start_heartbeat_thread(dev_addr: SocketAddrV4, sock: UdpSocket) {
    thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        if let Ok(buf) = encoder::encode(&HelloRoute::build_packet()) {
            match sock.send_to(buf.as_slice(), dev_addr) {
                Ok(_) => {}
                Err(e) => {
                    eprintln!("OSC send error: {:?}", e);
                }
            }
        }
    });
}

fn parse_osc_address(addr: &str) -> Vec<&str> {
    addr.split('/').filter(|s| !s.is_empty()).collect()
}

fn handle_packet(reaper: Reaper, packet: OscPacket, osc_sender: &Sender<OscPacket>) {
    match packet {
        OscPacket::Message(msg) => {
            println!("OSC message: {:?}", msg);
            let segments = parse_osc_address(&msg.addr);
            dispatch_route::<NumTracksRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackAllGuidsRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackNameRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackSelectedRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackVolumeRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackPanRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackMuteRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackSoloRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackRecArmRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackSendVolumeRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackSendPanRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackColorRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackFXGuidRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackFXNameRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackFXInstantiateRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackFXEnabledRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackFXParamCountRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackFXParamNameRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackFXParamValueNormalizedRoute>(
                &segments, &msg, &reaper, osc_sender,
            );
            dispatch_route::<TrackFXParamMinRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackFXParamMaxRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<TrackFXInfoRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<FxDeleteRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<AllFxInfoRoute>(&segments, &msg, &reaper, osc_sender);
            dispatch_route::<AllTracksRoute>(&segments, &msg, &reaper, osc_sender);
        }
        OscPacket::Bundle(bundle) => {
            println!("OSC bundle: {:?}", bundle);
        }
    }
}

const HOST_ADDR: &str = "0.0.0.0:9090";
const DEVICE_ADDR: &str = "0.0.0.0:9091";

#[reaper_extension_plugin]
fn plugin_main(context: PluginContext) -> Result<(), Box<dyn Error>> {
    fn get_addr_from_arg(arg: &str) -> SocketAddrV4 {
        SocketAddrV4::from_str(arg).unwrap()
    }
    let host_addr = get_addr_from_arg(HOST_ADDR);
    let dev_addr = get_addr_from_arg(DEVICE_ADDR);
    let sock = UdpSocket::bind(host_addr).unwrap();
    sock.set_nonblocking(true)?;
    let (osc_sender, osc_receiver) = bounded(128); // buffer size as needed
    start_sender_thread(dev_addr, sock.try_clone().unwrap(), osc_receiver);

    let mut session = reaper_medium::ReaperSession::load(context);
    let reaper = session.reaper().clone();
    let mut poll_manager = PollManager::new();
    poll_manager.add_source(Box::new(TrackColorPollSource::new(reaper.clone())));
    // add additional polling sources here
    let mut arpad = ArpadSurface {
        sock: sock.try_clone().unwrap(),
        osc_sender,
        reaper: reaper.clone(),
        poll_manager,
        known_track_guids: RefCell::new(HashSet::new()),
        known_fx_guids: RefCell::new(HashSet::new()),
    };
    arpad.run();
    match session.plugin_register_add_csurf_inst(Box::new(arpad)) {
        Ok(_) => {}
        Err(_) => {
            println!("Failed to load csurf");
        }
    }
    let _ = REAPER_SESSION.set(Fragile::new(session));

    start_heartbeat_thread(dev_addr, sock.try_clone().unwrap());

    Ok(())
}
static REAPER_SESSION: OnceLock<Fragile<ReaperSession>> = OnceLock::new();
