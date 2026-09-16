use std::borrow::Cow;
use std::ffi::CStr;
use std::os::raw::c_char;
use std::ptr;
use std::time::SystemTime;

use reaper_medium::{ProjectContext::CurrentProject, ReaperString};
use rosc::{OscBundle, OscMessage, OscPacket, OscTime, OscType};

use crate::{get_track_by_guid, get_track_guid, OscRoute, Reaper, ReceiverError, RouteError};

fn fx_guid_to_string(guid: reaper_low::raw::GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        guid.Data1,
        guid.Data2,
        guid.Data3,
        guid.Data4[0],
        guid.Data4[1],
        guid.Data4[2],
        guid.Data4[3],
        guid.Data4[4],
        guid.Data4[5],
        guid.Data4[6],
        guid.Data4[7]
    )
}

fn reaper_string_lossy(rs: ReaperString) -> String {
    let cstr = rs.into_inner(); // CString
    cstr.to_string_lossy().into_owned() // replaces invalid UTF-8 with �
}

#[derive(Clone, Default)]
pub struct ParamInfo {
    pub fx_name: String,
    pub name: String,
    pub value: f64,
    pub value_normalized: f64,
    pub formatted_value: Option<String>,
    pub min: f64,
    pub max: f64,
    pub mid: f64,
    pub toggle: bool,
    pub toggle_true_val: Option<String>,
    pub toggle_false_val: Option<String>,
    pub normal_step: Option<f64>,
    pub small_step: Option<f64>,
    pub large_step: Option<f64>,
    pub named_config_value: Option<String>,
}
#[derive(Clone)]
pub struct PresumedEnumVariants {
    pub param_idx: u32,
    pub values: Vec<(usize, String)>,
}
#[derive(Clone)]
pub struct FxInfo {
    pub name: String,
    pub guid: reaper_low::raw::GUID,
    pub enabled: bool,
    pub num_params: u32,
    pub params: Vec<ParamInfo>,
    pub presumed_enum_values: Vec<PresumedEnumVariants>,
}

#[derive(Clone, Debug)]
pub struct TrackFXSelector {
    pub track_guid: String,
    pub fx_idx: u32,
}

#[derive(Clone)]
pub struct TrackFXParamSelector {
    track_guid: String,
    fx_idx: u32,
    param_idx: u32,
}
#[derive(Clone)]
pub struct TrackFXParamData {
    pub track_guid: String,
    pub fx_idx: u32,
    pub param_idx: u32,
    pub param_info: ParamInfo,
}

/// @osc-doc
/// @readable
/// @writeable
/// OSC Address: /fx/{fx_guid}/delete
/// - params:
///   - fx_guid (uuid): unique identifier for the FX
pub struct FxDeleteRoute;

impl OscRoute for FxDeleteRoute {
    type Data = String;
    type Selector = String;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fx", fx_guid, "delete"] => Some(fx_guid.to_string()),
            _ => None,
        }
    }

    fn build_packets(data: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fx/{}/delete", data).to_string(),
            args: vec![],
        })]
    }

    fn collect_data(selector: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        for track_idx in 0..reaper.count_tracks(CurrentProject) {
            let track = reaper.get_track(CurrentProject, track_idx).unwrap();
            unsafe {
                for fx_idx in 0..reaper.track_fx_get_count(track) {
                    let fx_guid = reaper
                        .track_fx_get_fx_guid(
                            track,
                            reaper_medium::TrackFxLocation::NormalFxChain(fx_idx),
                        )
                        .unwrap();
                    if fx_guid_to_string(fx_guid) == *selector {
                        return Ok(selector.clone());
                    }
                }
            }
        }
        Err(RouteError::GuidNotFound(selector.clone()))
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/name
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
/// - args:
///   - name (string): name of the FX
/// - readonly_args:
///   - guid (uuid): unique identifier for the FX
pub struct TrackFXNameRoute;

impl OscRoute for TrackFXNameRoute {
    type Data = (TrackFXSelector, String, String);
    type Selector = TrackFXSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "name"] => Some(TrackFXSelector {
                track_guid: track_guid.to_string(),
                fx_idx: fx_idx.parse().ok()?,
            }),
            _ => None,
        }
    }

    fn build_packets(data: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/fx/{}/name", data.0.track_guid, data.0.fx_idx).to_string(),
            args: vec![OscType::String(data.1), OscType::String(data.2)],
        })]
    }

    fn collect_data(selector: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        let track = get_track_by_guid(reaper, &selector.track_guid)?;
        unsafe {
            let fx_name = reaper
                .track_fx_get_fx_name(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(selector.fx_idx),
                    1024, // Name length in bytes TODO: what size makes sense here?
                )
                .unwrap();
            let fx_guid = reaper
                .track_fx_get_fx_guid(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(selector.fx_idx),
                )
                .unwrap();
            Ok((
                selector.clone(),
                fx_name.to_string(),
                fx_guid_to_string(fx_guid),
            ))
        }
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/guid
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
/// - args:
///   - guid (uuid): unique identifier for the FX
pub struct TrackFXGuidRoute;

impl OscRoute for TrackFXGuidRoute {
    type Data = (TrackFXSelector, String);
    type Selector = TrackFXSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "guid"] => Some(TrackFXSelector {
                track_guid: track_guid.to_string(),
                fx_idx: fx_idx.parse().ok()?,
            }),
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/fx/{}/guid", args.0.track_guid, args.0.fx_idx).to_string(),
            args: vec![OscType::String(args.1)],
        })]
    }

    fn collect_data(params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let fx_guid = reaper
                .track_fx_get_fx_guid(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(params.fx_idx),
                )
                .unwrap();
            Ok((params.clone(), fx_guid_to_string(fx_guid)))
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/enabled
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
/// - args:
///   - enabled (bool): true if the FX is enabled
/// - readonly_args:
///   - guid (uuid): unique identifier for the FX
pub struct TrackFXEnabledRoute;
impl OscRoute for TrackFXEnabledRoute {
    type Data = (TrackFXSelector, bool, String);
    type Selector = TrackFXSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "enabled"] => Some(TrackFXSelector {
                track_guid: track_guid.to_string(),
                fx_idx: fx_idx.parse().ok()?,
            }),
            _ => None,
        }
    }

    fn receive(
        selector: Self::Selector,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &selector.track_guid)?;
        let enabled = msg.args[0].clone().bool().unwrap();
        unsafe {
            Ok(reaper.track_fx_set_enabled(
                track,
                reaper_medium::TrackFxLocation::NormalFxChain(selector.fx_idx),
                enabled,
            ))
        }
    }

    fn build_packets(data: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/fx/{}/enabled", data.0.track_guid, data.0.fx_idx).to_string(),
            args: vec![OscType::Bool(data.1), OscType::String(data.2)],
        })]
    }

    fn collect_data(selector: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        let track = get_track_by_guid(reaper, &selector.track_guid)?;
        let fx_guid = unsafe {
            reaper
                .track_fx_get_fx_guid(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(selector.fx_idx),
                )
                .unwrap()
        };
        unsafe {
            Ok((
                selector.clone(),
                reaper.track_fx_get_enabled(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(selector.fx_idx),
                ),
                fx_guid_to_string(fx_guid),
            ))
        }
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/param_count
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
/// - args:
///   - param_count (int): number of parameters for the FX
/// - readonly_args:
///   - guid (uuid): unique identifier for the FX
pub struct TrackFXParamCountRoute;

impl OscRoute for TrackFXParamCountRoute {
    type Data = (u32, String);
    type Selector = (String, u32); // (track_guid, fx_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "param_count"] => {
                Some((track_guid.to_string(), fx_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: "/track/{track_guid}/fx/{fx_idx}/param_count".to_string(),
            args: vec![OscType::Int(args.0 as i32)],
        })]
    }

    fn collect_data(params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        let track = get_track_by_guid(reaper, &params.0)?;
        unsafe {
            let num_params = reaper.track_fx_get_num_params(
                track,
                reaper_medium::TrackFxLocation::NormalFxChain(params.1),
            );
            let fx_guid = reaper
                .track_fx_get_fx_guid(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(params.1),
                )
                .unwrap();
            Ok((num_params, fx_guid_to_string(fx_guid)))
        }
    }
}

