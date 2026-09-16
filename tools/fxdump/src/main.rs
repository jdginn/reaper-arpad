use rosc::{encoder, OscMessage, OscPacket, OscType};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{SocketAddrV4, UdpSocket};
use std::str::FromStr;
use std::time::Duration;

const HOST_ADDR: &str = "0.0.0.0:9091";
const DEVICE_ADDR: &str = "0.0.0.0:9090";
const TIMEOUT_SECS: u64 = 10;

#[derive(Debug, Serialize, Deserialize, Clone)]
struct EnumValue {
    index: usize,
    name: String,
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct FxParam {
    name: String,
    index: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    is_toggle: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    toggle_true_variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    toggle_false_variant: Option<String>,
    min: f32,
    max: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    step_size_normal: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    step_size_large: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    step_size_small: Option<f32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    presumed_enum_values: Vec<EnumValue>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct FxInfo {
    fx_name: String,
    params: Vec<FxParam>,
}

fn main() {
    println!("FX Dump Tool - Collecting FX information from Reaper via OSC");

    // Set up UDP sockets
    let host_addr = SocketAddrV4::from_str(HOST_ADDR).expect("Failed to parse HOST_ADDR");
    let dev_addr = SocketAddrV4::from_str(DEVICE_ADDR).expect("Failed to parse DEVICE_ADDR");

    // Bind to HOST_ADDR (where we receive messages)
    let sock = UdpSocket::bind(host_addr).expect("Failed to bind to HOST_ADDR");

    println!("Bound to {}", host_addr);
    println!("Sending OSC query to Reaper at {}", dev_addr);

    // Send /fxinfo query message
    let query_msg = OscPacket::Message(OscMessage {
        addr: "/fxinfo/?".to_string(),
        args: vec![],
    });

    let msg_buf = encoder::encode(&query_msg).expect("Failed to encode OSC message");

    sock.send_to(&msg_buf, dev_addr)
        .expect("Failed to send OSC message");

    println!("Query sent, waiting for responses...");

    // Set socket timeout
    sock.set_read_timeout(Some(Duration::from_secs(TIMEOUT_SECS)))
        .expect("Failed to set socket timeout");

    // Collect FX information
    let mut fx_data: HashMap<String, FxInfo> = HashMap::new();
    let mut param_counts: HashMap<String, u32> = HashMap::new();
    let mut buf = [0u8; rosc::decoder::MTU];

    let start_time = std::time::Instant::now();
    let mut message_count = 0;

    // Listen for incoming OSC messages
    loop {
        if start_time.elapsed() > Duration::from_secs(TIMEOUT_SECS) {
            println!("Timeout reached after {} seconds", TIMEOUT_SECS);
            break;
        }

        match sock.recv_from(&mut buf) {
            Ok((size, _addr)) => {
                if let Ok((_, packet)) = rosc::decoder::decode_udp(&buf[..size]) {
                    message_count += 1;
                    process_packet(&packet, &mut fx_data, &mut param_counts);
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                // Timeout on recv - check if we've waited long enough
                continue;
            }
            Err(e) => {
                panic!("OSC receive error: {:?}", e);
            }
        }
    }

    println!("Received {} OSC messages", message_count);
    println!("Collected information for {} FX", fx_data.len());

    // Convert to sorted vector for consistent output
    let mut fx_list: Vec<FxInfo> = fx_data.into_values().collect();
    fx_list.sort_by(|a, b| a.fx_name.cmp(&b.fx_name));

    // Normalize params: remove non-meaningful presumed enums
    for fx in &mut fx_list {
        for param in &mut fx.params {
            if is_identity_numeric_enum(&param.presumed_enum_values) {
                param.presumed_enum_values.clear();
            }
        }
    }

    // Write to YAML file
    let yaml_output = serde_yaml::to_string(&fx_list).expect("Failed to serialize to YAML");

    std::fs::write("fx_dump.yaml", yaml_output).expect("Failed to write YAML file");

    println!("FX information written to fx_dump.yaml");
}

fn process_packet(
    packet: &OscPacket,
    fx_data: &mut HashMap<String, FxInfo>,
    param_counts: &mut HashMap<String, u32>,
) {
    match packet {
        OscPacket::Message(msg) => {
            process_message(msg, fx_data, param_counts);
        }
        OscPacket::Bundle(bundle) => {
            for content in &bundle.content {
                process_packet(content, fx_data, param_counts);
            }
        }
    }
}

fn ensure_param_exists(fx_entry: &mut FxInfo, param_idx: u32) -> &mut FxParam {
    if let Some(pos) = fx_entry.params.iter().position(|p| p.index == param_idx) {
        &mut fx_entry.params[pos]
    } else {
        let new_index = fx_entry.params.len();
        fx_entry.params.push(FxParam {
            name: String::new(),
            index: param_idx,
            min: 0.0,
            max: 1.0,
            is_toggle: false,
            toggle_true_variant: None,
            toggle_false_variant: None,
            step_size_normal: None,
            step_size_large: None,
            step_size_small: None,
            presumed_enum_values: Vec::new(),
        });
        &mut fx_entry.params[new_index]
    }
}

fn is_identity_numeric_enum(values: &[EnumValue]) -> bool {
    if values.is_empty() {
        return true;
    }

    values.iter().all(|ev| {
        match ev.name.parse::<f64>() {
            Ok(n) => (n - ev.index as f64).abs() < 1e-9,
            Err(_) => false, // non-numeric => real enum
        }
    })
}

fn process_message(
    msg: &OscMessage,
    fx_data: &mut HashMap<String, FxInfo>,
    param_counts: &mut HashMap<String, u32>,
) {
    let segments: Vec<&str> = msg.addr.split('/').filter(|s| !s.is_empty()).collect();

    match segments.as_slice() {
        // ["fxinfo", fx_ident, "name"] => {
        //     if let Some(OscType::String(name)) = msg.args.first() {
        //         if name == "" {
        //             println!("Warning: Received empty name for fx_ident: {}", fx_ident);
        //         }
        //         fx_data
        //             .entry(fx_ident.to_string())
        //             .or_insert_with(|| FxInfo {
        //                 fx_name: name.clone(),
        //                 params: vec![],
        //             })
        //             .fx_name = name.clone();
        //     }
        // }
        ["fxinfo", fx_ident, "param_count"] => {
            if let Some(OscType::Int(count)) = msg.args.first() {
                param_counts.insert(fx_ident.to_string(), *count as u32);
            }
        }
        ["fxinfo", fx_ident, "param", param_idx_str, "name"] => {
            if let Ok(param_idx) = param_idx_str.parse::<u32>() {
                if let Some(OscType::String(param_name)) = msg.args.first() {
                    if param_name == "" {
                        println!(
                            "Warning: Received empty parameter name for fx_ident: {}, param_idx: {}",
                            fx_ident, param_idx
                        );
                    }
                    let fx_entry = fx_data
                        .entry(fx_ident.to_string())
                        .or_insert_with(|| FxInfo {
                            fx_name: fx_ident.to_string(),
                            params: vec![],
                        });

                    let param = ensure_param_exists(fx_entry, param_idx);
                    param.name = param_name.clone();
                }
            }
        }
        ["fxinfo", fx_ident, "param", param_idx_str, "toggle"] => {
            if let Ok(param_idx) = param_idx_str.parse::<u32>() {
                if let Some(OscType::Bool(is_toggle)) = msg.args.first() {
                    let fx_entry = fx_data
                        .entry(fx_ident.to_string())
                        .or_insert_with(|| FxInfo {
                            fx_name: fx_ident.to_string(),
                            params: vec![],
                        });

                    let param = ensure_param_exists(fx_entry, param_idx);
                    param.is_toggle = *is_toggle;
                }
            }
        }
        ["fxinfo", fx_ident, "param", param_idx_str, "min"] => {
            if let Ok(param_idx) = param_idx_str.parse::<u32>() {
                if let Some(OscType::Float(min_val)) = msg.args.first() {
                    let fx_entry = fx_data
                        .entry(fx_ident.to_string())
                        .or_insert_with(|| FxInfo {
                            fx_name: fx_ident.to_string(),
                            params: vec![],
                        });

                    let param = ensure_param_exists(fx_entry, param_idx);
                    param.min = *min_val;
                }
            }
        }
        ["fxinfo", fx_ident, "param", param_idx_str, "max"] => {
            if let Ok(param_idx) = param_idx_str.parse::<u32>() {
                if let Some(OscType::Float(max_val)) = msg.args.first() {
                    let fx_entry = fx_data
                        .entry(fx_ident.to_string())
                        .or_insert_with(|| FxInfo {
                            fx_name: fx_ident.to_string(),
                            params: vec![],
                        });

                    let param = ensure_param_exists(fx_entry, param_idx);
                    param.max = *max_val;
                }
            }
        }
        ["fxinfo", fx_ident, "param", param_idx_str, "normal_step"] => {
            if let Ok(param_idx) = param_idx_str.parse::<u32>() {
                if let Some(OscType::Float(step_size_normal)) = msg.args.first() {
                    let fx_entry = fx_data
                        .entry(fx_ident.to_string())
                        .or_insert_with(|| FxInfo {
                            fx_name: fx_ident.to_string(),
                            params: vec![],
                        });

                    let param = ensure_param_exists(fx_entry, param_idx);
                    param.step_size_normal = Some(*step_size_normal);
                }
            }
        }
        ["fxinfo", fx_ident, "param", param_idx_str, "small_step"] => {
            if let Ok(param_idx) = param_idx_str.parse::<u32>() {
                if let Some(OscType::Float(step_size_small)) = msg.args.first() {
                    let fx_entry = fx_data
                        .entry(fx_ident.to_string())
                        .or_insert_with(|| FxInfo {
                            fx_name: fx_ident.to_string(),
                            params: vec![],
                        });

                    let param = ensure_param_exists(fx_entry, param_idx);
                    param.step_size_small = Some(*step_size_small);
                }
            }
        }
        ["fxinfo", fx_ident, "param", param_idx_str, "large_step"] => {
            if let Ok(param_idx) = param_idx_str.parse::<u32>() {
                if let Some(OscType::Float(step_size_large)) = msg.args.first() {
                    let fx_entry = fx_data
                        .entry(fx_ident.to_string())
                        .or_insert_with(|| FxInfo {
                            fx_name: fx_ident.to_string(),
                            params: vec![],
                        });

                    let param = ensure_param_exists(fx_entry, param_idx);
                    param.step_size_large = Some(*step_size_large);
                }
            }
        }
        ["fxinfo", fx_ident, "param", param_idx_str, "toggle_variants"] => {
            if let Ok(param_idx) = param_idx_str.parse::<u32>() {
                if let Some(OscType::String(true_variant)) = msg.args.first() {
                    let fx_entry = fx_data
                        .entry(fx_ident.to_string())
                        .or_insert_with(|| FxInfo {
                            fx_name: fx_ident.to_string(),
                            params: vec![],
                        });

                    let param = ensure_param_exists(fx_entry, param_idx);
                    if !true_variant.is_empty() {
                        param.toggle_true_variant = Some(true_variant.clone());
                    }
                }
                if let Some(OscType::String(false_variant)) = msg.args.last() {
                    let fx_entry = fx_data
                        .entry(fx_ident.to_string())
                        .or_insert_with(|| FxInfo {
                            fx_name: fx_ident.to_string(),
                            params: vec![],
                        });

                    let param = ensure_param_exists(fx_entry, param_idx);
                    if !false_variant.is_empty() {
                        param.toggle_false_variant = Some(false_variant.clone());
                    }
                }
            }
        }
        ["fxinfo", fx_ident, "param", param_idx_str, "presumed_enum_variant"] => {
            if let Ok(param_idx) = param_idx_str.parse::<u32>() {
                if let Some(OscType::Float(index)) = msg.args.first() {
                    if let Some(OscType::String(name)) = msg.args.get(1) {
                        let fx_entry =
                            fx_data
                                .entry(fx_ident.to_string())
                                .or_insert_with(|| FxInfo {
                                    fx_name: fx_ident.to_string(),
                                    params: vec![],
                                });

                        let param = ensure_param_exists(fx_entry, param_idx);
                        param.presumed_enum_values.push(EnumValue {
                            index: *index as usize,
                            name: name.clone(),
                        })
                    }
                }
            }
        }
        _ => {
            // Ignore other messages
        }
    }
}
