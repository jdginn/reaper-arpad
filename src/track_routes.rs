use crate::{
    get_track_by_guid, get_track_guid, OscRoute, Reaper, ReceiverError, RouteError,
    TrackAttributeKey,
};
use rosc::{OscMessage, OscPacket, OscType};

use crate::fx_routes;

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /num_tracks
/// - args:
///   - num_tracks (int): number of tracks in the current project
pub struct NumTracksRoute;
pub struct NumTracksParams {}
pub struct NumTracksArgs {
    pub num_tracks: i32,
}
impl OscRoute for NumTracksRoute {
    type SendParams = NumTracksArgs;
    type ReceiveParams = NumTracksParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["num_tracks"] => Some(NumTracksParams {}),
            _ => None,
        }
    }

    fn build_packets(args: Self::SendParams, _: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: "/num_tracks".to_string(),
            args: vec![OscType::Int(args.num_tracks)],
        })]
    }

    fn collect_send_params(
        _: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let num_tracks = reaper.count_tracks(reaper_medium::ProjectContext::CurrentProject) as i32;
        Ok(NumTracksArgs { num_tracks })
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/all_guids
/// - args:
///   - guids (array of uuid): array of unique identifiers for all tracks in the project
pub struct TrackAllGuidsRoute;
pub struct TrackAllGuidsParams {}
pub struct TrackAllGuidsArgs {
    pub guids: Vec<String>,
}
impl OscRoute for TrackAllGuidsRoute {
    type SendParams = TrackAllGuidsArgs;
    type ReceiveParams = TrackAllGuidsParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", "all_guids"] => Some(TrackAllGuidsParams {}),
            _ => None,
        }
    }

    fn build_packets(args: Self::SendParams, _: &Reaper) -> Vec<OscPacket> {
        let osc_args = args
            .guids
            .into_iter()
            .map(OscType::String)
            .collect::<Vec<OscType>>();
        vec![OscPacket::Message(OscMessage {
            addr: "/track/all_guids".to_string(),
            args: osc_args,
        })]
    }

    fn collect_send_params(
        _: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let mut guids = Vec::new();
        let num_tracks = reaper.count_tracks(reaper_medium::ProjectContext::CurrentProject);
        for i in 0..num_tracks {
            let track = reaper
                .get_track(reaper_medium::ProjectContext::CurrentProject, i)
                .unwrap();
            let track_guid = get_track_guid(reaper, track);
            guids.push(track_guid);
        }
        Ok(TrackAllGuidsArgs { guids })
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/index
/// - params:
///   - track_guid (uuid): unique identifier for the track
/// - args:
///   - index (int): index of the track in the project according to reaper's mixer view
pub struct TrackIndexRoute;
pub struct TrackIndexParams {
    track_guid: String,
}
pub struct TrackIndexArgs {
    pub track: reaper_medium::MediaTrack,
    pub index: i32,
}
impl OscRoute for TrackIndexRoute {
    type SendParams = TrackIndexArgs;
    type ReceiveParams = TrackIndexParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "index"] => Some(TrackIndexParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/index", track_guid).to_string(),
            args: vec![OscType::Int(args.index)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let index = reaper.get_media_track_info_value(track, TrackAttributeKey::TrackNumber);
            Ok(TrackIndexArgs {
                track,
                index: index as i32,
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// OSC Address: /track/{track_guid}/delete
/// - params:
///   - track_guid (uuid): unique identifier for the track
pub struct TrackDeleteRoute;
pub struct TrackDeleteParams {
    track_guid: String,
}
pub struct TrackDeleteArgs {
    pub track_guid: String,
}
impl OscRoute for TrackDeleteRoute {
    type SendParams = TrackDeleteArgs;
    type ReceiveParams = TrackDeleteParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "delete"] => Some(TrackDeleteParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        _: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            reaper.delete_track(track);
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, _: &Reaper) -> Vec<OscPacket> {
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/delete", args.track_guid).to_string(),
            args: vec![],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        _: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        Ok(TrackDeleteArgs {
            track_guid: params.track_guid.clone(),
        })
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/name
/// - params:
///   - track_guid (uuid): unique identifier for the track
/// - args:
///   - name (string): name of the track
pub struct TrackNameRoute;

pub struct TrackNameParams {
    track_guid: String,
}

pub struct TrackNameArgs {
    pub track: reaper_medium::MediaTrack,
    pub name: String,
}

impl OscRoute for TrackNameRoute {
    type SendParams = TrackNameArgs;
    type ReceiveParams = TrackNameParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "name"] => Some(TrackNameParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        let name = msg.args[0].clone().string().ok_or_else(|| {
            ReceiverError::BadValue("Invalid track name, expected a string".to_string())
        })?;
        unsafe {
            reaper.get_set_media_track_info_set_name(track, name);
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/name", track_guid).to_string(),
            args: vec![OscType::String(args.name)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let name = reaper
                .get_set_media_track_info_get_name(track, |name| name.to_owned())
                .ok_or_else(|| {
                    RouteError::ValueNotFound("Failed to retrieve track name".to_string())
                })?;
            Ok(TrackNameArgs {
                track,
                name: name.to_string(),
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/selected
/// - params:
///   - track_guid (uuid): unique identifier for the track
/// - args:
///   - selected (bool): true means track is selected
pub struct TrackSelectedRoute;

pub struct TrackSelectedParams {
    track_guid: String,
}

impl OscRoute for TrackSelectedRoute {
    type SendParams = reaper_medium::SetSurfaceSelectedArgs;
    type ReceiveParams = TrackSelectedParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "selected"] => Some(TrackSelectedParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        _: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            reaper.set_only_track_selected(Some(track));
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/selected", track_guid).to_string(),
            args: vec![OscType::Bool(args.is_selected)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let is_selected = reaper.get_media_track_info_value(track, TrackAttributeKey::Selected);
            Ok(reaper_medium::SetSurfaceSelectedArgs {
                track,
                is_selected: (is_selected != 0.0),
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/volume
/// - params:
///   - track_guid (uuid): unique identifier for the track
/// - args:
///   - volume (float): volume of the track, normalized to 0 to 1.0
pub struct TrackVolumeRoute;

pub struct TrackVolumeParams {
    track_guid: String,
}

impl OscRoute for TrackVolumeRoute {
    type SendParams = reaper_medium::SetSurfaceVolumeArgs;
    type ReceiveParams = TrackVolumeParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "volume"] => Some(TrackVolumeParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        let volume_raw = msg.args[0].clone().float().ok_or_else(|| {
            ReceiverError::BadValue("Invalid volume value, expected a float".to_string())
        })?;
        let slider_value = reaper_medium::VolumeSliderValue::new(
            volume_raw as f64 * reaper_medium::VolumeSliderValue::TWELVE_DB.get(),
        );
        let volume_db = reaper.slider2db(slider_value);
        let volume_linear = volume_db.to_linear_volume_value();
        unsafe {
            reaper.csurf_on_volume_change_ex(
                track,
                reaper_medium::ValueChange::Absolute(volume_linear),
                reaper_medium::GangBehavior::DenyGang,
            );
            Ok(())
        }
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        let vol_db = args.volume.to_db_ex(reaper_medium::Db::MINUS_150_DB);
        let vol_lin = reaper.db2slider(vol_db);
        let vol_norm = vol_lin.get() / reaper_medium::VolumeSliderValue::TWELVE_DB.get();
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/volume", track_guid).to_string(),
            args: vec![OscType::Float(vol_norm as f32)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let volume = reaper.get_media_track_info_value(track, TrackAttributeKey::Vol);
            Ok(reaper_medium::SetSurfaceVolumeArgs {
                track,
                volume: reaper_medium::ReaperVolumeValue::new_panic(volume),
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/pan
/// - params:
///   - track_guid (uuid): unique identifier for the track
/// - args:
///   - pan (float): pan of the track, normalized to -1.0 to 1.0
pub struct TrackPanRoute;

pub struct TrackPanParams {
    track_guid: String,
}

impl OscRoute for TrackPanRoute {
    type SendParams = reaper_medium::SetSurfacePanArgs;
    type ReceiveParams = TrackPanParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "pan"] => Some(TrackPanParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            reaper.set_media_track_info_value(
                track,
                TrackAttributeKey::Pan,
                msg.args[0].clone().float().unwrap() as f64,
            )?;
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/pan", track_guid).to_string(),
            args: vec![OscType::Float(args.pan.into_inner() as f32)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let pan = reaper.get_media_track_info_value(track, TrackAttributeKey::Pan);
            Ok(reaper_medium::SetSurfacePanArgs {
                track,
                pan: reaper_medium::ReaperPanValue::new_panic(pan),
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/mute
/// - params:
///   - track_guid (uuid): unique identifier for the track
/// - args:
///   - mute (bool): true means track is muted
pub struct TrackMuteRoute;

pub struct TrackMuteParams {
    track_guid: String,
}

impl OscRoute for TrackMuteRoute {
    type SendParams = reaper_medium::SetSurfaceMuteArgs;
    type ReceiveParams = TrackMuteParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "mute"] => Some(TrackMuteParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            reaper.csurf_on_mute_change_ex(
                track,
                msg.args[0].clone().bool().unwrap(),
                reaper_medium::GangBehavior::DenyGang,
            );
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/mute", track_guid).to_string(),
            args: vec![OscType::Bool(args.is_mute)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let is_mute = reaper.get_media_track_info_value(track, TrackAttributeKey::Mute);
            Ok(reaper_medium::SetSurfaceMuteArgs {
                track,
                is_mute: (is_mute != 0.0),
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/solo
/// - params:
///   - track_guid (uuid): unique identifier for the track
/// - args:
///   - solo (bool): true means track is soloed
pub struct TrackSoloRoute;

pub struct TrackSoloParams {
    track_guid: String,
}

impl OscRoute for TrackSoloRoute {
    type SendParams = reaper_medium::SetSurfaceSoloArgs;
    type ReceiveParams = TrackSoloParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "solo"] => Some(TrackSoloParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            reaper.csurf_on_solo_change_ex(
                track,
                msg.args[0].clone().bool().unwrap(),
                reaper_medium::GangBehavior::DenyGang,
            );
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/solo", track_guid).to_string(),
            args: vec![OscType::Bool(args.is_solo)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let is_solo = reaper.get_media_track_info_value(track, TrackAttributeKey::Solo);
            Ok(reaper_medium::SetSurfaceSoloArgs {
                track,
                is_solo: (is_solo != 0.0),
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/rec-arm
/// - params:
///   - track_guid (uuid): unique identifier for the track
/// - args:
///   - rec_arm (bool): true means track is armed for recording
pub struct TrackRecArmRoute;

pub struct TrackRecArmParams {
    track_guid: String,
}

impl OscRoute for TrackRecArmRoute {
    type SendParams = reaper_medium::SetSurfaceRecArmArgs;
    type ReceiveParams = TrackRecArmParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "rec-arm"] => Some(TrackRecArmParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let mode = if msg.args[0].clone().bool().unwrap() {
                reaper_medium::RecordArmMode::Armed
            } else {
                reaper_medium::RecordArmMode::Unarmed
            };
            reaper.csurf_on_rec_arm_change_ex(track, mode, reaper_medium::GangBehavior::DenyGang);
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/rec-arm", track_guid).to_string(),
            args: vec![OscType::Bool(args.is_armed)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let is_rec_arm = reaper.get_media_track_info_value(track, TrackAttributeKey::RecArm);
            Ok(reaper_medium::SetSurfaceRecArmArgs {
                track,
                is_armed: (is_rec_arm != 0.0),
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// OSC Address: /track/{track_guid}/send/{send_index}/guid
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - send_index (int): index of the send on the track
/// - args:
///   - guid (uuid): unique identifier for the send
pub struct TrackSendGuidRoute;

pub struct TrackSendGuidParams {
    track_guid: String,
    send_index: i32,
}

pub struct TrackSendGuidArgs {
    pub track: reaper_medium::MediaTrack,
    pub send_index: i32,
    pub send_guid: String,
}

impl OscRoute for TrackSendGuidRoute {
    type SendParams = TrackSendGuidArgs;
    type ReceiveParams = TrackSendGuidParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "send", send_index, "guid"] => Some(TrackSendGuidParams {
                track_guid: track_guid.to_string(),
                send_index: send_index.parse().ok()?,
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        _: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let _ = get_track_by_guid(reaper, &params.track_guid)?;
        // This route is read-only, so we don't need to do anything here.
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/send/{}/guid", track_guid, args.send_index).to_string(),
            args: vec![OscType::String(args.send_guid)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let send_track = reaper
                .get_track_send_info_desttrack(
                    track,
                    reaper_medium::TrackSendDirection::Send,
                    params.send_index as u32,
                )
                .map_err(|_| {
                    RouteError::ValueNotFound("Failed to retrieve send track".to_string())
                })?;
            let send_guid = get_track_guid(reaper, send_track);
            Ok(TrackSendGuidArgs {
                track,
                send_index: params.send_index,
                send_guid,
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/send/{send_index}/volume
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - send_index (int): index of the send on the track
/// - args:
///   - volume (float): volume of the send, normalized to 0 to 1.
pub struct TrackSendVolumeRoute;

pub struct TrackSendVolumeParams {
    track_guid: String,
    send_index: i32,
}

impl OscRoute for TrackSendVolumeRoute {
    type SendParams = reaper_medium::ExtSetSendVolumeArgs;
    type ReceiveParams = TrackSendVolumeParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "send", send_index, "volume"] => Some(TrackSendVolumeParams {
                track_guid: track_guid.to_string(),
                send_index: send_index.parse().ok()?,
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        let volume_raw = msg.args[0].clone().float().ok_or_else(|| {
            ReceiverError::BadValue("Invalid volume value, expected a float".to_string())
        })?;
        let slider_value = reaper_medium::VolumeSliderValue::new(
            volume_raw as f64 * reaper_medium::VolumeSliderValue::TWELVE_DB.get(),
        );
        let volume_db = reaper.slider2db(slider_value);
        let volume_linear = volume_db.to_linear_volume_value();
        unsafe {
            let track_send_ref = reaper_medium::TrackSendRef::Send(
                u32::try_from(params.send_index)
                    .map_err(|_| ReceiverError::BadValue("Invalid send index".to_string()))?,
            );
            let volume = reaper_medium::ReaperVolumeValue::new(volume_linear.into_inner())
                .map_err(|_| ReceiverError::BadValue("Invalid volume value".to_string()))?;
            reaper.set_track_send_ui_vol(
                track,
                track_send_ref,
                volume,
                reaper_medium::EditMode::NormalTweak,
            )?
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        let vol_db = args.volume.to_db_ex(reaper_medium::Db::MINUS_150_DB);
        let vol_lin = reaper.db2slider(vol_db);
        let vol_norm = vol_lin.get() / reaper_medium::VolumeSliderValue::TWELVE_DB.get();
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/send/{}/volume", track_guid, args.send_index).to_string(),
            args: vec![OscType::Float(vol_norm as f32)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let volume = reaper.get_track_send_info_value(
                track,
                reaper_medium::TrackSendCategory::Send,
                params.send_index as u32,
                reaper_medium::TrackSendAttributeKey::Vol,
            );
            Ok(reaper_medium::ExtSetSendVolumeArgs {
                track,
                send_index: params.send_index as u32,
                volume: reaper_medium::ReaperVolumeValue::new_panic(volume),
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/send/{send_index}/pan
/// - params:
///   - track_guid (uuid): unique identifier for the track
///   - send_index (int): index of the send on the track
/// - args:
///   - pan (float): pan of the send, normalized to -1.0 to 1.0
pub struct TrackSendPanRoute;

pub struct TrackSendPanParams {
    track_guid: String,
    send_index: i32,
}

impl OscRoute for TrackSendPanRoute {
    type SendParams = reaper_medium::ExtSetSendPanArgs;
    type ReceiveParams = TrackSendPanParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "send", send_index, "pan"] => Some(TrackSendPanParams {
                track_guid: track_guid.to_string(),
                send_index: send_index.parse().ok()?,
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let track_send_ref = reaper_medium::TrackSendRef::Send(
                u32::try_from(params.send_index)
                    .map_err(|_| ReceiverError::BadValue("Invalid send index".to_string()))?,
            );
            let pan =
                reaper_medium::ReaperPanValue::new(msg.args[0].clone().float().unwrap() as f64)
                    .map_err(|_| ReceiverError::BadValue("Invalid pan value".to_string()))?;
            reaper.set_track_send_ui_pan(
                track,
                track_send_ref,
                pan,
                reaper_medium::EditMode::NormalTweak,
            )?
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/send/{}/pan", track_guid, args.send_index).to_string(),
            args: vec![OscType::Float(args.pan.into_inner() as f32)],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let pan = reaper.get_track_send_info_value(
                track,
                reaper_medium::TrackSendCategory::Send,
                params.send_index as u32,
                reaper_medium::TrackSendAttributeKey::Pan,
            );
            Ok(reaper_medium::ExtSetSendPanArgs {
                track,
                send_index: params.send_index as u32,
                pan: reaper_medium::ReaperPanValue::new_panic(pan),
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @writeable
/// @queryable
/// OSC Address: /track/{track_guid}/color
/// - params:
///   - track_guid (uuid): unique identifier for the track
/// - args:
///   - r (int): encoded from u8
///   - g (int): encoded from u8
///   - b (int): encoded from u8
pub struct TrackColorRoute;
pub struct TrackColorParams {
    track_guid: String,
}
pub struct TrackColorArgs {
    pub track: reaper_medium::MediaTrack,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl OscRoute for TrackColorRoute {
    type SendParams = TrackColorArgs;
    type ReceiveParams = TrackColorParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["track", track_guid, "color"] => Some(TrackColorParams {
                track_guid: track_guid.to_string(),
            }),
            _ => None,
        }
    }

    fn receive(
        params: Self::ReceiveParams,
        msg: &OscMessage,
        reaper: &Reaper,
    ) -> Result<(), ReceiverError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let r = msg.args[0].clone().int().ok_or_else(|| {
                ReceiverError::BadValue("Invalid red value, expected an integer".to_string())
            })? as u8;
            let g = msg.args[1].clone().int().ok_or_else(|| {
                ReceiverError::BadValue("Invalid green value, expected an integer".to_string())
            })? as u8;
            let b = msg.args[2].clone().int().ok_or_else(|| {
                ReceiverError::BadValue("Invalid blue value, expected an integer".to_string())
            })? as u8;
            let rgb_color = reaper_medium::RgbColor { r, g, b };
            reaper.get_set_media_track_info_set_custom_color(
                track,
                reaper_medium::NativeColorValue {
                    color: reaper.color_to_native(rgb_color),
                    is_used: true,
                },
            );
        }
        Ok(())
    }

    fn build_packets(args: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let track_guid = get_track_guid(reaper, args.track);
        vec![OscPacket::Message(OscMessage {
            addr: format!("/track/{}/color", track_guid).to_string(),
            args: vec![
                OscType::Int(args.r as i32),
                OscType::Int(args.g as i32),
                OscType::Int(args.b as i32),
            ],
        })]
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        let track = get_track_by_guid(reaper, &params.track_guid)?;
        unsafe {
            let color = reaper.get_set_media_track_info_get_custom_color(track);
            let rgb_color = reaper.color_from_native(color.color);
            Ok(TrackColorArgs {
                track,
                r: rgb_color.r,
                g: rgb_color.g,
                b: rgb_color.b,
            })
        }
    }
}

/// @osc-doc
/// @readable
/// @queryable
/// Replies with many OSC messages reporting all state for all tracks
/// OSC Address: /all_tracks
pub struct AllTracksRoute;
pub struct AllTracksParams {}
pub struct AllTracksArgs {}
impl OscRoute for AllTracksRoute {
    type SendParams = AllTracksArgs;
    type ReceiveParams = AllTracksParams;

    fn matcher(segments: &[&str]) -> Option<Self::ReceiveParams> {
        match segments {
            ["all_tracks"] => Some(AllTracksParams {}),
            _ => None,
        }
    }

    fn build_packets(_: Self::SendParams, reaper: &Reaper) -> Vec<OscPacket> {
        let mut packets = Vec::new();
        let num_tracks = reaper.count_tracks(reaper_medium::ProjectContext::CurrentProject);
        for i in 0..num_tracks {
            let track = reaper
                .get_track(reaper_medium::ProjectContext::CurrentProject, i)
                .unwrap();
            let track_guid = get_track_guid(reaper, track);
            // Collect all the state for this track and build packets
            let index_args = TrackIndexRoute::collect_send_params(
                &TrackIndexParams {
                    track_guid: track_guid.clone(),
                },
                reaper,
            )
            .unwrap();
            packets.extend(TrackIndexRoute::build_packets(index_args, reaper));

            let name_args = TrackNameRoute::collect_send_params(
                &TrackNameParams {
                    track_guid: track_guid.clone(),
                },
                reaper,
            )
            .unwrap();
            packets.extend(TrackNameRoute::build_packets(name_args, reaper));

            let selected_args = TrackSelectedRoute::collect_send_params(
                &TrackSelectedParams {
                    track_guid: track_guid.clone(),
                },
                reaper,
            )
            .unwrap();
            packets.extend(TrackSelectedRoute::build_packets(selected_args, reaper));

            let volume_args = TrackVolumeRoute::collect_send_params(
                &TrackVolumeParams {
                    track_guid: track_guid.clone(),
                },
                reaper,
            )
            .unwrap();
            packets.extend(TrackVolumeRoute::build_packets(volume_args, reaper));

            let pan_args = TrackPanRoute::collect_send_params(
                &TrackPanParams {
                    track_guid: track_guid.clone(),
                },
                reaper,
            )
            .unwrap();
            packets.extend(TrackPanRoute::build_packets(pan_args, reaper));

            let mute_args = TrackMuteRoute::collect_send_params(
                &TrackMuteParams {
                    track_guid: track_guid.clone(),
                },
                reaper,
            )
            .unwrap();
            packets.extend(TrackMuteRoute::build_packets(mute_args, reaper));

            let solo_args = TrackSoloRoute::collect_send_params(
                &TrackSoloParams {
                    track_guid: track_guid.clone(),
                },
                reaper,
            )
            .unwrap();
            packets.extend(TrackSoloRoute::build_packets(solo_args, reaper));

            let rec_arm_args = TrackRecArmRoute::collect_send_params(
                &TrackRecArmParams {
                    track_guid: track_guid.clone(),
                },
                reaper,
            )
            .unwrap();
            packets.extend(TrackRecArmRoute::build_packets(rec_arm_args, reaper));

            let color_args = TrackColorRoute::collect_send_params(
                &TrackColorParams {
                    track_guid: track_guid.clone(),
                },
                reaper,
            )
            .unwrap();
            packets.extend(TrackColorRoute::build_packets(color_args, reaper));

            let track_send_count = unsafe {
                reaper.get_track_num_sends(track, reaper_medium::TrackSendCategory::Send)
            };
            for send_index in 0..track_send_count {
                let send_guid_args = TrackSendGuidRoute::collect_send_params(
                    &TrackSendGuidParams {
                        track_guid: track_guid.clone(),
                        send_index: send_index as i32,
                    },
                    reaper,
                )
                .unwrap();
                packets.extend(TrackSendGuidRoute::build_packets(send_guid_args, reaper));

                let send_volume_args = TrackSendVolumeRoute::collect_send_params(
                    &TrackSendVolumeParams {
                        track_guid: track_guid.clone(),
                        send_index: send_index as i32,
                    },
                    reaper,
                )
                .unwrap();
                packets.extend(TrackSendVolumeRoute::build_packets(
                    send_volume_args,
                    reaper,
                ));

                let send_pan_args = TrackSendPanRoute::collect_send_params(
                    &TrackSendPanParams {
                        track_guid: track_guid.clone(),
                        send_index: send_index as i32,
                    },
                    reaper,
                )
                .unwrap();
                packets.extend(TrackSendPanRoute::build_packets(send_pan_args, reaper));
            }
            let track_fx_count = unsafe { reaper.track_fx_get_count(track) };
            for i in 0..track_fx_count {
                let track_fx_info_args = fx_routes::TrackFXInfoRoute::collect_send_params(
                    &fx_routes::TrackFXInfoParams {
                        track_guid: track_guid.clone(),
                        fx_idx: i,
                    },
                    reaper,
                )
                .unwrap();
                packets.extend(fx_routes::TrackFXInfoRoute::build_packets(
                    track_fx_info_args,
                    reaper,
                ));
            }
            // TODO: add fx routes
        }
        packets
    }

    fn collect_send_params(
        params: &Self::ReceiveParams,
        reaper: &Reaper,
    ) -> Result<Self::SendParams, RouteError> {
        Ok(AllTracksArgs {})
    }
}
