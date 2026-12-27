//! Decide the output contract before choosing a splice or an encoder.
use super::*;
use crate::task::{CANCELLED, NO_SPACE};
use serde_json::Value;
use std::process::Command;

// The macOS tools use FFmpeg 9's perceptual tone and gamut mapping. The
// default relative-colorimetric intent clips highlights above SDR white.
#[cfg(target_os = "macos")]
pub(super) const HDR_FILTER: &str = concat!(
    "scale=out_transfer=bt709:out_primaries=bt709:out_color_matrix=bt709:",
    "out_range=tv:intent=perceptual,format=yuv420p,",
    "sidedata=mode=delete:type=MASTERING_DISPLAY_METADATA,",
    "sidedata=mode=delete:type=CONTENT_LIGHT_LEVEL,",
    "sidedata=mode=delete:type=DYNAMIC_HDR_PLUS"
);

#[cfg(not(target_os = "macos"))]
pub(super) const HDR_FILTER: &str = concat!(
    "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,",
    "tonemap=tonemap=mobius:desat=2,zscale=t=bt709:m=bt709:r=tv,format=yuv420p,",
    "sidedata=mode=delete:type=MASTERING_DISPLAY_METADATA,",
    "sidedata=mode=delete:type=CONTENT_LIGHT_LEVEL,",
    "sidedata=mode=delete:type=DYNAMIC_HDR_PLUS"
);
const DYNAMIC: &str = "检测到动态 HDR 元数据，精剪无法保证保真，请按 F4 复制原文件";
const METADATA: &str = "HDR 静态元数据缺失或变化，无法保证色彩一致";

#[derive(Clone, Default, PartialEq)]
struct Metadata {
    mastering: Option<String>,
    light: Option<String>,
}

fn rational(v: &Value, factor: u64) -> Result<u64> {
    let (n, d) = v.as_str().and_then(|s| s.split_once('/')).ok_or(METADATA)?;
    let n = n
        .parse::<u64>()
        .ok()
        .and_then(|x| x.checked_mul(factor))
        .ok_or(METADATA)?;
    let d = d.parse::<u64>().map_err(|_| METADATA)?;
    if d == 0 || n % d != 0 || n / d > u32::MAX as u64 {
        return Err(METADATA.into());
    }
    Ok(n / d)
}

