use crate::config::models_dir;
use crate::vad_wake::ensure_ort_env;
use image::imageops::FilterType;
use ort::session::Session;
use ort::value::Tensor;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager};

const YUNET_URL_PRIMARY: &str =
    "https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models/face_detection_yunet/face_detection_yunet_2023mar.onnx";
const YUNET_URL_FALLBACK: &str =
    "https://github.com/opencv/opencv_zoo/raw/main/models/face_detection_yunet/face_detection_yunet_2023mar.onnx";
const YUNET_FILENAME: &str = "face_detection_yunet_2023mar.onnx";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayItem {
    pub id: u64,
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub x2: f32,
    pub y2: f32,
    pub text: String,
    pub subtitle: String,
    pub color: String,
    pub expires_at_ms: Option<u64>,
    #[serde(default)]
    pub step_num: Option<u32>,
    #[serde(default)]
    pub points: Vec<[f32; 2]>,
    #[serde(default)]
    pub anchor_element: String,
    #[serde(default)]
    pub anchor_window: String,
    #[serde(default)]
    pub spotlight: bool,
    #[serde(default)]
    pub bg_tone: String,
    #[serde(default)]
    pub bg_busy: bool,
    #[serde(default)]
    pub adapted_text_color: String,
    #[serde(default)]
    pub adapted_accent_on_light: String,
    #[serde(default)]
    pub adapted_accent_on_dark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlightEvent {
    pub id: u64,
    pub from_x: f32,
    pub from_y: f32,
    pub to_x: f32,
    pub to_y: f32,
    pub label: String,
    pub mode: String,
    pub color: String,
    pub created_at_ms: u64,
    #[serde(default)]
    pub bg_tone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkingAura {
    pub rect: [f32; 4],
    pub title: String,
    pub private_lock: bool,
    pub spotlight: bool,
    pub expires_at_ms: Option<u64>,
    #[serde(default)]
    pub bg_tone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayHudState {
    pub mode: String,
    pub private_mode: bool,
    pub private_app: String,
    pub live_vision: bool,
    pub step_text: String,
    pub pill_theme: String,
}

impl Default for OverlayHudState {
    fn default() -> Self {
        Self {
            mode: "drive".to_string(),
            private_mode: false,
            private_app: String::new(),
            live_vision: false,
            step_text: String::new(),
            pill_theme: "obsidian".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawFace {
    /// Normalized 0..=1000 screen coordinates
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedFaceOverlay {
    pub track_id: u32,
    pub name: String,
    pub subtitle: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
    pub show_box: bool,
    #[serde(default)]
    pub bg_tone: String,
}

#[derive(Debug, Clone)]
struct TrackEntry {
    track_id: u32,
    name: String,
    subtitle: String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    score: f32,
    missed_frames: u32,
    bg_tone: String,
}

#[derive(Debug, Default)]
pub struct FaceTrackerState {
    next_id: u32,
    tracks: Vec<TrackEntry>,
    pending_names: Vec<String>,
    pending_subtitles: Vec<String>,
    pub show_boxes: bool,
}

impl FaceTrackerState {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            tracks: Vec::new(),
            pending_names: Vec::new(),
            pending_subtitles: Vec::new(),
            show_boxes: false,
        }
    }

    pub fn set_names_left_to_right(&mut self, names: Vec<String>, subtitles: Vec<String>) {
        self.pending_names = names;
        self.pending_subtitles = subtitles;
        self.apply_names_to_active_tracks();
    }

    pub fn rename_target(&mut self, selector: &str, name: String, subtitle: Option<String>) -> bool {
        if self.tracks.is_empty() {
            return false;
        }
        let mut order: Vec<usize> = (0..self.tracks.len()).collect();
        order.sort_by(|&a, &b| {
            let ca = self.tracks[a].x + self.tracks[a].w * 0.5;
            let cb = self.tracks[b].x + self.tracks[b].w * 0.5;
            ca.partial_cmp(&cb).unwrap_or(std::cmp::Ordering::Equal)
        });
        let sel = selector.trim().to_ascii_lowercase();
        let target_idx = if sel == "left" || sel == "first" || sel == "1" {
            order.first().copied()
        } else if sel == "right" || sel == "last" {
            order.last().copied()
        } else if sel == "center" || sel == "middle" {
            order.get(order.len() / 2).copied()
        } else if let Ok(num) = sel.parse::<usize>() {
            if num >= 1 {
                self.tracks
                    .iter()
                    .position(|t| t.track_id == num as u32)
                    .or_else(|| order.get(num - 1).copied())
            } else {
                None
            }
        } else {
            self.tracks
                .iter()
                .position(|t| t.name.to_ascii_lowercase().contains(&sel))
        };

        if let Some(idx) = target_idx {
            self.tracks[idx].name = name;
            if let Some(sub) = subtitle {
                self.tracks[idx].subtitle = sub;
            }
            true
        } else {
            false
        }
    }

    fn apply_names_to_active_tracks(&mut self) {
        if self.pending_names.is_empty() || self.tracks.is_empty() {
            return;
        }
        let mut order: Vec<usize> = (0..self.tracks.len()).collect();
        order.sort_by(|&a, &b| {
            let ca = self.tracks[a].x + self.tracks[a].w * 0.5;
            let cb = self.tracks[b].x + self.tracks[b].w * 0.5;
            ca.partial_cmp(&cb).unwrap_or(std::cmp::Ordering::Equal)
        });
        for (slot, &track_idx) in order.iter().enumerate() {
            if let Some(n) = self.pending_names.get(slot) {
                if !n.trim().is_empty() {
                    self.tracks[track_idx].name = n.trim().to_string();
                }
            }
            if let Some(sub) = self.pending_subtitles.get(slot) {
                self.tracks[track_idx].subtitle = sub.trim().to_string();
            }
        }
    }

    pub fn update(&mut self, detections: &[RawFace]) -> Vec<TrackedFaceOverlay> {
        let mut matched_track = vec![false; self.tracks.len()];
        let mut matched_det = vec![false; detections.len()];

        // Greedy matching by combined IoU + center proximity
        let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
        for (ti, tr) in self.tracks.iter().enumerate() {
            let tcx = tr.x + tr.w * 0.5;
            let tcy = tr.y + tr.h * 0.5;
            for (di, det) in detections.iter().enumerate() {
                let dcx = det.x + det.w * 0.5;
                let dcy = det.y + det.h * 0.5;
                let dist = ((tcx - dcx).powi(2) + (tcy - dcy).powi(2)).sqrt();
                let iou = box_iou(tr.x, tr.y, tr.w, tr.h, det.x, det.y, det.w, det.h);
                if iou > 0.12 || dist < 150.0 {
                    let affinity = iou * 2.0 + (1.0 - (dist / 220.0).min(1.0));
                    pairs.push((affinity, ti, di));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        let alpha = 0.55f32;
        for (_, ti, di) in pairs {
            if matched_track[ti] || matched_det[di] {
                continue;
            }
            matched_track[ti] = true;
            matched_det[di] = true;
            let det = &detections[di];
            let tr = &mut self.tracks[ti];
            tr.x = tr.x * (1.0 - alpha) + det.x * alpha;
            tr.y = tr.y * (1.0 - alpha) + det.y * alpha;
            tr.w = tr.w * (1.0 - alpha) + det.w * alpha;
            tr.h = tr.h * (1.0 - alpha) + det.h * alpha;
            tr.score = det.score;
            tr.missed_frames = 0;
        }

        for (ti, matched) in matched_track.iter().enumerate() {
            if !matched {
                self.tracks[ti].missed_frames += 1;
            }
        }
        self.tracks.retain(|t| t.missed_frames <= 12);

        let had_tracks = !self.tracks.is_empty();
        let mut added_any = false;
        for (di, det) in detections.iter().enumerate() {
            if matched_det[di] {
                continue;
            }
            let id = self.next_id.max(1);
            self.next_id = id + 1;
            self.tracks.push(TrackEntry {
                track_id: id,
                name: format!("Person {}", id),
                subtitle: String::new(),
                x: det.x,
                y: det.y,
                w: det.w,
                h: det.h,
                score: det.score,
                missed_frames: 0,
                bg_tone: "dark".to_string(),
            });
            added_any = true;
        }

        // Apply pending left-to-right names when initial faces appear
        if added_any && !had_tracks && !self.pending_names.is_empty() {
            self.apply_names_to_active_tracks();
        } else if added_any && !self.pending_names.is_empty() {
            // Fill any default "Person N" tracks if pending_names has unused labels
            let used: Vec<String> = self.tracks.iter().map(|t| t.name.clone()).collect();
            let mut order: Vec<usize> = (0..self.tracks.len()).collect();
            order.sort_by(|&a, &b| {
                (self.tracks[a].x + self.tracks[a].w * 0.5)
                    .partial_cmp(&(self.tracks[b].x + self.tracks[b].w * 0.5))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for (slot, &idx) in order.iter().enumerate() {
                if self.tracks[idx].name.starts_with("Person ") {
                    if let Some(n) = self.pending_names.get(slot) {
                        if !n.trim().is_empty() && !used.iter().any(|u| u.eq_ignore_ascii_case(n.trim())) {
                            self.tracks[idx].name = n.trim().to_string();
                        }
                    }
                }
            }
        }

        self.snapshot()
    }

    pub fn update_bg_tones(&mut self, img: &image::RgbaImage) {
        for tr in &mut self.tracks {
            if tr.missed_frames <= 4 {
                let prev = if tr.bg_tone.is_empty() { None } else { Some(tr.bg_tone.as_str()) };
                tr.bg_tone = sample_face_flanks_bg(img, tr.x, tr.y, tr.w, prev);
            }
        }
    }

    pub fn snapshot(&self) -> Vec<TrackedFaceOverlay> {
        let mut out: Vec<TrackedFaceOverlay> = self
            .tracks
            .iter()
            .filter(|t| t.missed_frames <= 4)
            .map(|t| TrackedFaceOverlay {
                track_id: t.track_id,
                name: t.name.clone(),
                subtitle: t.subtitle.clone(),
                x: t.x,
                y: t.y,
                w: t.w,
                h: t.h,
                score: t.score,
                show_box: self.show_boxes,
                bg_tone: if t.bg_tone.is_empty() { "dark".to_string() } else { t.bg_tone.clone() },
            })
            .collect();
        out.sort_by(|a, b| {
            (a.x + a.w * 0.5)
                .partial_cmp(&(b.x + b.w * 0.5))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
        self.pending_names.clear();
        self.pending_subtitles.clear();
        self.next_id = 1;
    }
}

pub fn box_iou(ax: f32, ay: f32, aw: f32, ah: f32, bx: f32, by: f32, bw: f32, bh: f32) -> f32 {
    let x1 = ax.max(bx);
    let y1 = ay.max(by);
    let x2 = (ax + aw).min(bx + bw);
    let y2 = (ay + ah).min(by + bh);
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = aw.max(0.0) * ah.max(0.0);
    let area_b = bw.max(0.0) * bh.max(0.0);
    let union = area_a + area_b - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

pub fn nms_faces(mut dets: Vec<RawFace>, iou_thresh: f32) -> Vec<RawFace> {
    dets.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    let mut keep: Vec<RawFace> = Vec::new();
    for d in dets {
        let suppressed = keep
            .iter()
            .any(|k| box_iou(k.x, k.y, k.w, k.h, d.x, d.y, d.w, d.h) > iou_thresh);
        if !suppressed {
            keep.push(d);
        }
    }
    keep
}

/// Decodes one YuNet feature-map stride using OpenCV's exact `face_detect.cpp` equations.
pub fn decode_yunet_stride(
    cls: &[f32],
    obj: &[f32],
    bbox: &[f32],
    stride: usize,
    inp_w: usize,
    inp_h: usize,
    score_thresh: f32,
    out: &mut Vec<RawFace>,
) {
    let feat_w = inp_w / stride;
    let feat_h = inp_h / stride;
    let count = feat_w * feat_h;
    if cls.len() < count || obj.len() < count || bbox.len() < count * 4 {
        return;
    }
    let s = stride as f32;
    let iw = inp_w as f32;
    let ih = inp_h as f32;

    for r in 0..feat_h {
        for c in 0..feat_w {
            let idx = r * feat_w + c;
            let cls_s = cls[idx].clamp(0.0, 1.0);
            let obj_s = obj[idx].clamp(0.0, 1.0);
            let score = (cls_s * obj_s).sqrt();
            if score < score_thresh {
                continue;
            }
            let b = idx * 4;
            let cx = (c as f32 + bbox[b]) * s;
            let cy = (r as f32 + bbox[b + 1]) * s;
            let bw = bbox[b + 2].exp() * s;
            let bh = bbox[b + 3].exp() * s;
            if !bw.is_finite() || !bh.is_finite() || bw < 8.0 || bh < 8.0 {
                continue;
            }
            let x1 = (cx - bw * 0.5).clamp(0.0, iw);
            let y1 = (cy - bh * 0.5).clamp(0.0, ih);
            let w_clamped = bw.min(iw - x1).max(1.0);
            let h_clamped = bh.min(ih - y1).max(1.0);
            out.push(RawFace {
                x: (x1 / iw) * 1000.0,
                y: (y1 / ih) * 1000.0,
                w: (w_clamped / iw) * 1000.0,
                h: (h_clamped / ih) * 1000.0,
                score,
            });
        }
    }
}

pub fn yunet_model_path() -> PathBuf {
    models_dir().join(YUNET_FILENAME)
}

pub async fn ensure_yunet_model() -> Result<PathBuf, String> {
    let dest = yunet_model_path();
    if let Ok(meta) = fs::metadata(&dest) {
        if meta.len() >= 150_000 {
            return Ok(dest);
        }
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("MIKO-AR-Overlay/1.8")
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))?;

    let mut last_err = String::new();
    for url in [YUNET_URL_PRIMARY, YUNET_URL_FALLBACK] {
        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(bytes) if bytes.len() >= 150_000 => {
                    if let Some(parent) = dest.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    fs::write(&dest, &bytes)
                        .map_err(|e| format!("Failed saving {}: {}", dest.display(), e))?;
                    return Ok(dest);
                }
                Ok(bytes) => last_err = format!("Downloaded file too small ({} bytes)", bytes.len()),
                Err(e) => last_err = format!("Read error: {}", e),
            },
            Ok(resp) => last_err = format!("HTTP {} from {}", resp.status(), url),
            Err(e) => last_err = format!("Download error: {}", e),
        }
    }
    Err(format!("Failed to download YuNet face detector (~230 KB): {}", last_err))
}

struct StrideIndices {
    stride: usize,
    cls: usize,
    obj: usize,
    bbox: usize,
}

pub struct YuNetDetector {
    session: Session,
    input_name: String,
    strides: Vec<StrideIndices>,
}

impl YuNetDetector {
    pub fn load() -> Result<Self, String> {
        let env = ensure_ort_env()?;
        let path = yunet_model_path();
        if !path.exists() {
            return Err("YuNet face detection model is not downloaded yet.".to_string());
        }
        let session = Session::builder(env)
            .map_err(|e| format!("ORT Session::builder failed: {}", e))?
            .with_intra_threads(2)
            .map_err(|e| format!("ORT with_intra_threads failed: {}", e))?
            .commit_from_file(&path)
            .map_err(|e| format!("Failed to load YuNet ONNX: {}", e))?;

        let input_name = session
            .inputs()
            .first()
            .map(|i| i.name().to_string())
            .unwrap_or_else(|| "input".to_string());

        let mut name_map: HashMap<String, usize> = HashMap::new();
        for (i, out) in session.outputs().iter().enumerate() {
            name_map.insert(out.name().to_string(), i);
        }

        let mut strides = Vec::new();
        for s in [8usize, 16, 32] {
            if let (Some(&cls), Some(&obj), Some(&bbox)) = (
                name_map.get(&format!("cls_{}", s)),
                name_map.get(&format!("obj_{}", s)),
                name_map.get(&format!("bbox_{}", s)),
            ) {
                strides.push(StrideIndices { stride: s, cls, obj, bbox });
            }
        }
        if strides.is_empty() {
            return Err("Unexpected YuNet ONNX output tensor layout.".to_string());
        }

        Ok(Self {
            session,
            input_name,
            strides,
        })
    }

    pub fn detect(&mut self, img: &image::RgbaImage, score_thresh: f32) -> Result<Vec<RawFace>, String> {
        let orig_w = img.width().max(1);
        let orig_h = img.height().max(1);
        let inp_w: u32 = 640;
        let scaled_h = ((orig_h as f32 * (inp_w as f32 / orig_w as f32)) / 32.0).round() as u32 * 32;
        let inp_h = scaled_h.clamp(256, 640);

        let resized = image::imageops::resize(img, inp_w, inp_h, FilterType::Triangle);
        let plane = (inp_w * inp_h) as usize;
        let mut data = vec![0.0f32; 3 * plane];
        let raw = resized.as_raw();
        for idx in 0..plane {
            let p = idx * 4;
            // YuNet expects BGR in [0..255] NCHW layout
            data[idx] = raw[p + 2] as f32;
            data[plane + idx] = raw[p + 1] as f32;
            data[2 * plane + idx] = raw[p] as f32;
        }

        let inp_t = Tensor::from_array(([1usize, 3, inp_h as usize, inp_w as usize], data))
            .map_err(|e| format!("YuNet tensor creation failed: {}", e))?;
        let outputs = self
            .session
            .run(ort::inputs![self.input_name.as_str() => inp_t])
            .map_err(|e| format!("YuNet inference failed: {}", e))?;

        let mut dets = Vec::new();
        for st in &self.strides {
            let Ok((_, cls)) = outputs[st.cls].try_extract_tensor::<f32>() else { continue };
            let Ok((_, obj)) = outputs[st.obj].try_extract_tensor::<f32>() else { continue };
            let Ok((_, bbox)) = outputs[st.bbox].try_extract_tensor::<f32>() else { continue };
            decode_yunet_stride(
                cls,
                obj,
                bbox,
                st.stride,
                inp_w as usize,
                inp_h as usize,
                score_thresh,
                &mut dets,
            );
        }

        Ok(nms_faces(dets, 0.35))
    }
}

#[derive(Clone)]
pub struct OverlayContext {
    pub manager: Arc<OverlayManager>,
    pub app: AppHandle,
}

#[derive(Debug, Clone)]
pub struct BgSample {
    pub luma: f32,
    #[allow(dead_code)]
    pub std_dev: f32,
    pub tone: String,
    pub busy: bool,
}

#[derive(Debug, Clone)]
struct LumaGrid {
    w: usize,
    h: usize,
    luma: Vec<f32>,
}

impl LumaGrid {
    fn from_image(img: &image::RgbaImage) -> Self {
        let gw = 64usize;
        let gh = 36usize;
        let iw = img.width().max(1);
        let ih = img.height().max(1);
        let mut luma = Vec::with_capacity(gw * gh);
        for gy in 0..gh {
            let py = (((gy as f32 + 0.5) / gh as f32) * ih as f32)
                .clamp(0.0, (ih - 1) as f32) as u32;
            for gx in 0..gw {
                let px = (((gx as f32 + 0.5) / gw as f32) * iw as f32)
                    .clamp(0.0, (iw - 1) as f32) as u32;
                let p = img.get_pixel(px, py);
                luma.push(rgb_relative_luminance(p[0], p[1], p[2]));
            }
        }
        Self { w: gw, h: gh, luma }
    }

    fn sample_tone(&self, nx: f32, ny: f32, nw: f32, nh: f32) -> String {
        let x0 = ((nx.clamp(0.0, 1000.0) / 1000.0) * self.w as f32).floor() as usize;
        let y0 = ((ny.clamp(0.0, 1000.0) / 1000.0) * self.h as f32).floor() as usize;
        let x1 = (((nx + nw.max(20.0)).clamp(0.0, 1000.0) / 1000.0) * self.w as f32).ceil() as usize;
        let y1 = (((ny + nh.max(20.0)).clamp(0.0, 1000.0) / 1000.0) * self.h as f32).ceil() as usize;
        let x0 = x0.min(self.w - 1);
        let y0 = y0.min(self.h - 1);
        let x1 = x1.max(x0 + 1).min(self.w);
        let y1 = y1.max(y0 + 1).min(self.h);
        let mut sum = 0.0f32;
        let mut cnt = 0usize;
        for y in y0..y1 {
            let row = y * self.w;
            for x in x0..x1 {
                sum += self.luma[row + x];
                cnt += 1;
            }
        }
        let mean = if cnt > 0 { sum / cnt as f32 } else { 0.05 };
        classify_tone_with_hysteresis(mean, None).to_string()
    }
}

pub fn srgb_to_linear(c: u8) -> f32 {
    let v = c as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub fn rgb_relative_luminance(r: u8, g: u8, b: u8) -> f32 {
    0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b)
}

pub fn contrast_ratio(l1: f32, l2: f32) -> f32 {
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Classifies WCAG linear relative luminance into `"light"` or `"dark"`.
/// Crossover `0.179` is the exact WCAG equal-contrast midpoint between black and white.
/// Hysteresis (`0.145..0.225`) prevents flicker when a live tag crosses mid-tones.
pub fn classify_tone_with_hysteresis(luma: f32, prev_tone: Option<&str>) -> &'static str {
    match prev_tone {
        Some("light") => {
            if luma < 0.145 {
                "dark"
            } else {
                "light"
            }
        }
        Some("dark") => {
            if luma > 0.225 {
                "light"
            } else {
                "dark"
            }
        }
        _ => {
            if luma >= 0.179 {
                "light"
            } else {
                "dark"
            }
        }
    }
}

pub fn parse_css_color_rgb(color: &str) -> Option<(u8, u8, u8)> {
    let s = color.trim().to_ascii_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 3 || hex.len() == 4 {
            let b = hex.as_bytes();
            let nib = |ch: u8| -> Option<u8> {
                let d = (ch as char).to_digit(16)? as u8;
                Some((d << 4) | d)
            };
            return Some((nib(b[0])?, nib(b[1])?, nib(b[2])?));
        } else if hex.len() == 6 || hex.len() == 8 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some((r, g, b));
        }
        return None;
    }
    match s.as_str() {
        "white" => Some((255, 255, 255)),
        "black" => Some((0, 0, 0)),
        "red" => Some((239, 68, 68)),
        "green" | "emerald" => Some((52, 211, 153)),
        "blue" => Some((59, 130, 246)),
        "yellow" | "amber" | "gold" => Some((251, 191, 36)),
        "orange" => Some((249, 115, 22)),
        "cyan" | "aqua" | "teal" => Some((34, 211, 238)),
        "purple" | "violet" => Some((167, 139, 250)),
        "pink" | "magenta" | "coral" => Some((244, 114, 182)),
        "gray" | "grey" => Some((148, 163, 184)),
        _ => None,
    }
}

/// Preserves the hue of `color` while shifting lightness toward deep ink or crisp off-white
/// until WCAG contrast against `bg_luma` reaches at least `target_ratio`.
pub fn adapt_color_for_bg(color: &str, bg_luma: f32, target_ratio: f32) -> String {
    let (r0, g0, b0) = parse_css_color_rgb(color).unwrap_or((52, 211, 153));
    let fg_luma = rgb_relative_luminance(r0, g0, b0);
    if contrast_ratio(fg_luma, bg_luma) >= target_ratio {
        return format!("#{:02x}{:02x}{:02x}", r0, g0, b0);
    }
    let (tr, tg, tb) = if bg_luma >= 0.179 {
        (11.0f32, 18.0f32, 32.0f32) // deep ink on light background
    } else {
        (248.0f32, 250.0f32, 252.0f32) // luminous off-white on dark background
    };
    for step in 1..=20 {
        let t = step as f32 / 20.0;
        let r = (r0 as f32 + (tr - r0 as f32) * t).round().clamp(0.0, 255.0) as u8;
        let g = (g0 as f32 + (tg - g0 as f32) * t).round().clamp(0.0, 255.0) as u8;
        let b = (b0 as f32 + (tb - b0 as f32) * t).round().clamp(0.0, 255.0) as u8;
        if contrast_ratio(rgb_relative_luminance(r, g, b), bg_luma) >= target_ratio {
            return format!("#{:02x}{:02x}{:02x}", r, g, b);
        }
    }
    if bg_luma >= 0.179 {
        "#0b1220".to_string()
    } else {
        "#f8fafc".to_string()
    }
}

pub fn sample_region_bg(img: &image::RgbaImage, nx: f32, ny: f32, nw: f32, nh: f32) -> BgSample {
    let iw = img.width().max(1);
    let ih = img.height().max(1);
    let px0 = ((nx.clamp(0.0, 1000.0) / 1000.0) * iw as f32).floor() as u32;
    let py0 = ((ny.clamp(0.0, 1000.0) / 1000.0) * ih as f32).floor() as u32;
    let pw = ((nw.max(18.0) / 1000.0) * iw as f32).ceil().max(16.0) as u32;
    let ph = ((nh.max(18.0) / 1000.0) * ih as f32).ceil().max(16.0) as u32;

    let x0 = px0.min(iw - 1);
    let y0 = py0.min(ih - 1);
    let x1 = (x0.saturating_add(pw)).min(iw).max(x0 + 1);
    let y1 = (y0.saturating_add(ph)).min(ih).max(y0 + 1);

    let span = (x1 - x0).max(y1 - y0);
    let step = (span / 24).max(1);

    let mut lin_sum = 0.0f64;
    let mut perc_sum = 0.0f64;
    let mut perc_sq_sum = 0.0f64;
    let mut count = 0u64;

    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let p = img.get_pixel(x, y);
            let lin = rgb_relative_luminance(p[0], p[1], p[2]) as f64;
            let perc = (0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64) / 255.0;
            lin_sum += lin;
            perc_sum += perc;
            perc_sq_sum += perc * perc;
            count += 1;
            x = x.saturating_add(step);
        }
        y = y.saturating_add(step);
    }

    if count == 0 {
        return BgSample {
            luma: 0.05,
            std_dev: 0.0,
            tone: "dark".to_string(),
            busy: false,
        };
    }
    let n = count as f64;
    let mean_lin = (lin_sum / n) as f32;
    let mean_perc = perc_sum / n;
    let var_perc = (perc_sq_sum / n - mean_perc * mean_perc).max(0.0);
    let std_dev = var_perc.sqrt() as f32;
    let tone = classify_tone_with_hysteresis(mean_lin, None).to_string();
    BgSample {
        luma: mean_lin,
        std_dev,
        tone,
        busy: std_dev >= 0.16,
    }
}

/// Samples two flanking strips just outside a face name pill (avoiding self-capture feedback)
/// and applies hysteresis so moving head tags adapt smoothly without flickering.
pub fn sample_face_flanks_bg(
    img: &image::RgbaImage,
    fx: f32,
    fy: f32,
    fw: f32,
    prev_tone: Option<&str>,
) -> String {
    let cx = (fx + fw * 0.5).clamp(0.0, 1000.0);
    let band_y = (fy - 52.0).clamp(4.0, 960.0);
    let band_h = 34.0f32;
    let mut sum_luma = 0.0f32;
    let mut samples = 0usize;

    if cx > 135.0 {
        let s = sample_region_bg(img, (cx - 155.0).max(0.0), band_y, 50.0, band_h);
        sum_luma += s.luma;
        samples += 1;
    }
    if cx < 865.0 {
        let s = sample_region_bg(img, (cx + 105.0).min(950.0), band_y, 50.0, band_h);
        sum_luma += s.luma;
        samples += 1;
    }
    if samples == 0 {
        let s = sample_region_bg(img, (cx - 40.0).max(0.0), (band_y - 36.0).max(0.0), 80.0, 28.0);
        sum_luma += s.luma;
        samples = 1;
    }
    classify_tone_with_hysteresis(sum_luma / samples as f32, prev_tone).to_string()
}

fn overlay_item_label_rect(kind: &str, x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
    match kind.to_ascii_lowercase().as_str() {
        "box" | "reticle" | "dry_run" => (x, (y - 32.0).max(0.0), w.clamp(70.0, 200.0), 32.0),
        "circle" => ((x - 65.0).max(0.0), (y - w * 0.5 - 36.0).max(0.0), 130.0, 34.0),
        "arrow" => ((x - 60.0).max(0.0), (y - 38.0).max(0.0), 120.0, 36.0),
        "card" => {
            let lx = if x + w + 180.0 <= 990.0 {
                x + w + 8.0
            } else {
                (x - 180.0).max(8.0)
            };
            (lx, y.clamp(0.0, 880.0), 170.0, h.clamp(75.0, 140.0))
        }
        "badge" => ((x - 75.0).max(0.0), (y - 44.0).max(0.0), 150.0, 44.0),
        "step" => ((x - 30.0).max(0.0), (y - 24.0).max(0.0), 170.0, 48.0),
        _ => ((x - 85.0).max(0.0), (y - 28.0).max(0.0), 170.0, 56.0),
    }
}

pub struct OverlayManager {
    annotations: Mutex<Vec<OverlayItem>>,
    next_ann_id: Mutex<u64>,
    pub tracking_active: Arc<AtomicBool>,
    tracker: Arc<Mutex<FaceTrackerState>>,
    flights: Mutex<Vec<FlightEvent>>,
    last_flight_pos: Mutex<(f32, f32)>,
    aura: Mutex<Option<WorkingAura>>,
    password_shields: Mutex<Vec<[f32; 4]>>,
    hud: Mutex<OverlayHudState>,
    hud_saved_pos: Mutex<Option<(f64, f64)>>,
    hud_size: Mutex<(f64, f64)>,
    anchor_thread_active: Arc<AtomicBool>,
    last_luma_grid: Mutex<Option<(Instant, LumaGrid)>>,
}

impl OverlayManager {
    pub fn new() -> Self {
        Self {
            annotations: Mutex::new(Vec::new()),
            next_ann_id: Mutex::new(1),
            tracking_active: Arc::new(AtomicBool::new(false)),
            tracker: Arc::new(Mutex::new(FaceTrackerState::new())),
            flights: Mutex::new(Vec::new()),
            last_flight_pos: Mutex::new((500.0, 48.0)),
            aura: Mutex::new(None),
            password_shields: Mutex::new(Vec::new()),
            hud: Mutex::new(OverlayHudState::default()),
            hud_saved_pos: Mutex::new(None),
            hud_size: Mutex::new((380.0, 44.0)),
            anchor_thread_active: Arc::new(AtomicBool::new(false)),
            last_luma_grid: Mutex::new(None),
        }
    }

    fn cache_luma_grid(&self, img: &image::RgbaImage) {
        let grid = LumaGrid::from_image(img);
        *self.last_luma_grid.lock().unwrap() = Some((Instant::now(), grid));
    }

    fn sample_cached_tone(&self, nx: f32, ny: f32, nw: f32, nh: f32, max_age_secs: u64) -> Option<String> {
        let guard = self.last_luma_grid.lock().unwrap();
        if let Some((ts, ref grid)) = *guard {
            if ts.elapsed() <= Duration::from_secs(max_age_secs) {
                return Some(grid.sample_tone(nx, ny, nw, nh));
            }
        }
        None
    }

    pub fn set_hud_saved_pos(&self, pos: Option<(f64, f64)>) {
        *self.hud_saved_pos.lock().unwrap() = pos;
    }

    pub fn set_hud_size(&self, w: f64, h: f64) {
        *self.hud_size.lock().unwrap() = (w, h);
    }

    pub fn is_hud_active(&self) -> bool {
        if self.tracking_active.load(Ordering::SeqCst) {
            return true;
        }
        let now = now_ms();
        let has_anns = {
            let mut anns = self.annotations.lock().unwrap();
            anns.retain(|a| a.expires_at_ms.map(|e| e > now).unwrap_or(true));
            !anns.is_empty()
        };
        if has_anns {
            return true;
        }
        let has_aura = {
            let mut au = self.aura.lock().unwrap();
            if let Some(ref a) = *au {
                if a.expires_at_ms.map(|e| e <= now).unwrap_or(false) {
                    *au = None;
                }
            }
            au.is_some()
        };
        if has_aura {
            return true;
        }
        if !self.password_shields.lock().unwrap().is_empty() {
            return true;
        }
        let hud = self.hud.lock().unwrap();
        hud.live_vision || hud.private_mode || hud.mode == "guide" || hud.mode == "dry_run"
    }

    pub fn reposition_hud(&self, app: &AppHandle) {
        if let Some(win) = app.get_webview_window("hud") {
            let saved = *self.hud_saved_pos.lock().unwrap();
            let (hw, hh) = *self.hud_size.lock().unwrap();
            let mon_opt = win
                .current_monitor()
                .ok()
                .flatten()
                .or_else(|| win.primary_monitor().ok().flatten());
            if let (Some(mon), Ok(sf)) = (mon_opt, win.scale_factor()) {
                let mx = mon.position().x as f64 / sf;
                let my = mon.position().y as f64 / sf;
                let mw = mon.size().width as f64 / sf;
                let mh = mon.size().height as f64 / sf;
                let (x, y) = crate::config::compute_hud_position(saved, mx, my, mw, mh, hw, hh);
                let _ = win.set_position(LogicalPosition::new(x, y));
            }
        }
    }

    pub fn show_hud_window(&self, app: &AppHandle) {
        if let Some(win) = app.get_webview_window("hud") {
            self.reposition_hud(app);
            let _ = win.set_always_on_top(true);
            let _ = win.show();
        }
    }

    pub fn hide_hud_window(app: &AppHandle) {
        if let Some(win) = app.get_webview_window("hud") {
            let _ = win.hide();
        }
    }

    pub fn seed_hud(&self, mode: String, private_mode: bool, private_app: String, pill_theme: String) {
        let mut h = self.hud.lock().unwrap();
        h.mode = mode;
        h.private_mode = private_mode;
        h.private_app = private_app;
        h.pill_theme = pill_theme;
    }

    pub fn is_active(&self) -> bool {
        if self.tracking_active.load(Ordering::SeqCst) {
            return true;
        }
        let now = now_ms();
        let has_anns = {
            let mut anns = self.annotations.lock().unwrap();
            anns.retain(|a| a.expires_at_ms.map(|e| e > now).unwrap_or(true));
            !anns.is_empty()
        };
        if has_anns {
            return true;
        }
        let has_flights = {
            let mut fl = self.flights.lock().unwrap();
            fl.retain(|f| now.saturating_sub(f.created_at_ms) < 2600);
            !fl.is_empty()
        };
        if has_flights {
            return true;
        }
        let has_aura = {
            let mut au = self.aura.lock().unwrap();
            if let Some(ref a) = *au {
                if a.expires_at_ms.map(|e| e <= now).unwrap_or(false) {
                    *au = None;
                }
            }
            au.is_some()
        };
        if has_aura {
            return true;
        }
        if !self.password_shields.lock().unwrap().is_empty() {
            return true;
        }
        let hud = self.hud.lock().unwrap();
        hud.live_vision || hud.private_mode || hud.mode == "guide" || hud.mode == "dry_run"
    }

    pub fn snapshot_json(&self) -> Value {
        let now = now_ms();
        let anns = {
            let mut g = self.annotations.lock().unwrap();
            g.retain(|a| a.expires_at_ms.map(|e| e > now).unwrap_or(true));
            g.clone()
        };
        let flights = {
            let mut fl = self.flights.lock().unwrap();
            fl.retain(|f| now.saturating_sub(f.created_at_ms) < 2600);
            fl.clone()
        };
        let aura = {
            let mut au = self.aura.lock().unwrap();
            if let Some(ref a) = *au {
                if a.expires_at_ms.map(|e| e <= now).unwrap_or(false) {
                    *au = None;
                }
            }
            au.clone()
        };
        let password_shields = self.password_shields.lock().unwrap().clone();
        let hud = self.hud.lock().unwrap().clone();
        let faces = self.tracker.lock().unwrap().snapshot();
        json!({
            "annotations": anns,
            "faces": faces,
            "tracking": self.tracking_active.load(Ordering::SeqCst),
            "flights": flights,
            "aura": aura,
            "password_shields": password_shields,
            "hud": hud,
        })
    }

    pub fn emit_state(&self, app: &AppHandle) {
        let snap = self.snapshot_json();
        let _ = app.emit_to("overlay", "overlay-update", snap.clone());
        let _ = app.emit_to("hud", "overlay-update", snap);
    }

    pub fn trigger_flight(
        self: &Arc<Self>,
        app: &AppHandle,
        to_x: f32,
        to_y: f32,
        label: &str,
        mode: &str,
        color: &str,
    ) {
        let now = now_ms();
        let tx = to_x.clamp(20.0, 980.0);
        let ty = to_y.clamp(20.0, 980.0);
        let (fx, fy) = {
            let mut lp = self.last_flight_pos.lock().unwrap();
            let prev = *lp;
            *lp = (tx, ty);
            prev
        };
        let id = {
            let mut nid = self.next_ann_id.lock().unwrap();
            let v = *nid;
            *nid += 1;
            v
        };
        let bg_tone = self
            .sample_cached_tone((tx - 60.0).max(0.0), (ty - 42.0).max(0.0), 120.0, 36.0, 8)
            .unwrap_or_else(|| "light".to_string());
        {
            let mut fl = self.flights.lock().unwrap();
            fl.retain(|f| now.saturating_sub(f.created_at_ms) < 2600);
            fl.push(FlightEvent {
                id,
                from_x: fx,
                from_y: fy,
                to_x: tx,
                to_y: ty,
                label: label.chars().take(72).collect(),
                mode: mode.to_string(),
                color: color.to_string(),
                created_at_ms: now,
                bg_tone,
            });
        }
        show_overlay_window(app);
        self.emit_state(app);

        // Auto-hide overlay after flight expires if nothing else is active
        let mgr = self.clone();
        let app_c = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(2800));
            if !mgr.is_active() {
                mgr.emit_state(&app_c);
                if let Some(win) = app_c.get_webview_window("overlay") {
                    let _ = win.hide();
                }
            }
        });
    }

    pub fn set_working_aura(
        &self,
        app: &AppHandle,
        rect: [f32; 4],
        title: &str,
        private_lock: bool,
        spotlight: bool,
        duration_secs: Option<f64>,
    ) {
        let now = now_ms();
        let expires_at_ms = duration_secs
            .filter(|&d| d > 0.0)
            .map(|d| now + (d * 1000.0) as u64);
        let bg_tone = self
            .sample_cached_tone(rect[0], (rect[1] - 28.0).max(0.0), 180.0, 32.0, 4)
            .unwrap_or_else(|| {
                if let Ok(frame) = capture_primary_screen() {
                    self.cache_luma_grid(&frame);
                    sample_region_bg(&frame, rect[0], (rect[1] - 28.0).max(0.0), 180.0, 32.0).tone
                } else {
                    "light".to_string()
                }
            });
        {
            let mut au = self.aura.lock().unwrap();
            *au = Some(WorkingAura {
                rect,
                title: title.chars().take(60).collect(),
                private_lock,
                spotlight,
                expires_at_ms,
                bg_tone,
            });
        }
        show_overlay_window(app);
        self.show_hud_window(app);
        self.emit_state(app);
    }

    pub fn set_privacy_shields(
        &self,
        app: &AppHandle,
        password_rects: Vec<[f32; 4]>,
        private_rect: Option<([f32; 4], String)>,
    ) {
        let has_pwd = !password_rects.is_empty();
        {
            *self.password_shields.lock().unwrap() = password_rects;
        }
        if let Some((rect, title)) = private_rect {
            self.set_working_aura(app, rect, &title, true, false, Some(6.0));
        } else if has_pwd {
            show_overlay_window(app);
            self.show_hud_window(app);
            self.emit_state(app);
        } else {
            self.emit_state(app);
        }
    }

    pub fn update_hud(
        &self,
        app: &AppHandle,
        mode: Option<String>,
        private_mode: Option<bool>,
        private_app: Option<String>,
        live_vision: Option<bool>,
        step_text: Option<String>,
        pill_theme: Option<String>,
    ) {
        {
            let mut h = self.hud.lock().unwrap();
            if let Some(m) = mode {
                h.mode = m;
            }
            if let Some(pm) = private_mode {
                h.private_mode = pm;
            }
            if let Some(pa) = private_app {
                h.private_app = pa;
            }
            if let Some(lv) = live_vision {
                h.live_vision = lv;
            }
            if let Some(st) = step_text {
                h.step_text = st;
            }
            if let Some(pt) = pill_theme {
                h.pill_theme = pt;
            }
        }
        if self.is_active() {
            show_overlay_window(app);
        } else if let Some(win) = app.get_webview_window("overlay") {
            let _ = win.hide();
        }
        if self.is_hud_active() {
            self.show_hud_window(app);
        } else {
            Self::hide_hud_window(app);
        }
        self.emit_state(app);
    }

    pub fn draw_items(self: &Arc<Self>, app: &AppHandle, items: Vec<Value>, clear_previous: bool) -> Result<String, String> {
        let now = now_ms();
        let (_, _, mon_w, mon_h) = crate::hands::primary_monitor_bounds();
        // Capture once BEFORE showing/updating overlay items so text dynamically adapts to the true screen background
        let bg_frame = capture_primary_screen().ok();
        if let Some(ref frame) = bg_frame {
            self.cache_luma_grid(frame);
        }
        let mut parsed = Vec::new();
        let mut has_anchored = false;
        let mut spotlight_rect: Option<([f32; 4], String)> = None;
        let mut next_id = self.next_ann_id.lock().unwrap();
        for raw in items {
            let id = *next_id;
            *next_id += 1;
            let kind = raw["kind"].as_str().unwrap_or("badge").to_string();
            let raw_x = raw["x"].as_f64().unwrap_or(500.0) as f32;
            let raw_y = raw["y"].as_f64().unwrap_or(500.0) as f32;
            let raw_w = raw["w"].as_f64().unwrap_or(120.0) as f32;
            let raw_h = raw["h"].as_f64().unwrap_or(80.0) as f32;
            let raw_x2 = raw["x2"].as_f64().unwrap_or(raw_x as f64) as f32;
            let raw_y2 = raw["y2"].as_f64().unwrap_or(raw_y as f64) as f32;
            let force_pixels = raw["coord_space"]
                .as_str()
                .map(|s| s.eq_ignore_ascii_case("pixels"))
                .unwrap_or(false);
            let (mut x, mut y, mut w, mut h, mut x2, mut y2) = normalize_overlay_coords(
                raw_x,
                raw_y,
                raw_w,
                raw_h,
                raw_x2,
                raw_y2,
                force_pixels,
                mon_w,
                mon_h,
            );
            let text = raw["text"].as_str().unwrap_or("").to_string();
            let subtitle = raw["subtitle"].as_str().unwrap_or("").to_string();
            let color = raw["color"].as_str().unwrap_or("#34d399").to_string();
            let step_num = raw["step_num"].as_u64().map(|n| n.clamp(1, 99) as u32);
            let spotlight = raw["spotlight"].as_bool().unwrap_or(false);
            let anchor_element = raw["anchor_element"].as_str().unwrap_or("").trim().to_string();
            let anchor_text = raw["anchor_text"].as_str().unwrap_or("").trim().to_string();
            let anchor_region = raw["anchor_region"].as_str().unwrap_or("").trim().to_string();
            let anchor_window = raw["anchor_window"].as_str().unwrap_or("").trim().to_string();
            let mut points = Vec::new();
            if let Some(arr) = raw["points"].as_array() {
                let mw_f = mon_w.max(1) as f32;
                let mh_f = mon_h.max(1) as f32;
                let pts_pixels = force_pixels
                    || arr.iter().any(|p| {
                        p.as_array()
                            .map(|pair| {
                                pair.first().and_then(|v| v.as_f64()).unwrap_or(0.0) > 1000.0
                                    || pair.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) > 1000.0
                            })
                            .unwrap_or(false)
                    });
                for p in arr.iter().take(48) {
                    if let Some(pair) = p.as_array() {
                        if pair.len() >= 2 {
                            let mut px = pair[0].as_f64().unwrap_or(500.0) as f32;
                            let mut py = pair[1].as_f64().unwrap_or(500.0) as f32;
                            if pts_pixels {
                                px = px * 1000.0 / mw_f;
                                py = py * 1000.0 / mh_f;
                            }
                            points.push([px.clamp(0.0, 1000.0), py.clamp(0.0, 1000.0)]);
                        }
                    }
                }
            }
            let win_opt = if anchor_window.is_empty() { None } else { Some(anchor_window.as_str()) };
            let reg_opt = if anchor_region.is_empty() { None } else { Some(anchor_region.as_str()) };
            let anchored_rect: Option<[f32; 4]> = if !anchor_element.is_empty() {
                has_anchored = true;
                crate::hands::find_element_rect_norm1000(&anchor_element, win_opt)
                    .or_else(|| crate::hands::find_text_rect_norm1000(&anchor_element, reg_opt))
            } else if !anchor_text.is_empty() {
                crate::hands::find_text_rect_norm1000(&anchor_text, reg_opt)
                    .or_else(|| crate::hands::find_element_rect_norm1000(&anchor_text, win_opt))
            } else {
                None
            };
            if let Some([rx, ry, rw, rh]) = anchored_rect {
                let kind_low = kind.to_ascii_lowercase();
                if kind_low == "arrow" {
                    let tx = (rx + rw * 0.5).clamp(0.0, 1000.0);
                    let ty = (ry + rh * 0.5).clamp(0.0, 1000.0);
                    let dx = 500.0 - tx;
                    let dy = 500.0 - ty;
                    let dist = (dx * dx + dy * dy).sqrt().max(1.0);
                    x = (tx + (dx / dist) * 110.0).clamp(24.0, 976.0);
                    y = (ty + (dy / dist) * 110.0).clamp(24.0, 976.0);
                    x2 = tx;
                    y2 = ty;
                } else if matches!(kind_low.as_str(), "step" | "badge" | "text" | "circle") {
                    x = (rx + rw * 0.5).clamp(0.0, 1000.0);
                    y = (ry + rh * 0.5).clamp(0.0, 1000.0);
                    w = rw.max(28.0).clamp(1.0, 1000.0);
                    h = rh.max(24.0).clamp(1.0, 1000.0);
                } else {
                    x = (rx - 4.0).clamp(0.0, 1000.0);
                    y = (ry - 4.0).clamp(0.0, 1000.0);
                    w = (rw + 8.0).clamp(16.0, 1000.0 - x);
                    h = (rh + 8.0).clamp(16.0, 1000.0 - y);
                }
            }
            if spotlight {
                spotlight_rect = Some(([x.clamp(0.0, 1000.0), y.clamp(0.0, 1000.0), w.clamp(24.0, 1000.0), h.clamp(24.0, 1000.0)], text.clone()));
            }
            let expires_at_ms = raw["duration_secs"]
                .as_f64()
                .filter(|&d| d > 0.0)
                .map(|d| now + (d * 1000.0) as u64);
            let cx = x.clamp(0.0, 1000.0);
            let cy = y.clamp(0.0, 1000.0);
            let cw = w.clamp(1.0, 1000.0);
            let ch = h.clamp(1.0, 1000.0);
            let (bg_tone, bg_busy, bg_luma) = if let Some(ref frame) = bg_frame {
                let (sx, sy, sw, sh) = overlay_item_label_rect(&kind, cx, cy, cw, ch);
                let sample = sample_region_bg(frame, sx, sy, sw, sh);
                (sample.tone, sample.busy, sample.luma)
            } else {
                ("light".to_string(), false, 0.85)
            };
            let adapted_text_color = adapt_color_for_bg(&color, bg_luma, 7.0);
            let adapted_accent_on_light = adapt_color_for_bg(&color, 0.94, 4.8);
            let adapted_accent_on_dark = adapt_color_for_bg(&color, 0.02, 4.8);
            parsed.push(OverlayItem {
                id,
                kind,
                x: cx,
                y: cy,
                w: cw,
                h: ch,
                x2: x2.clamp(0.0, 1000.0),
                y2: y2.clamp(0.0, 1000.0),
                text,
                subtitle,
                color,
                expires_at_ms,
                step_num,
                points,
                anchor_element,
                anchor_window,
                spotlight,
                bg_tone,
                bg_busy,
                adapted_text_color,
                adapted_accent_on_light,
                adapted_accent_on_dark,
            });
        }
        drop(next_id);

        if parsed.is_empty() {
            return Err("Provide at least one overlay item in `items`.".to_string());
        }

        let count = parsed.len();
        {
            let mut g = self.annotations.lock().unwrap();
            if clear_previous {
                g.clear();
            }
            g.extend(parsed);
        }
        if let Some((sr, st)) = spotlight_rect {
            self.set_working_aura(app, sr, &st, false, true, Some(15.0));
        }
        show_overlay_window(app);
        self.show_hud_window(app);
        self.emit_state(app);

        if has_anchored && !self.anchor_thread_active.swap(true, Ordering::SeqCst) {
            let mgr = self.clone();
            let app_c = app.clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(330));
                    let targets: Vec<(u64, String, String)> = {
                        let now = now_ms();
                        let mut g = mgr.annotations.lock().unwrap();
                        g.retain(|a| a.expires_at_ms.map(|e| e > now).unwrap_or(true));
                        g.iter()
                            .filter(|a| !a.anchor_element.is_empty())
                            .map(|a| (a.id, a.anchor_element.clone(), a.anchor_window.clone()))
                            .collect()
                    };
                    if targets.is_empty() {
                        mgr.anchor_thread_active.store(false, Ordering::SeqCst);
                        break;
                    }
                    let mut changed = false;
                    for (id, el, win) in targets {
                        let win_opt = if win.is_empty() { None } else { Some(win.as_str()) };
                        if let Some(r) = crate::hands::find_element_rect_norm1000(&el, win_opt) {
                            let mut g = mgr.annotations.lock().unwrap();
                            if let Some(item) = g.iter_mut().find(|a| a.id == id) {
                                if (item.x - r[0]).abs() > 1.5 || (item.y - r[1]).abs() > 1.5 {
                                    item.x = r[0];
                                    item.y = r[1];
                                    item.w = r[2];
                                    item.h = r[3];
                                    changed = true;
                                }
                            }
                        }
                    }
                    if changed {
                        mgr.emit_state(&app_c);
                    }
                }
            });
        }

        Ok(format!(
            "Drew {} item{} on screen overlay (click-through).",
            count,
            if count == 1 { "" } else { "s" }
        ))
    }

    pub async fn start_or_update_face_tracking(
        self: &Arc<Self>,
        app: &AppHandle,
        names: Option<Vec<String>>,
        subtitles: Option<Vec<String>>,
        rename: Option<HashMap<String, String>>,
        show_boxes: Option<bool>,
    ) -> Result<String, String> {
        ensure_yunet_model().await?;

        {
            let mut tr = self.tracker.lock().unwrap();
            if let Some(sb) = show_boxes {
                tr.show_boxes = sb;
            }
            if let Some(ns) = names {
                tr.set_names_left_to_right(ns, subtitles.unwrap_or_default());
            }
            if let Some(rmap) = rename {
                for (sel, new_name) in rmap {
                    tr.rename_target(&sel, new_name, None);
                }
            }
        }

        show_overlay_window(app);
        self.show_hud_window(app);

        // If already tracking, just emit updated names immediately
        if self.tracking_active.load(Ordering::SeqCst) {
            self.emit_state(app);
            let faces = self.tracker.lock().unwrap().snapshot();
            return Ok(format_face_summary(&faces));
        }

        // Run one immediate detection pass so we can report detected people right away
        let initial_faces = tokio::task::spawn_blocking({
            let tracker_c = self.tracker.clone();
            let mgr_c = self.clone();
            move || -> Result<Vec<TrackedFaceOverlay>, String> {
                let mut det = YuNetDetector::load()?;
                let frame = capture_primary_screen()?;
                mgr_c.cache_luma_grid(&frame);
                let raw = det.detect(&frame, 0.62)?;
                let mut tr = tracker_c.lock().unwrap();
                let _ = tr.update(&raw);
                tr.update_bg_tones(&frame);
                Ok(tr.snapshot())
            }
        })
        .await
        .map_err(|e| format!("Face detection task error: {}", e))??;

        self.tracking_active.store(true, Ordering::SeqCst);
        self.emit_state(app);

        // Spawn continuous ~12 FPS local face-tracking thread
        let mgr = self.clone();
        let app_c = app.clone();
        std::thread::spawn(move || {
            let Ok(mut det) = YuNetDetector::load() else {
                mgr.tracking_active.store(false, Ordering::SeqCst);
                return;
            };
            while mgr.tracking_active.load(Ordering::SeqCst) {
                let t0 = std::time::Instant::now();
                if let Ok(frame) = capture_primary_screen() {
                    if let Ok(raw) = det.detect(&frame, 0.62) {
                        {
                            let mut tr = mgr.tracker.lock().unwrap();
                            let _ = tr.update(&raw);
                            tr.update_bg_tones(&frame);
                        }
                        mgr.emit_state(&app_c);
                    }
                }
                let elapsed = t0.elapsed();
                if elapsed < Duration::from_millis(80) {
                    std::thread::sleep(Duration::from_millis(80) - elapsed);
                }
            }
        });

        Ok(format_face_summary(&initial_faces))
    }

    pub fn clear_all(&self, app: &AppHandle) {
        self.tracking_active.store(false, Ordering::SeqCst);
        self.anchor_thread_active.store(false, Ordering::SeqCst);
        self.annotations.lock().unwrap().clear();
        self.flights.lock().unwrap().clear();
        *self.aura.lock().unwrap() = None;
        self.password_shields.lock().unwrap().clear();
        self.tracker.lock().unwrap().clear();
        self.hud.lock().unwrap().step_text.clear();
        self.emit_state(app);
        if let Some(win) = app.get_webview_window("overlay") {
            let _ = win.hide();
        }
        Self::hide_hud_window(app);
    }
}