/// @osc-doc
/// @writeable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/instantiate
/// - params:
///  - track_guid (uuid): unique identifier for the track
///  - fx_idx (int): index of the FX on the track
/// - args:
///  - fx_name (string): unique identifier for the FX to instantiate
pub struct TrackFXInstantiateRoute;

impl OscRoute for TrackFXInstantiateRoute {
    type Data = (TrackFXSelector, String); // (track_guid, fx_idx, fx_name)
    type Selector = TrackFXSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "instantiate"] => Some(TrackFXSelector {
                track_guid: track_guid.to_string(),
                fx_idx: fx_idx.parse().ok()?,
            }),
            _ => None,
        }
    }

    fn receive(
        selector: Self::Selector,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &selector.track_guid)?;
        unsafe {
            reaper
                .track_fx_add_by_name_add(
                    track,
                    msg.args[0].clone().string().unwrap(),
                    reaper_medium::TrackFxChainType::NormalFxChain,
                    reaper_medium::AddFxBehavior::AlwaysAddAt(selector.fx_idx),
                )
                .map(|_| ())
                .map_err(ReceiverError::Reaper)
        }
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/param/{param_idx}/name
/// - params:
///  - track_guid (uuid): unique identifier for the track
///  - fx_idx (int): index of the FX on the track
///  - param_idx (int): index of the parameter
/// - args:
///  - param_name (string): name of the parameter
pub struct TrackFXParamNameRoute;

