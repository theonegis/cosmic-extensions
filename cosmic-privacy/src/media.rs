use crate::model::*;
use serde_json::Value;
use std::{collections::HashMap, process::Command};

#[derive(Default)]
pub struct Graph(HashMap<u32, Value>);
fn num(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}
fn prop<'a>(p: &'a Value, key: &str) -> &'a str {
    p[key].as_str().unwrap_or("")
}
impl Graph {
    pub fn apply(&mut self, changes: &Value) {
        let Some(batch) = changes.as_array() else {
            return;
        };
        for o in batch {
            let Some(id) = num(&o["id"]).map(|x| x as u32) else {
                continue;
            };
            if o["info"].is_null() {
                self.0.remove(&id);
                continue;
            }
            if !matches!(
                o["type"].as_str(),
                Some(
                    "PipeWire:Interface:Node"
                        | "PipeWire:Interface:Link"
                        | "PipeWire:Interface:Client"
                )
            ) {
                continue;
            }
            // Retain graph metadata only, never buffers or format lists.
            let info = self.0.entry(id).or_insert_with(|| serde_json::json!({}));
            for key in ["state", "props", "input-node-id", "output-node-id"] {
                if let Some(v) = o["info"].get(key) {
                    info[key] = v.clone()
                }
            }
        }
    }
    fn upstream(&self, id: u32) -> Vec<&Value> {
        self.0
            .values()
            .filter(|v| num(&v["input-node-id"]) == Some(id as u64) && v["state"] == "active")
            .filter_map(|l| self.0.get(&(num(&l["output-node-id"])? as u32)))
            .map(|n| &n["props"])
            .collect()
    }
    pub fn items(&self) -> Vec<Item> {
        let mut out = Vec::new();
        for (&id, node) in &self.0 {
            let p = &node["props"];
            if node["state"] != "running" {
                continue;
            }
            let kind = match prop(p, "media.class") {
                "Stream/Input/Audio" => {
                    let from = self.upstream(id);
                    if from
                        .iter()
                        .any(|s| prop(s, "media.class").starts_with("Audio/Sink"))
                        || p["stream.capture.sink"] == true
                    {
                        Kind::Audio
                    } else {
                        Kind::Mic
                    }
                }
                "Stream/Input/Video" => {
                    let source = self.upstream(id);
                    if source.iter().any(|s| {
                        matches!(prop(s, "media.role"), "Screen" | "ScreenCast")
                            || prop(s, "node.name").contains("screencast")
                            || prop(s, "media.class") == "Stream/Output/Video"
                    }) || matches!(prop(p, "media.role"), "Screen" | "ScreenCast")
                    {
                        Kind::Screen
                    } else if source.iter().any(|s| {
                        s["media.role"] == "Camera"
                            || s["device.api"] == "v4l2"
                            || s["device.api"] == "libcamera"
                            || s["media.class"] == "Video/Source"
                    }) {
                        Kind::Camera
                    } else {
                        continue;
                    }
                }
                _ => continue,
            };
            let client = num(&p["client.id"])
                .and_then(|i| self.0.get(&(i as u32)))
                .map(|c| &c["props"])
                .unwrap_or(p);
            let pid = num(&client["pipewire.sec.pid"])
                .filter(|_| client["application.process.binary"] != "pipewire-pulse")
                .or_else(|| num(&p["application.process.id"]))
                .or_else(|| num(&client["application.process.id"]))
                .unwrap_or_default() as u32;
            let name = [
                prop(client, "pipewire.access.portal.app_id"),
                prop(p, "application.id"),
                prop(p, "application.name"),
                prop(client, "application.name"),
                prop(p, "application.process.binary"),
                prop(p, "node.name"),
            ]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_default();
            let mut item = Item::new(kind, name, pid, "PipeWire");
            item.stream = num(&p["object.serial"]).map(|serial| (id, serial));
            out.push(item);
        }
        out
    }
}

// Re-resolve the serial and the running capture stream before asking PipeWire
// to close it. Never signal a process, tear down a device or mute all users.
pub fn stop(item: &Item) -> Result<(), String> {
    let (id, _) = item.stream.ok_or("该来源需在应用内停止")?;
    let data = Command::new("/usr/bin/pw-dump")
        .arg("-N")
        .output()
        .map_err(|_| "无法读取音视频服务")?;
    let mut graph = Graph::default();
    graph.apply(&serde_json::from_slice(&data.stdout).map_err(|_| "无法核对采集流")?);
    if !graph.items().iter().any(|x| {
        x.stream == item.stream && x.pid == item.pid && x.kind == item.kind && x.app == item.app
    }) {
        return Err("采集流已变化，请重新确认".into());
    }
    let out = Command::new("/usr/bin/pw-cli")
        .args(["destroy", &id.to_string()])
        .output()
        .map_err(|_| "无法停止采集")?;
    if out.status.success() && out.stderr.is_empty() {
        Ok(())
    } else {
        Err("停止失败，请在应用中关闭".into())
    }
}

#[test]
fn classify_capture_not_device_or_playback() {
    let mut g = Graph::default();
    g.apply(&serde_json::json!([
 {"id":1,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Audio/Sink"}}},
 {"id":2,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Output/Audio"}}},
 {"id":3,"type":"PipeWire:Interface:Node","info":{"state":"idle","props":{"media.class":"Stream/Input/Audio","application.name":"Mic","object.serial":100}}}]));
    assert!(g.items().is_empty());
    g.apply(
        &serde_json::json!([{"id":3,"type":"PipeWire:Interface:Node","info":{"state":"running"}}]),
    );
    assert_eq!(g.items()[0].kind, Kind::Mic);
    g.apply(&serde_json::json!([{"id":4,"type":"PipeWire:Interface:Link","info":{"state":"active","input-node-id":3,"output-node-id":1}}]));
    assert_eq!(g.items()[0].kind, Kind::Audio);
    g.apply(&serde_json::json!([{"id":3,"info":null}]));
    assert!(g.items().is_empty());
}

#[test]
fn camera_vs_screen() {
    for (role, kind) in [("Camera", Kind::Camera), ("Screen", Kind::Screen)] {
        let mut graph = Graph::default();
        graph.apply(&serde_json::json!([
          {"id":10,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Video/Source","media.role":role}}},
          {"id":11,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Input/Video","client.id":13}}},
          {"id":12,"type":"PipeWire:Interface:Link","info":{"state":"active","input-node-id":11,"output-node-id":10}},
          {"id":13,"type":"PipeWire:Interface:Client","info":{"props":{"application.name":"VideoTest","pipewire.sec.pid":"777"}}}
        ]));
        let items = graph.items();
        assert_eq!(items.len(), 1);
        assert_eq!(
            (items[0].kind, items[0].pid, items[0].app.as_str()),
            (kind, 777, "VideoTest")
        );
    }
}