fn format_face_summary(faces: &[TrackedFaceOverlay]) -> String {
    if faces.is_empty() {
        return "Live face tracking is active on screen, but no faces are currently visible. Floating name tags will appear automatically as soon as someone enters the frame.".to_string();
    }
    let list: Vec<String> = faces
        .iter()
        .enumerate()
        .map(|(i, f)| {
            format!(
                "#{} \"{}\" (center x={:.0}, y={:.0})",
                i + 1,
                f.name,
                f.x + f.w * 0.5,
                f.y
            )
        })
        .collect();
    format!(
        "Live face overlay active — tracking {} {} left-to-right: {}. Names will follow heads in real time.",
        faces.len(),
        if faces.len() == 1 { "person" } else { "people" },
        list.join(", ")
    )
}

fn capture_primary_screen() -> Result<image::RgbaImage, String> {
    let monitors = xcap::Monitor::all().map_err(|e| format!("Screen capture error: {}", e))?;
    let primary = monitors
        .into_iter()
        .find(|m| m.is_primary())
        .or_else(|| xcap::Monitor::all().ok().and_then(|v| v.into_iter().next()))
        .ok_or_else(|| "No monitor found.".to_string())?;
    primary
        .capture_image()
        .map_err(|e| format!("Monitor capture failed: {}", e))
}