impl OscRoute for TrackFXParamNameRoute {
    type Data = TrackFXParamData;
    type Selector = TrackFXParamSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "param", param_idx, "name"] => {
                Some(TrackFXParamSelector {
                    track_guid: track_guid.to_string(),
                    fx_idx: fx_idx.parse().ok()?,
                    param_idx: param_idx.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!(
                "/track/{}/fx/{}/param/{}/name",
                args.track_guid, args.fx_idx, args.param_idx
            ),
            args: vec![OscType::String(args.param_info.name.clone())],
        })]
    }

    fn collect_data(selector: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok(TrackFXParamData {
            track_guid: selector.track_guid.clone(),
            fx_idx: selector.fx_idx,
            param_idx: selector.param_idx,
            param_info: collect_track_param_info(selector, reaper)?,
        })
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/param/{param_idx}/value_normalized
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
///   - param_idx (int): index of the parameter
/// - args:
///   - value_normalized (float): normalized value of the parameter
pub struct TrackFXParamValueNormalizedRoute;

impl OscRoute for TrackFXParamValueNormalizedRoute {
    type Data = TrackFXParamData;
    type Selector = TrackFXParamSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "param", param_idx, "value_normalized"] => {
                Some(TrackFXParamSelector {
                    track_guid: track_guid.to_string(),
                    fx_idx: fx_idx.parse().ok()?,
                    param_idx: param_idx.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    fn receive(
        params: Self::Selector,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            reaper
                .track_fx_set_param_normalized(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(params.fx_idx),
                    params.param_idx,
                    reaper_medium::ReaperNormalizedFxParamValue::from(
                        msg.args[0].clone().float().unwrap() as f64,
                    ),
                )
                .map_err(ReceiverError::Reaper)
        }
    }

    fn build_packets(data: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!(
                "/track/{}/fx/{}/param/{}/value_normalized",
                data.track_guid, data.fx_idx, data.param_idx
            ),
            args: vec![OscType::Float(data.param_info.value_normalized as f32)],
        })]
    }

    fn collect_data(selector: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        collect_track_param_info(selector, reaper).unwrap();
        Ok(TrackFXParamData {
            track_guid: selector.track_guid.clone(),
            fx_idx: selector.fx_idx,
            param_idx: selector.param_idx,
            param_info: collect_track_param_info(selector, reaper)?,
        })
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/param/{param_idx}/toggle
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
///   - param_idx (int): index of the parameter
/// - args:
///  - toggle (bool): true if the parameter is a toggle
pub struct TrackFxParamToggleRoute;
impl OscRoute for TrackFxParamToggleRoute {
    type Data = TrackFXParamData;
    type Selector = TrackFXParamSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "param", param_idx, "toggle"] => {
                Some(TrackFXParamSelector {
                    track_guid: track_guid.to_string(),
                    fx_idx: fx_idx.parse().ok()?,
                    param_idx: param_idx.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!(
                "/track/{}/fx/{}/param/{}/toggle",
                args.track_guid, args.fx_idx, args.param_idx
            ),
            args: vec![OscType::Bool(args.param_info.toggle)],
        })]
    }

    fn collect_data(params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        collect_track_param_info(params, reaper).unwrap();
        Ok(TrackFXParamData {
            track_guid: params.track_guid.clone(),
            fx_idx: params.fx_idx,
            param_idx: params.param_idx,
            param_info: collect_track_param_info(params, reaper)?,
        })
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/param/{param_idx}/step_sizes
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
///   - param_idx (int): index of the parameter
/// - args:
///   - normal_step (float): normal step size of the parameter
///   - small_step (float): small step size of the parameter
///   - large_step (float): large step size of the parameter
pub struct TrackFXParamStepSizesRoute;
impl OscRoute for TrackFXParamStepSizesRoute {
    type Data = TrackFXParamData;
    type Selector = TrackFXParamSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "param", param_idx, "step_sizes"] => {
                Some(TrackFXParamSelector {
                    track_guid: track_guid.to_string(),
                    fx_idx: fx_idx.parse().ok()?,
                    param_idx: param_idx.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!(
                "/track/{}/fx/{}/param/{}/step_sizes",
                args.track_guid, args.fx_idx, args.param_idx
            ),
            args: vec![
                OscType::Float(args.param_info.normal_step.unwrap_or_default() as f32),
                OscType::Float(args.param_info.small_step.unwrap_or_default() as f32),
                OscType::Float(args.param_info.large_step.unwrap_or_default() as f32),
            ],
        })]
    }

    fn collect_data(params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        collect_track_param_info(params, reaper).unwrap();
        Ok(TrackFXParamData {
            track_guid: params.track_guid.clone(),
            fx_idx: params.fx_idx,
            param_idx: params.param_idx,
            param_info: collect_track_param_info(params, reaper)?,
        })
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/param/{param_idx}/value
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
///   - param_idx (int): index of the parameter
/// - args:
///   - value (float): value of the parameter
pub struct TrackFXParamValueRoute;
impl OscRoute for TrackFXParamValueRoute {
    type Data = TrackFXParamData;
    type Selector = TrackFXParamSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "param", param_idx, "value"] => {
                Some(TrackFXParamSelector {
                    track_guid: track_guid.to_string(),
                    fx_idx: fx_idx.parse().ok()?,
                    param_idx: param_idx.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Bundle(OscBundle {
            timetag: OscTime::try_from(SystemTime::now()).unwrap(),
            content: vec![
                OscPacket::Message(OscMessage {
                    addr: format!(
                        "/track/{}/fx/{}/param/{}/value",
                        args.track_guid, args.fx_idx, args.param_idx
                    ),
                    args: vec![OscType::Float(args.param_info.value as f32)],
                }),
                // OscPacket::Message(OscMessage {
                //     addr: format!(
                //         "/track/{}/fx/{}/param/{}/value_nomalized",
                //         args.track_guid, args.fx_idx, args.param_idx
                //     ),
                //     args: vec![OscType::Float(args.param_info.value_normalized as f32)],
                // }),
                //
                // TODO: probably use the existing build_packets for TrackFXParamFormattedValueRoute here instead of duplicating the code.
                OscPacket::Message(OscMessage {
                    addr: format!(
                        "/track/{}/fx/{}/param/{}/formatted_value",
                        args.track_guid, args.fx_idx, args.param_idx
                    ),
                    args: vec![OscType::String(
                        args.param_info.formatted_value.clone().unwrap_or_default(),
                    )],
                }),
            ],
        })]
    }

    fn collect_data(params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        collect_track_param_info(params, reaper).unwrap();
        Ok(TrackFXParamData {
            track_guid: params.track_guid.clone(),
            fx_idx: params.fx_idx,
            param_idx: params.param_idx,
            param_info: collect_track_param_info(params, reaper)?,
        })
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/param/{param_idx}/formatted_value
/// - params:
///  - track_guid (uuid): unique identifier for the track
///  - fx_idx (int): index of the FX on the track
///  - param_idx (int): index of the parameter
/// - args:
///   - formatted_value (string): formatted value of the parameter
pub struct TrackFXParamFormattedValueRoute;
impl OscRoute for TrackFXParamFormattedValueRoute {
    type Data = TrackFXParamData;
    type Selector = TrackFXParamSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "param", param_idx, "formatted_value"] => {
                Some(TrackFXParamSelector {
                    track_guid: track_guid.to_string(),
                    fx_idx: fx_idx.parse().ok()?,
                    param_idx: param_idx.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!(
                "/track/{}/fx/{}/param/{}/formatted_value",
                args.track_guid, args.fx_idx, args.param_idx
            ),
            args: vec![OscType::String(
                args.param_info.formatted_value.clone().unwrap_or_default(),
            )],
        })]
    }

    fn collect_data(params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        collect_track_param_info(params, reaper).unwrap();
        Ok(TrackFXParamData {
            track_guid: params.track_guid.clone(),
            fx_idx: params.fx_idx,
            param_idx: params.param_idx,
            param_info: collect_track_param_info(params, reaper)?,
        })
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/param/{param_idx}/min
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
///   - param_idx (int): index of the parameter
/// - args:
///   - min (float): minimum value of the parameter
pub struct TrackFXParamMinRoute;
impl OscRoute for TrackFXParamMinRoute {
    type Data = TrackFXParamData;
    type Selector = TrackFXParamSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "param", param_idx, "min"] => {
                Some(TrackFXParamSelector {
                    track_guid: track_guid.to_string(),
                    fx_idx: fx_idx.parse().ok()?,
                    param_idx: param_idx.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Bundle(OscBundle {
            timetag: OscTime::try_from(SystemTime::now()).unwrap(),
            content: vec![OscPacket::Message(OscMessage {
                addr: format!(
                    "/track/{}/fx/{}/param/{}/min",
                    args.track_guid, args.fx_idx, args.param_idx
                ),
                args: vec![OscType::Float(args.param_info.min as f32)],
            })],
        })]
    }

    fn collect_data(params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        collect_track_param_info(params, reaper).unwrap();
        Ok(TrackFXParamData {
            track_guid: params.track_guid.clone(),
            fx_idx: params.fx_idx,
            param_idx: params.param_idx,
            param_info: collect_track_param_info(params, reaper)?,
        })
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/param/{param_idx}/max
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
///   - param_idx (int): index of the parameter
/// - args:
///   - max (float): maximum value of the parameter
pub struct TrackFXParamMaxRoute;
impl OscRoute for TrackFXParamMaxRoute {
    type Data = TrackFXParamData;
    type Selector = TrackFXParamSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "param", param_idx, "max"] => {
                Some(TrackFXParamSelector {
                    track_guid: track_guid.to_string(),
                    fx_idx: fx_idx.parse().ok()?,
                    param_idx: param_idx.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Bundle(OscBundle {
            timetag: OscTime::try_from(SystemTime::now()).unwrap(),
            content: vec![
                OscPacket::Message(OscMessage {
                    addr: format!(
                        "/track/{}/fx/{}/param/{}/max",
                        args.track_guid, args.fx_idx, args.param_idx
                    ),
                    args: vec![OscType::Float(args.param_info.max as f32)],
                }),
                // TODO: step size?
            ],
        })]
    }

    fn collect_data(params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        collect_track_param_info(params, reaper).unwrap();
        Ok(TrackFXParamData {
            track_guid: params.track_guid.clone(),
            fx_idx: params.fx_idx,
            param_idx: params.param_idx,
            param_info: collect_track_param_info(params, reaper)?,
        })
    }
}

/// @osc-doc
/// @queryable
/// Replies with many OSC messages reporting the folowing:
///   guid (uuid): unique identifier for the FX
///   name (string): name of the FX
///   param_count (int): number of parameters for the FX
///   for each param:
///     param_idx (int): index of the parameter
///     param_name (string): name of the parameter
///     param_value (float): current value of the parameter, normalized to 0.
///     param_min (float): minimum value of the parameter, normalized to 0. TODO: what here?
///     param_max (float): maximum value of the parameter, normalized to 1.0
/// OSC Address: /track/{track_guid}/fx/{fx_idx}/info
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - fx_idx (int): index of the FX on the track
pub struct TrackFXInfoRoute;
pub struct TrackFXInfoData {
    pub track_guid: String,
    pub fx_idx: u32,
    pub fx_info: FxInfo,
}

impl OscRoute for TrackFXInfoRoute {
    type Data = TrackFXInfoData;
    type Selector = TrackFXSelector;

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["track", track_guid, "fx", fx_idx, "info"] => Some(TrackFXSelector {
                track_guid: track_guid.to_string(),
                fx_idx: fx_idx.parse().ok()?,
            }),
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        let mut packets = vec![];
        packets.extend(TrackFXGuidRoute::build_packets(
            (
                TrackFXSelector {
                    track_guid: args.track_guid.clone(),
                    fx_idx: args.fx_idx,
                },
                fx_guid_to_string(args.fx_info.guid),
            ),
            _reaper,
        ));
        packets.extend(TrackFXNameRoute::build_packets(
            (
                TrackFXSelector {
                    track_guid: args.track_guid.clone(),
                    fx_idx: args.fx_idx,
                },
                args.fx_info.name.clone(),
                fx_guid_to_string(args.fx_info.guid.clone()),
            ),
            _reaper,
        ));
        packets.extend(TrackFXEnabledRoute::build_packets(
            (
                TrackFXSelector {
                    track_guid: args.track_guid.clone(),
                    fx_idx: args.fx_idx,
                },
                args.fx_info.enabled,
                fx_guid_to_string(args.fx_info.guid.clone()),
            ),
            _reaper,
        ));
        packets.extend(TrackFXParamCountRoute::build_packets(
            (
                args.fx_info.num_params,
                fx_guid_to_string(args.fx_info.guid.clone()),
            ),
            _reaper,
        ));
        for (param_idx, fx_param) in args.fx_info.params.iter().enumerate() {
            packets.extend(TrackFXParamNameRoute::build_packets(
                TrackFXParamData {
                    track_guid: args.track_guid.clone(),
                    fx_idx: args.fx_idx,
                    param_idx: param_idx as u32,
                    param_info: fx_param.clone(),
                },
                _reaper,
            ));
            packets.extend(TrackFXParamValueRoute::build_packets(
                TrackFXParamData {
                    track_guid: args.track_guid.clone(),
                    fx_idx: args.fx_idx,
                    param_idx: param_idx as u32,
                    param_info: fx_param.clone(),
                },
                _reaper,
            ));
            packets.extend(TrackFXParamFormattedValueRoute::build_packets(
                TrackFXParamData {
                    track_guid: args.track_guid.clone(),
                    fx_idx: args.fx_idx,
                    param_idx: param_idx as u32,
                    param_info: fx_param.clone(),
                },
                _reaper,
            ));
            packets.extend(TrackFXParamMinRoute::build_packets(
                TrackFXParamData {
                    track_guid: args.track_guid.clone(),
                    fx_idx: args.fx_idx,
                    param_idx: param_idx as u32,
                    param_info: fx_param.clone(),
                },
                _reaper,
            ));
            packets.extend(TrackFXParamMaxRoute::build_packets(
                TrackFXParamData {
                    track_guid: args.track_guid.clone(),
                    fx_idx: args.fx_idx,
                    param_idx: param_idx as u32,
                    param_info: fx_param.clone(),
                },
                _reaper,
            ));
        }
        packets
    }

    fn collect_data(params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let fx_name = reaper
                .track_fx_get_fx_name(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(params.fx_idx),
                    24, // Name length in bytes TODO: what size makes sense here?
                )
                .unwrap();
            let fx_guid = reaper
                .track_fx_get_fx_guid(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(params.fx_idx),
                )
                .unwrap();
            let num_params = reaper.track_fx_get_num_params(
                track,
                reaper_medium::TrackFxLocation::NormalFxChain(params.fx_idx),
            );
            let enabled = reaper.track_fx_get_enabled(
                track,
                reaper_medium::TrackFxLocation::NormalFxChain(params.fx_idx),
            );
            let mut fx_params = vec![];
            for param_idx in 0..num_params {
                fx_params.push(
                    collect_track_param_info(
                        &TrackFXParamSelector {
                            track_guid: params.track_guid.clone(),
                            fx_idx: params.fx_idx,
                            param_idx,
                        },
                        reaper,
                    )
                    .unwrap(),
                );
            }
            Ok(Self::Data {
                track_guid: params.track_guid.clone(),
                fx_idx: params.fx_idx,
                fx_info: FxInfo {
                    name: fx_name.to_string(),
                    guid: fx_guid,
                    enabled,
                    num_params,
                    params: fx_params,
                    presumed_enum_values: Vec::new(),
                },
            })
        }
    }
}

fn collect_track_param_info(
    params: &TrackFXParamSelector,
    reaper: &Reaper,
) -> Result<ParamInfo, RouteError> {
    let track = get_track_by_guid(reaper, &params.track_guid)?;
    let param_name = unsafe {
        reaper
            .track_fx_get_param_name(
                track,
                reaper_medium::TrackFxLocation::NormalFxChain(params.fx_idx),
                params.param_idx,
                128, // Name length in bytes TODO: what size makes sense here?
            )
            .unwrap()
    };
    let param_ex = unsafe {
        reaper.track_fx_get_param_ex(
            track,
            reaper_medium::TrackFxLocation::NormalFxChain(params.fx_idx),
            params.param_idx,
        )
    };
    let param_step_size = unsafe {
        reaper.track_fx_get_parameter_step_sizes(
            track,
            reaper_medium::TrackFxLocation::NormalFxChain(params.fx_idx),
            params.param_idx,
        )
    };
    // let (normal_step, small_step, large_step, toggle) = match param_step_size {
    //     Some(reaper_medium::GetParameterStepSizesResult::Normal {
    //         normal_step,
    //         small_step,
    //         large_step,
    //     }) => (Some(normal_step), small_step, large_step, true),
    //     Some(reaper_medium::GetParameterStepSizesResult::Toggle) => (None, None, None, true),
    //     None => (None, None, None, false),
    // };
    Ok(ParamInfo {
        name: param_name.to_string(),
        value: param_ex.current_value,
        formatted_value: None,
        min: param_ex.min_value,
        max: param_ex.max_value,
        mid: param_ex.mid_value,
        // normal_step,
        // small_step,
        // large_step,
        // toggle,
        ..Default::default()
    })
}

/// @osc-doc
/// @readable
/// OSC Address: /fxinfo/{ident}/name
/// - params:
///   - ident (string): unique identifier for the FX
/// - args:
///   - name (string): name of the FX
pub struct FxInfoNameRoute;
impl OscRoute for FxInfoNameRoute {
    type Data = (String, String); // (ident, name)
    type Selector = String; // ident

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "name"] => Some(ident.to_string()),
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/name", args.0).to_string(),
            args: vec![OscType::String(args.1)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), String::new()))
    }
}
///
/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param_count
/// - params:
///   - ident (string): unique identifier for the FX
/// - args:
///   - param_count (int): number of parameters for the FX
pub struct FxInfoParamCountRoute;