fn hdr10_plus(item: &Value) -> bool {
    let kind = item["side_data_type"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    ["hdr10+", "smpte2094-40", "smpte 2094-40"]
        .iter()
        .any(|key| kind.contains(key))
}

fn dynamic(kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    [
        "dovi",
        "dolby vision",
        "hdr10+",
        "dynamic hdr",
        "smpte2094",
        "smpte 2094",
        "hdr vivid",
    ]
    .iter()
    .any(|needle| kind.contains(needle))
}

impl Metadata {
    fn read(&mut self, item: &Value) -> Result<()> {
        let kind = item["side_data_type"].as_str().unwrap_or_default();
        if dynamic(kind) {
            return Err(DYNAMIC.into());
        }
        let (slot, value) = match kind {
            "Mastering display metadata" => {
                let pair = |key: &str| -> Result<String> {
                    Ok(format!(
                        "({},{})",
                        rational(&item[format!("{key}_x")], 50000)?,
                        rational(&item[format!("{key}_y")], 50000)?
                    ))
                };
                (
                    &mut self.mastering,
                    format!(
                        "G{}B{}R{}WP{}L({},{})",
                        pair("green")?,
                        pair("blue")?,
                        pair("red")?,
                        pair("white_point")?,
                        rational(&item["max_luminance"], 10000)?,
                        rational(&item["min_luminance"], 10000)?
                    ),
                )
            }
            "Content light level metadata" => {
                let content = item["max_content"].as_u64().ok_or(METADATA)?;
                let average = item["max_average"].as_u64().ok_or(METADATA)?;
                if content > 65535 || average > 65535 {
                    return Err(METADATA.into());
                }
                (&mut self.light, format!("{content},{average}"))
            }
            _ => return Ok(()),
        };
        if slot.as_ref().is_some_and(|old| old != &value) {
            return Err(METADATA.into());
        }
        *slot = Some(value);
        Ok(())
    }

    // Only decode the requested region. Short overlapping windows bound the
    // ffprobe reply even when the stream repeats mastering SEI on every frame.
    fn scan(
        path: &Path,
        video: i32,
        range: Range,
        allow_mapping: bool,
        compatible_base: bool,
        cx: &Context,
    ) -> Result<(Self, bool)> {
        let mut mapping = false;
        let mut result = Self::default();
        let mut a = range.start;
        let mut observed = false;
        while a < range.end {
            let end = (a + 20 * SECOND).min(range.end);
            let interval = format!("{}%{}", seconds(a.max(0)), seconds(end + SECOND));
            let data: Value = probe(
                path,
                &[
                    #[cfg(target_os = "macos")]
                    "-threads",
                    #[cfg(target_os = "macos")]
                    "4",
                    "-select_streams",
                    &video.to_string(),
                    "-read_intervals",
                    &interval,
                    "-show_frames",
                    "-show_entries",
                    "frame=pts_time:frame_side_data",
                ],
                cx,
            )?;
            let frames = data["frames"].as_array().ok_or(METADATA)?;
            for frame in frames {
                let time = micros(frame["pts_time"].as_str().ok_or(METADATA)?)?;
                if time < a || time >= end {
                    continue;
                }
                observed = true;
                if let Some(items) = frame["side_data_list"].as_array() {
                    for item in items {
                        if let Err(e) = result.read(item) {
                            if !allow_mapping
                                || (e == DYNAMIC && !compatible_base && !hdr10_plus(item))
                            {
                                return Err(e);
                            }
                            mapping = true;
                        }
                    }
                }
            }
            a = end;
        }
        if !observed {
            return Err("选区没有可验证色彩的视频帧".into());
        }
        Ok((result, mapping))
    }
}

#[derive(Clone)]
pub(super) struct Format {
    pub hevc: bool,
    #[cfg(target_os = "macos")]
    native_frames: bool,
    output: Output,
    pub ten: bool,
    pub hdr: bool,
    pub tone_map: bool,
    color: [Option<String>; 4],
    metadata: Metadata,
}

impl Stream {
    fn color(&self) -> [Option<String>; 4] {
        [
            self.color_primaries.clone(),
            self.color_transfer.clone(),
            self.color_space.clone(),
            self.color_range.clone(),
        ]
    }
}

impl Format {
    pub fn choose(job: &Job, media: &Media, range: Range, cx: &Context) -> Result<Self> {
        let input = &media.video;
        let hevc = input.codec_name.as_deref() == Some("hevc");
        let ten = input
            .pix_fmt
            .as_deref()
            .is_some_and(|p| p.ends_with("10le"));
        let hdr = matches!(
            input.color_transfer.as_deref(),
            Some("smpte2084" | "arib-std-b67")
        );
        let dv_tag = matches!(
            input.codec_tag_string.as_deref(),
            Some("dvhe" | "dvh1" | "dva1" | "dvav")
        );
        let dv = input
            .side_data_list
            .iter()
            .find(|item| item.get("dv_profile").is_some());
        // Only Dolby Vision profiles with an explicitly compatible PQ/HLG
        // base layer can be decoded independently of the enhancement layer.
        let compatible_base = dv.is_some_and(|d| {
            d["bl_present_flag"] == 1
                && matches!(
                    (
                        d["dv_profile"].as_u64(),
                        d["dv_bl_signal_compatibility_id"].as_u64(),
                        input.color_transfer.as_deref()
                    ),
                    (Some(7 | 8), Some(1 | 6), Some("smpte2084"))
                        | (Some(8), Some(4), Some("arib-std-b67"))
                )
        });
        if (dv_tag || dv.is_some()) && !(job.automatic && compatible_base) {
            return Err(DYNAMIC.into());
        }
        let mut map_required = compatible_base;
        for item in &input.side_data_list {
            if let Err(e) = Metadata::default().read(item) {
                if !job.automatic || !hdr || (e == DYNAMIC && !compatible_base && !hdr10_plus(item))
                {
                    return Err(e);
                }
                map_required = true;
            }
        }
        if hdr
            && !(input.pix_fmt.as_deref() == Some("yuv420p10le")
                && input.color_primaries.as_deref() == Some("bt2020")
                && input.color_space.as_deref() == Some("bt2020nc")
                && matches!(input.color_range.as_deref(), Some("pc" | "tv")))
        {
            return Err(
                "HDR 需要 4:2:0 10 位、BT.2020 和明确范围，无法推断 SDR 映射，请按 F4 复制原文件"
                    .into(),
            );
        }
        if !media.can_encode && !hdr {
            return Err(
                "无法确认 SDR / HDR 或像素格式，10 位视频需标明传递函数，可按 F4 复制原文件".into(),
            );
        }
        let (metadata, mapping) = if hevc || ten {
            Metadata::scan(
                &job.source,
                input.index,
                Range {
                    start: range.start + media.origin,
                    end: range.end + media.origin,
                },
                job.automatic && hdr,
                compatible_base,
                cx,
            )?
        } else {
            (Metadata::default(), false)
        };
        if !hdr && metadata != Metadata::default() {
            return Err(METADATA.into());
        }
        let tone_map = hdr
            && (job.compatible_sdr
                || map_required
                || mapping
                || (job.automatic && job.output == Output::Webm));
        if hdr && !tone_map && job.output == Output::Webm {
            return Err("WebM 转码无法验证 HDR 元数据，请选择 MP4、MKV 或兼容 SDR".into());
        }
        let color = if tone_map {
            ["bt709", "bt709", "bt709", "tv"].map(|s| Some(s.into()))
        } else {
            input.color()
        };
        Ok(Self {
            output: job.output,
            #[cfg(target_os = "macos")]
            native_frames: !tone_map
                && matches!(input.codec_name.as_deref(), Some("h264" | "hevc"))
                && matches!(input.pix_fmt.as_deref(), Some("yuv420p" | "yuv420p10le"))
                && !(ten && job.compatible_sdr),
            hevc: (hevc || ten) && !tone_map && !job.compatible_sdr && job.output != Output::Webm,
            ten: ten && !tone_map && !job.compatible_sdr,
            hdr: hdr && !tone_map,
            tone_map,
            color,
            metadata: if tone_map {
                Metadata::default()
            } else {
                metadata
            },
        })
    }

    pub fn label(&self) -> &'static str {
        if self.tone_map {
            "HDR → BT.709"
        } else if self.hdr && self.color[1].as_deref() == Some("smpte2084") {
            "PQ 10 位"
        } else if self.hdr {
            "HLG 10 位"
        } else if self.ten {
            "SDR 10 位"
        } else {
            "SDR"
        }
    }

    fn software(&self) -> &'static str {
        if self.output == Output::Webm {
            "libvpx-vp9"
        } else if self.hevc {
            "libx265"
        } else {
            "libx264"
        }
    }

    // Keep native frames on the VideoToolbox path when neither a filter
    // nor a bit-depth conversion requires CPU-accessible pixel data.
    #[cfg(target_os = "macos")]
    pub(super) fn input(&self, ff: &mut Command, encoder: &str) {
        if self.native_frames && encoder.ends_with("_videotoolbox") {
            ff.args([
                "-hwaccel",
                "videotoolbox",
                "-hwaccel_output_format",
                "videotoolbox_vld",
            ]);
        }
    }

    pub fn args(&self, ff: &mut Command, encoder: &str, full: bool) {
        ff.args(["-c:v", encoder]);
        if self.tone_map {
            ff.args(["-vf", HDR_FILTER]);
        }
        if self.output == Output::Mp4 && self.color.iter().any(Option::is_some) {
            // AVC may omit default limited range in the bitstream. Keep the
            // explicit source range in MP4's colr box as well.
            ff.args(["-movflags", "+write_colr"]);
        }
        if full && self.output != Output::Webm {
            ff.args(["-bf", "0"]);
        }
        let pixel = if !self.ten {
            "yuv420p"
        } else if encoder.starts_with("lib") {
            "yuv420p10le"
        } else {
            "p010le"
        };
        #[cfg(target_os = "macos")]
        let pixel = if self.native_frames && encoder.ends_with("_videotoolbox") {
            "videotoolbox_vld"
        } else {
            pixel
        };
        ff.args(["-pix_fmt", pixel]);
        for (key, value) in [
            "-color_primaries",
            "-color_trc",
            "-colorspace",
            "-color_range",
        ]
        .iter()
        .zip(&self.color)
        {
            if let Some(value) = value {
                ff.arg(key).arg(value);
            }
        }
        match encoder {
            "libvpx-vp9" => {
                ff.args([
                    "-b:v",
                    "0",
                    "-crf",
                    "20",
                    "-row-mt",
                    "1",
                    "-cpu-used",
                    "2",
                    "-threads:v",
                    "4",
                    "-lag-in-frames",
                    "0",
                ]);
            }
            "libx264" => {
                ff.args(["-preset", "medium", "-crf", "16", "-threads:v", "4"]);
            }
            "libx265" => {
                let mut params = String::from("log-level=error:pools=4:open-gop=0");
                if let Some(master) = &self.metadata.mastering {
                    params.push_str(&format!(":master-display={master}"));
                }
                if let Some(light) = &self.metadata.light {
                    params.push_str(&format!(":max-cll={light}"));
                }
                ff.args(["-preset", "medium", "-crf", "16", "-x265-params", &params]);
            }
            #[cfg(target_os = "macos")]
            "h264_videotoolbox" | "hevc_videotoolbox" => {
                // A software VT fallback would misreport the actual encoder.
                ff.args([
                    "-allow_sw",
                    "0",
                    "-q:v",
                    if self.hevc { "70" } else { "72" },
                ]);
                if self.ten {
                    ff.args(["-profile:v", "main10"]);
                }
                if self.hevc && self.output == Output::Mp4 {
                    ff.args(["-tag:v", "hvc1"]);
                }
            }
            n if n.ends_with("nvenc") => {
                ff.args(["-preset", "p4", "-cq", "18", "-b:v", "0"]);
            }
            n if n.ends_with("qsv") => {
                ff.args(["-global_quality", "18"]);
            }
            _ => {
                ff.args(["-rc", "cqp", "-qp_i", "18", "-qp_p", "18"]);
            }
        }
    }

    pub fn verify(&self, v: &Stream, path: &Path, cx: &Context) -> Result<()> {
        let codec = if self.output == Output::Webm {
            "vp9"
        } else if self.hevc {
            "hevc"
        } else {
            "h264"
        };
        let pixel = if self.ten { "yuv420p10le" } else { "yuv420p" };
        if v.codec_name.as_deref() != Some(codec)
            || !(v.pix_fmt.as_deref() == Some(pixel)
                || (!self.ten && v.pix_fmt.as_deref() == Some("yuvj420p")))
            || self.color.iter().zip(v.color()).any(|(src, dst)| {
                src.is_some() && *src != dst && !(src.as_deref() == Some("tv") && dst.is_none())
            })
        {
            return Err("输出编码、位深或色彩标签与目标不一致".into());
        }
        if self.hdr || self.tone_map {
            let data: Value = probe(
                path,
                &[
                    "-select_streams",
                    "V:0",
                    "-read_intervals",
                    "%+#4",
                    "-show_frames",
                    "-show_entries",
                    "frame=pts_time:frame_side_data",
                ],
                cx,
            )?;
            let mut actual = Metadata::default();
            let frames = data["frames"]
                .as_array()
                .filter(|f| !f.is_empty())
                .ok_or(METADATA)?;
            for f in frames {
                if let Some(items) = f["side_data_list"].as_array() {
                    for item in items {
                        actual.read(item)?;
                    }
                }
            }
            if self.metadata != actual {
                return Err(METADATA.into());
            }
        }
        Ok(())
    }

    // Probe the actual source format and dimensions, including the tone mapping
    // filter. Merely listing an encoder doesn't prove its driver supports this job.
    fn hardware(&self, job: &Job, video: i32, path: &Path, cx: &Context) -> Result<Option<String>> {
        if self.ten && !self.hevc {
            return Ok(None);
        }
        let codec = if self.hevc { "hevc" } else { "h264" };
        #[cfg(target_os = "macos")]
        let candidates = ["videotoolbox"];
        #[cfg(not(target_os = "macos"))]
        let candidates = ["nvenc", "qsv", "amf"];
        for suffix in candidates {
            let encoder = format!("{codec}_{suffix}");
            let mut ff = tool("ffmpeg");
            #[cfg(target_os = "macos")]
            self.input(&mut ff, &encoder);
            ff.args(["-nostdin", "-xerror", "-ss", &seconds(job.at), "-i"])
                .arg(&job.source)
                .args(["-map", &format!("0:{video}"), "-frames:v", "4"]);
            self.args(&mut ff, &encoder, true);
            let result = run(
                ff.args(["-f", self.output.muxer(), "-y"]).arg(path),
                "硬件试编码失败",
                None,
                cx,
            )
            .and_then(|_| inspect(path, cx))
            .and_then(|m| self.verify(&m.video, path, cx))
            .and_then(|_| {
                run(
                    tool("ffmpeg")
                        .args(["-xerror", "-i"])
                        .arg(path)
                        .args(["-f", "null", "-"]),
                    "硬件试编码解码失败",
                    None,
                    cx,
                )
            });
            match result {
                Ok(_) => return Ok(Some(encoder)),
                Err(e) => retryable(job, e, cx)?,
            }
        }
        Ok(None)
    }
}