pub fn show_overlay_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("overlay") {
        if let (Ok(Some(mon)), Ok(sf)) = (win.primary_monitor(), win.scale_factor()) {
            let mx = mon.position().x as f64 / sf;
            let my = mon.position().y as f64 / sf;
            let mw = mon.size().width as f64 / sf;
            let mh = mon.size().height as f64 / sf;
            let _ = win.set_position(LogicalPosition::new(mx, my));
            let _ = win.set_size(LogicalSize::new(mw, mh));
        }
        let _ = win.set_ignore_cursor_events(true);
        let _ = win.set_always_on_top(true);
        let _ = win.show();
    }
}

/// Converts physical pixel coordinates to `0..=1000` normalized coordinates automatically
/// whenever `force_pixels` is true or any coordinate exceeds `1000.0` (preventing off-screen clamping).
pub fn normalize_overlay_coords(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    x2: f32,
    y2: f32,
    force_pixels: bool,
    mon_w: i32,
    mon_h: i32,
) -> (f32, f32, f32, f32, f32, f32) {
    let is_px = force_pixels
        || x > 1000.0
        || y > 1000.0
        || x2 > 1000.0
        || y2 > 1000.0
        || w > 1000.0
        || h > 1000.0;
    if is_px {
        let mw = mon_w.max(1) as f32;
        let mh = mon_h.max(1) as f32;
        (
            (x * 1000.0 / mw).clamp(0.0, 1000.0),
            (y * 1000.0 / mh).clamp(0.0, 1000.0),
            (w * 1000.0 / mw).clamp(1.0, 1000.0),
            (h * 1000.0 / mh).clamp(1.0, 1000.0),
            (x2 * 1000.0 / mw).clamp(0.0, 1000.0),
            (y2 * 1000.0 / mh).clamp(0.0, 1000.0),
        )
    } else {
        (
            x.clamp(0.0, 1000.0),
            y.clamp(0.0, 1000.0),
            w.clamp(1.0, 1000.0),
            h.clamp(1.0, 1000.0),
            x2.clamp(0.0, 1000.0),
            y2.clamp(0.0, 1000.0),
        )
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