impl OscRoute for FxInfoParamCountRoute {
    type Data = (String, u32);
    type Selector = String; // ident

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param_count"] => Some(ident.to_string()),
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param_count", args.0).to_string(),
            args: vec![OscType::Int(args.1 as i32)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0))
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/name
/// - params:
///   - ident (string): unique identifier for the FX
///   - param_idx (int): index of the parameter
/// - args:
///   - param_name (string): name of the parameter
pub struct FxInfoParamNameRoute;

impl OscRoute for FxInfoParamNameRoute {
    type Data = (String, u32, String);
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "name"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/name", args.0, args.1).to_string(),
            args: vec![OscType::String(args.2)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0, String::new()))
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/min
/// - params:
///   - ident (string): unique identifier for the FX
///   - param_idx (int): index of the parameter
/// - args:
///   - param_min (float): minimum raw value of the parameter
pub struct FxInfoParamMinRoute;

impl OscRoute for FxInfoParamMinRoute {
    type Data = (String, u32, f64); // (ident, param_idx, param_min)
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "min"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/min", args.0, args.1).to_string(),
            args: vec![OscType::Float(args.2 as f32)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0, 0.0))
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/max
/// - params:
///   - ident (string): unique identifier for the FX
///   - param_idx (int): index of the parameter
/// - args:
///   - param_max (float): maximum raw value of the parameter
pub struct FxInfoParamMaxRoute;