pub(super) fn retryable(job: &Job, error: String, cx: &Context) -> Result<()> {
    cx.check()?;
    if [
        CANCELLED,
        NO_SPACE,
        "目标目录不可写",
        "读写失败",
        "媒体处理超时",
        "无法启动",
    ]
    .iter()
    .any(|s| error.starts_with(s))
    {
        return Err(error);
    }
    job.verified()?;
    Ok(())
}

impl Export {
    pub(super) fn precise(
        &self,
        job: &Job,
        path: &Path,
        format: &Format,
        cx: &Context,
    ) -> Result<PathBuf> {
        let mut reason = String::new();
        let mut splice_failed = false;
        if job.smart
            && !self.media.multi_video
            && self.media.iso
            && job.output == Output::Mp4
            && job.mode != Mode::Short
        {
            match self.splice_plan(job, format, cx) {
                Ok(plan) => {
                    let copied = plan.copied();
                    let encoded = self.frame_pts.len() - copied;
                    let method = if encoded == 0 {
                        "视频直拷"
                    } else {
                        "智能剪辑 · libx264"
                    };
                    (cx.report)(Stage::Method(format!(
                        "{method} · {} · 复制 {copied} 帧，重编码 {encoded} 帧",
                        format.label()
                    )));
                    match self
                        .splice(job, path, &plan, cx)
                        .and_then(|_| self.verify(job, path, self.request, cx))
                    {
                        Ok(file) => return Ok(file),
                        Err(e) => {
                            reason = format!(
                                "接缝校验未通过，{}。",
                                e.split(" · ")
                                    .next()
                                    .unwrap_or_default()
                                    .trim_end_matches('。')
                            );
                            retryable(job, e, cx)?;
                            splice_failed = true;
                        }
                    }
                }
                Err(e) => {
                    retryable(job, e.clone(), cx)?;
                    reason.push_str(&e);
                }
            }
        }
        if job.hardware && !splice_failed && job.output != Output::Webm {
            (cx.report)(Stage::Method(format!(
                "{} · 检测硬件编码器",
                format.label()
            )));
            if let Some(encoder) = format.hardware(job, self.media.video.index, path, cx)? {
                match self.encode_all(job, path, format, &encoder, &reason, cx) {
                    Ok(file) => return Ok(file),
                    Err(e) => {
                        retryable(job, e, cx)?;
                        reason.push_str(&format!(" {encoder} 输出未通过检查，改用软件。"));
                    }
                }
            } else {
                reason.push_str(" 硬件试编码未通过，使用软件。");
            }
        }
        self.encode_all(job, path, format, format.software(), &reason, cx)
    }

    fn encode_all(
        &self,
        job: &Job,
        path: &Path,
        format: &Format,
        encoder: &str,
        reason: &str,
        cx: &Context,
    ) -> Result<PathBuf> {
        let action = if matches!(job.mode, Mode::Precise(_)) {
            "全段精剪"
        } else {
            "片段转码"
        };
        let method = format!(
            "{action} · {encoder} · {} · 复制 0 帧，重编码 {} 帧",
            format.label(),
            self.frame_pts.len()
        );
        let reason = reason.trim();
        (cx.report)(Stage::Method(if reason.is_empty() {
            method
        } else {
            format!("{method}\n{reason}")
        }));
        (cx.report)(Stage::Writing(0));
        self.render(job, path, self.request, Some((format, encoder)), cx)?;
        self.verify(job, path, self.request, cx)
    }
}