impl OscRoute for FxInfoParamMaxRoute {
    type Data = (String, u32, f64); // (ident, param_idx, param_max)
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "max"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/max", args.0, args.1).to_string(),
            args: vec![OscType::Float(args.2 as f32)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0, 0.0))
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/toggle
/// - params:
///   - ident (string): unique identifier for the FX
///   - param_idx (int): index of the parameter
/// - args:
///   - toggle (bool): is this param toggleable?
pub struct FxInfoParamToggleRoute;

impl OscRoute for FxInfoParamToggleRoute {
    type Data = (String, u32, bool); // (ident, param_idx, toggle)
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "toggle"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/toggle", args.0, args.1).to_string(),
            args: vec![OscType::Bool(args.2)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0, false))
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/toggle_variants
/// - params:
///  - ident (string): unique identifier for the FX
///  - param_idx (int): index of the parameter
/// - args:
///  - true (string): name of the true variant
///  - false (string): name of the false variant
pub struct FxInfoParamToggleVariantsRoute;

impl OscRoute for FxInfoParamToggleVariantsRoute {
    type Data = (String, u32, String, String); // (ident, param_idx, true_variant, false_variant)
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "toggle_variants"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/toggle_variants", args.0, args.1).to_string(),
            args: vec![OscType::String(args.2), OscType::String(args.3)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0, String::new(), String::new()))
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/normal_step
/// - params:
///   - ident (string): unique identifier for the FX
///   - param_idx (int): index of the parameter
/// - args:
///   - normal_step (float): normal_step size
pub struct FxInfoParamNormalStepRoute;
impl OscRoute for FxInfoParamNormalStepRoute {
    type Data = (String, u32, f64); // (ident, param_idx, normal_step)
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "normal_step"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/normal_step", args.0, args.1).to_string(),
            args: vec![OscType::Float(args.2 as f32)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0, 0.0))
    }
}

/// @osc-docs
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/small_step
/// - params:
///   - ident (string): unique identifier for the FX
///   - param_idx (int): index of the parameter
/// - args:
///   - normal_step (float): small_step size
pub struct FxInfoParamSmallStepRoute;
impl OscRoute for FxInfoParamSmallStepRoute {
    type Data = (String, u32, f64); // (ident, param_idx, small_step)
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "small_step"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/small_step", args.0, args.1).to_string(),
            args: vec![OscType::Float(args.2 as f32)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0, 0.0))
    }
}

/// @osc-docs
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/large_step
/// - params:
///   - ident (string): unique identifier for the FX
///   - param_idx (int): index of the parameter
/// - args:
///   - normal_step (float): large_step size
pub struct FxInfoParamLargeStepRoute;
impl OscRoute for FxInfoParamLargeStepRoute {
    type Data = (String, u32, f64); // (ident, param_idx, large_step)
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "large_step"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/large_step", args.0, args.1).to_string(),
            args: vec![OscType::Float(args.2 as f32)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0, 0.0))
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/presumed_enum_variant
/// - params:
///   - ident (string): unique identifier for the FX
///   - param_idx (int): index of the parameter
/// - args:
///   - normalized_value (float)
///   - formatted_value (string)
pub struct FxInfoParamPresumedEnumVariant;
impl OscRoute for FxInfoParamPresumedEnumVariant {
    type Data = (String, u32, f64, String); // (ident, param_idx, normalized_value, formatted_value)
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "presumed_enum_variant"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/presumed_enum_variant", args.0, args.1).to_string(),
            args: vec![
                OscType::Float(args.2 as f32),
                OscType::String(args.3 as String),
            ],
        })]
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /fxinfo/{ident}/param/{param_idx}/formatted_value
/// - params:
///   - ident (string): unique identifier for the FX
///   - param_idx (int): index of the parameter
/// - args:
///   - formatted_value (string): formatted value of the parameter
pub struct FxInfoParamValueFormattedRoute;
impl OscRoute for FxInfoParamValueFormattedRoute {
    type Data = (String, u32, String); // (ident, param_idx, formatted_value)
    type Selector = (String, u32); // (ident, param_idx)

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo", ident, "param", param_idx, "formatted_value"] => {
                Some((ident.to_string(), param_idx.parse().ok()?))
            }
            _ => None,
        }
    }

    fn build_packets(args: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/fxinfo/{}/param/{}/formatted_value", args.0, args.1).to_string(),
            args: vec![OscType::String(args.2)],
        })]
    }

    fn collect_data(_params: &Self::Selector, _reaper: &Reaper) -> Result<Self::Data, RouteError> {
        Ok((String::new(), 0, String::new()))
    }
}

/// @osc-doc
/// @queryable
/// Replies with many OSC messages reporting the following for all FX on all tracks:
/// OSC Address: /fxinfo
pub struct AllFxInfoRoute;

impl OscRoute for AllFxInfoRoute {
    type Data = Vec<FxInfo>;
    type Selector = ();

    fn extract_selector(segments: &[&str]) -> Option<Self::Selector> {
        match segments {
            ["fxinfo"] => Some(()),
            _ => None,
        }
    }

    fn receive(
        _params: Self::Selector,
        _msg: &OscMessage,
        _reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        Ok(())
    }

    fn build_packets(fx_infos: Self::Data, _reaper: &Reaper) -> Vec<OscPacket> {
        fx_infos
            .iter()
            .flat_map(|fx_info| {
                let mut messages = vec![];
                let guid = fx_guid_to_string(fx_info.guid);
                let mut msg_content = vec![];
                msg_content.extend(FxInfoNameRoute::build_packets(
                    (fx_info.name.clone(), fx_info.name.clone()),
                    _reaper,
                ));
                msg_content.extend(FxInfoParamCountRoute::build_packets(
                    (fx_info.name.clone(), fx_info.num_params),
                    _reaper,
                ));
                messages.push(OscPacket::Bundle(OscBundle {
                    timetag: OscTime::try_from(SystemTime::now()).unwrap(),
                    content: msg_content,
                }));
                for (param_idx, param) in fx_info.params.clone().into_iter().enumerate() {
                    let mut msg_content = vec![];
                    msg_content.extend(FxInfoParamNameRoute::build_packets(
                        (fx_info.name.clone(), param_idx as u32, param.name.clone()),
                        _reaper,
                    ));
                    msg_content.extend(FxInfoParamMinRoute::build_packets(
                        (fx_info.name.clone(), param_idx as u32, param.min),
                        _reaper,
                    ));
                    msg_content.extend(FxInfoParamMaxRoute::build_packets(
                        (fx_info.name.clone(), param_idx as u32, param.max),
                        _reaper,
                    ));
                    msg_content.extend(FxInfoParamToggleRoute::build_packets(
                        (fx_info.name.clone(), param_idx as u32, param.toggle),
                        _reaper,
                    ));
                    msg_content.extend(FxInfoParamToggleVariantsRoute::build_packets(
                        (
                            fx_info.name.clone(),
                            param_idx as u32,
                            param.toggle_true_val.clone().unwrap_or_default(),
                            param.toggle_false_val.clone().unwrap_or_default(),
                        ),
                        _reaper,
                    ));
                    if let Some(normal_step) = param.normal_step {
                        msg_content.extend(FxInfoParamNormalStepRoute::build_packets(
                            (fx_info.name.clone(), param_idx as u32, normal_step),
                            _reaper,
                        ));
                    }
                    if let Some(small_step) = param.small_step {
                        msg_content.extend(FxInfoParamSmallStepRoute::build_packets(
                            (fx_info.name.clone(), param_idx as u32, small_step),
                            _reaper,
                        ));
                    }
                    if let Some(large_step) = param.large_step {
                        msg_content.extend(FxInfoParamLargeStepRoute::build_packets(
                            (fx_info.name.clone(), param_idx as u32, large_step),
                            _reaper,
                        ));
                    }
                    messages.push(OscPacket::Bundle(OscBundle {
                        timetag: OscTime::try_from(SystemTime::now()).unwrap(),
                        content: msg_content,
                    }));
                }
                for this_parm_presumed_enum_variants in fx_info.presumed_enum_values.clone() {
                    for (enum_idx, enum_value) in this_parm_presumed_enum_variants.values.iter() {
                        messages.extend(FxInfoParamPresumedEnumVariant::build_packets(
                            (
                                fx_info.name.clone(),
                                this_parm_presumed_enum_variants.param_idx,
                                *enum_idx as f64,
                                enum_value.clone(),
                            ),
                            _reaper,
                        ));
                    }
                }
                messages
            })
            .collect()
    }

    fn collect_data(_params: &Self::Selector, reaper: &Reaper) -> Result<Self::Data, RouteError> {
        fn enum_installed_fx(reaper: &Reaper, index: i32) -> Option<(String, String)> {
            unsafe {
                let mut name_ptr: *const c_char = ptr::null();
                let mut ident_ptr: *const c_char = ptr::null();

                let ok = reaper
                    .low()
                    .EnumInstalledFX(index, &mut name_ptr, &mut ident_ptr);

                if !ok {
                    return None;
                }

                // Defensive: some APIs may succeed but still return nulls.
                let name = if name_ptr.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(name_ptr).to_string_lossy().into_owned()
                };

                let ident = if ident_ptr.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(ident_ptr).to_string_lossy().into_owned()
                };

                if name == "" {
                    println!("Couldn't find a name for fx {}", index)
                }

                Some((name, ident))
            }
        }

        let mut fx_infos = vec![];

        // Insert a temporary track to enumerate FX
        reaper.insert_track_at_index(0, reaper_medium::TrackDefaultsBehavior::OmitDefaultEnvAndFx);
        let track = reaper
            .get_track(reaper_medium::ProjectContext::CurrentProject, 0)
            .ok_or_else(|| {
                RouteError::ValueNotFound(
                    "Failed to create temporary track for FX enumeration".to_string(),
                )
            })?;

        let mut i = 0;
        while let Some((name, ident)) = enum_installed_fx(reaper, i) {
            let mut params = vec![];
            let mut all_presumed_enum_values: Vec<PresumedEnumVariants> = vec![];
            unsafe {
                let fx_index = reaper
                    .track_fx_add_by_name_add(
                        track,
                        name.clone(),
                        reaper_medium::TrackFxChainType::NormalFxChain,
                        reaper_medium::AddFxBehavior::AddIfNotFound,
                    )
                    .unwrap();
                let fx_guid = reaper
                    .track_fx_get_fx_guid(
                        track,
                        reaper_medium::TrackFxLocation::NormalFxChain(fx_index),
                    )
                    .unwrap();
                let num_params = reaper.track_fx_get_num_params(
                    track,
                    reaper_medium::TrackFxLocation::NormalFxChain(fx_index),
                );
                for param_idx in 0..num_params {
                    let param_name = reaper
                        .track_fx_get_param_name(
                            track,
                            reaper_medium::TrackFxLocation::NormalFxChain(fx_index),
                            param_idx,
                            128, // Name length in bytes TODO: what size makes sense here?
                        )
                        .unwrap();
                    let param_ex = reaper.track_fx_get_param_ex(
                        track,
                        reaper_medium::TrackFxLocation::NormalFxChain(fx_index),
                        param_idx,
                    );
                    let param_step_size = reaper.track_fx_get_parameter_step_sizes(
                        track,
                        reaper_medium::TrackFxLocation::NormalFxChain(fx_index),
                        param_idx,
                    );
                    let toggle = matches!(
                        param_step_size,
                        Some(reaper_medium::GetParameterStepSizesResult::Toggle)
                    );
                    let (toggle_true_val, toggle_false_val) = if toggle {
                        let successful = reaper.low().TrackFX_SetParam(
                            track.as_ptr(),
                            reaper_medium::TrackFxLocation::NormalFxChain(fx_index).to_raw(),
                            param_idx as i32,
                            0.0,
                        );
                        if !successful {
                            panic!("Failed to set param {} to {} for fx {}", param_idx, i, name);
                        }
                        let formatted_value_false = reaper.track_fx_get_formatted_param_value(
                            track,
                            reaper_medium::TrackFxLocation::NormalFxChain(fx_index),
                            param_idx,
                            1024, // Name length in bytes TODO: what size makes sense here?
                        );
                        let successful = reaper.low().TrackFX_SetParam(
                            track.as_ptr(),
                            reaper_medium::TrackFxLocation::NormalFxChain(fx_index).to_raw(),
                            param_idx as i32,
                            1.0,
                        );
                        if !successful {
                            panic!("Failed to set param {} to {} for fx {}", param_idx, i, name);
                        }
                        let formatted_value_true = reaper.track_fx_get_formatted_param_value(
                            track,
                            reaper_medium::TrackFxLocation::NormalFxChain(fx_index),
                            param_idx,
                            1024, // Name length in bytes TODO: what size makes sense here?
                        );
                        println!(
                            "True variant: {:?} False variant: {:?}",
                            formatted_value_true, formatted_value_false
                        );
                        (
                            formatted_value_true.ok().map(|s| reaper_string_lossy(s)),
                            formatted_value_false.ok().map(|s| reaper_string_lossy(s)),
                        )
                    } else {
                        (None, None)
                    };
                    let (normal_step, small_step, large_step) = match param_step_size {
                        Some(reaper_medium::GetParameterStepSizesResult::Normal {
                            normal_step,
                            small_step,
                            large_step,
                        }) => (Some(normal_step), small_step, large_step),
                        _ => (None, None, None),
                    };
                    let mut presumed_enum_values = PresumedEnumVariants {
                        param_idx,
                        values: vec![],
                    };
                    // This might be an enum parameter
                    // if normal_step == Some(1.0)
                    //     && param_ex.max_value < 30.0
                    //     && param_ex.min_value == 0.0
                    // {
                    if normal_step.is_some()
                        && normal_step.unwrap() > 0.01
                        && param_ex.max_value < 30.0
                        && param_ex.min_value == 0.0
                    {
                        println!(
                            "Presumed enum param min: {}, max: {}",
                            param_ex.min_value, param_ex.max_value
                        );
                        for i in 0..((param_ex.max_value / (normal_step.unwrap())) as usize + 1) {
                            println!("Setting param {} to {}", param_idx, i);
                            // We need to set parameter by raw value because sometimes our
                            // normalized value won't actually be correct bc of math.
                            //
                            // reaper-rs does not expose non-normalized set, which it turns out we
                            // really do need, so we roll our own here.
                            let successful = reaper.low().TrackFX_SetParam(
                                track.as_ptr(),
                                reaper_medium::TrackFxLocation::NormalFxChain(fx_index).to_raw(),
                                param_idx as i32,
                                i as f64 * normal_step.unwrap() as f64,
                            );
                            if !successful {
                                panic!(
                                    "Failed to set param {} to {} for fx {}",
                                    param_idx, i, name
                                );
                            }
                            // reaper
                            //     .track_fx_set_param_normalized(
                            //         track,
                            //         reaper_medium::TrackFxLocation::NormalFxChain(fx_index),
                            //         param_idx,
                            //         reaper_medium::ReaperNormalizedFxParamValue::new(
                            //             i as f64 / param_ex.max_value,
                            //         ),
                            //     )
                            //     .unwrap();
                            let formatted_value = reaper.track_fx_get_formatted_param_value(
                                track,
                                reaper_medium::TrackFxLocation::NormalFxChain(fx_index),
                                param_idx,
                                1024, // Name length in bytes TODO: what size makes sense here?
                            );
                            println!("Formatted value: {:?}", formatted_value);
                            if let Ok(formatted_value) = formatted_value {
                                // if true {
                                presumed_enum_values
                                    .values
                                    .push((i, reaper_string_lossy(formatted_value)));
                                // .push((i, "foo".to_string()));
                            }
                        }
                        println!(
                            "Presumed enum values for param {}: {:?}",
                            param_idx, presumed_enum_values.values
                        );
                    }
                    if !presumed_enum_values.values.is_empty() {
                        all_presumed_enum_values.push(presumed_enum_values);
                    };
                    params.push(ParamInfo {
                        // name: param_name.into_inner().to_string_lossy().to_string(), //TODO: fixme
                        name: reaper_string_lossy(param_name),
                        value: param_ex.current_value,
                        formatted_value: None,
                        min: param_ex.min_value,
                        max: param_ex.max_value,
                        normal_step,
                        small_step,
                        large_step,
                        toggle,
                        toggle_true_val,
                        toggle_false_val,
                        ..Default::default()
                    });
                }
                fx_infos.push(FxInfo {
                    name,
                    guid: fx_guid,
                    enabled: false,
                    num_params,
                    params,
                    presumed_enum_values: all_presumed_enum_values,
                });
            }
            i += 1;
        }
        //        unsafe { reaper.delete_track(track) };
        Ok(fx_infos)
    }
}
