//! Stream-based local clip planning. All ranges are half-open µs.
mod encode;
mod recovery;
mod smart;

pub use crate::task::Job;
use crate::{
    task::{Choice, Context, Mode, Output, Range, Result, Stage, SECOND},
    tools::{probe, run, tool},
};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Deserialize)]
struct Stream {
    index: i32,
    #[serde(default)]
    disposition: serde_json::Value,
    #[serde(default)]
    tags: serde_json::Value,
    channels: Option<u32>,
    sample_rate: Option<String>,
    profile: Option<String>,
    codec_tag_string: Option<String>,
    level: Option<i32>,
    width: Option<u32>,
    height: Option<u32>,
    has_b_frames: Option<u32>,
    time_base: Option<String>,
    sample_aspect_ratio: Option<String>,
    color_range: Option<String>,
    color_primaries: Option<String>,
    color_space: Option<String>,
    #[serde(default)]
    side_data_list: Vec<serde_json::Value>,
    codec_type: String,
    codec_name: Option<String>,
    duration: Option<String>,
    start_time: Option<String>,
    color_transfer: Option<String>,
    pix_fmt: Option<String>,
}

#[derive(Deserialize)]
struct Streams {
    streams: Vec<Stream>,
    format: Container,
}

#[derive(Deserialize)]
struct Container {
    format_name: String,
    duration: Option<String>,
    start_time: Option<String>,
}

#[derive(Clone)]
struct Media {
    video: Stream,
    origin: i64,
    duration: i64,
    start: i64,
    iso: bool,
    program_stream: bool,
    transport_stream: bool,
    sound: Option<Stream>,
    alternates: Vec<Stream>,
    multi_video: bool,
    audio_duration: Option<i64>,
    can_encode: bool,
}

#[derive(Deserialize, Debug)]
struct Packet {
    pts_time: String,
    flags: String,
    size: String,
}

#[derive(Deserialize)]
struct Packets {
    packets: Vec<Packet>,
}

#[derive(Clone)]
struct Selection {
    range: Range,
    packets: Vec<(i64, u64)>,
}

pub(crate) enum Plan {
    Choose(Choice),
    Write(Box<Export>),
}

#[derive(Clone)]
pub(crate) struct Export {
    media: Media,
    format: Option<encode::Format>,
    selected: Option<Selection>,
    frame_pts: Vec<i64>,
    request: Range,
    copy_audio: bool,
    repair: bool,
    stereo: bool,
    decoded: Option<PathBuf>,
}

fn micros(text: &str) -> Result<i64> {
    let t = text.parse::<f64>().map_err(|_| "无法识别视频时间戳")?;
    if !t.is_finite() || t.abs() > 1e9 {
        return Err("视频时间戳超出有效范围".into());
    }
    Ok((t * SECOND as f64).round() as i64)
}

fn seconds(us: i64) -> String {
    format!(
        "{}{}.{:06}",
        if us < 0 { "-" } else { "" },
        us.abs() / SECOND,
        us.abs() % SECOND
    )
}

pub fn stamp(us: i64) -> String {
    let ms = (us + 500) / 1000;
    format!(
        "{:02}-{:02}-{:02}.{:03}",
        ms / 3600000,
        ms / 60000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

fn inspect(path: &Path, cx: &Context) -> Result<Media> {
    inspect_tracks(path, None, cx)
}

// Matroska often stores an end timestamp in a per-stream tag instead of duration.
fn track_end(stream: &Stream) -> Option<i64> {
    let mut hms = stream.tags["DURATION"].as_str()?.split(':');
    let h = hms.next()?.parse::<u32>().ok()? as i64;
    let m = hms.next()?.parse::<u32>().ok()? as i64;
    Some((h * 3600 + m * 60) * SECOND + micros(hms.next()?).ok()?)
}

fn inspect_tracks(path: &Path, job: Option<&Job>, cx: &Context) -> Result<Media> {
    let meta: Streams = probe(
        path,
        &[
            "-show_entries",
            "format=format_name,duration,start_time:stream=index,channels,sample_rate,codec_type,codec_name,duration,start_time,color_transfer,pix_fmt,profile,level,width,height,has_b_frames,time_base,color_range,color_space,color_primaries,sample_aspect_ratio,codec_tag_string:stream_disposition=attached_pic,default:stream_tags=DURATION,language:stream_side_data",
        ],
        cx,
    )?;
    let origin = micros(meta.format.start_time.as_deref().unwrap_or("0"))?;
    let automatic = job.is_some_and(|j| j.automatic);
    let selected = job.and_then(|j| j.video);
    let mut videos: Vec<_> = meta
        .streams
        .iter()
        .filter(|s| s.codec_type == "video" && s.disposition["attached_pic"] != 1)
        .collect();
    let multi_video = videos.len() > 1;
    if multi_video && job.is_none() {
        return Err("导出包含多条视频轨".into());
    }
    videos.sort_by_key(|s| (Some(s.index) != selected, s.disposition["default"] != 1));
    let video = *videos.first().ok_or("未找到可剪辑的视频轨")?;
    let track = job.and_then(|j| j.track);
    let mut audio: Vec<_> = meta
        .streams
        .iter()
        .filter(|s| s.codec_type == "audio")
        .collect();
    let sound = if automatic {
        audio.sort_by_key(|s| {
            let language = s.tags["language"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_lowercase();
            (
                Some(s.index) != track,
                s.disposition["default"] != 1,
                !matches!(
                    language.split('-').next(),
                    Some("zh" | "zho" | "chi" | "cmn" | "yue")
                ),
            )
        });
        audio.first().copied()
    } else if let Some(index) = track {
        if index == -1 && audio.is_empty() {
            None
        } else {
            Some(
                *audio
                    .iter()
                    .find(|s| s.index == index)
                    .ok_or("所选音轨不可用，请重新选择")?,
            )
        }
    } else {
        if audio.len() > 1 || meta.streams.iter().any(|s| s.codec_type == "subtitle") {
            return Err(
                "检测到多音轨或内嵌字幕，请重新提交并确认保留的音轨，或按 F4 复制原文件".into(),
            );
        }
        audio.first().copied()
    };
    let alternates = audio.into_iter().skip(1).take(2).cloned().collect();
    let start = video
        .start_time
        .as_deref()
        .map(micros)
        .transpose()?
        .unwrap_or(origin);
    let duration = video
        .duration
        .as_deref()
        .and_then(|t| micros(t).ok())
        .filter(|&t| t > 0)
        .or_else(|| track_end(video).map(|end| end - start))
        .or_else(|| {
            meta.format
                .duration
                .as_deref()
                .and_then(|t| micros(t).ok())
                .map(|d| d - (start - origin))
        })
        .ok_or("无法读取视频时长，请检查文件索引或按 F4 复制原文件")?;
    if duration <= 0 {
        return Err("视频时长无效".into());
    }
    let transfer = video.color_transfer.as_deref();
    let can_encode = match video.pix_fmt.as_deref() {
        Some(
            "yuv420p" | "yuvj420p" | "yuv422p" | "yuv444p" | "yuvj422p" | "yuvj444p" | "yuv411p"
            | "yuv410p" | "gray" | "nv12" | "bgr24" | "rgb24" | "gbrp" | "bgr0" | "bgra" | "rgb0"
            | "uyvy422" | "yuyv422",
        ) => !matches!(transfer, Some("smpte2084" | "arib-std-b67" | "smpte428")),
        // Never guess the transfer function for an untagged 10-bit source.
        Some("yuv420p10le" | "yuv422p10le" | "yuv444p10le") => {
            matches!(
                transfer,
                Some("bt709" | "smpte170m" | "bt2020-10" | "iec61966-2-1")
            )
        }
        _ => false,
    };
    Ok(Media {
        video: video.clone(),
        origin,
        duration,
        start: start - origin,
        iso: meta.format.format_name.split(',').any(|f| f == "mp4"),
        program_stream: meta.format.format_name == "mpeg",
        transport_stream: meta.format.format_name == "mpegts",
        sound: sound.cloned(),
        alternates,
        multi_video,
        audio_duration: sound
            .and_then(|s| s.duration.as_deref())
            .and_then(|t| micros(t).ok())
            .or_else(|| sound.and_then(track_end)),
        can_encode,
    })
}

fn packets(path: &Path, video: i32, from: i64, until: i64, cx: &Context) -> Result<Vec<Packet>> {
    let range = format!(
        "{}%{}",
        if from <= 0 {
            String::new()
        } else {
            seconds(from)
        },
        seconds(until)
    );
    let data: Packets = probe(
        path,
        &[
            "-select_streams",
            &video.to_string(),
            "-read_intervals",
            &range,
            "-show_entries",
            "packet=pts_time,flags,size",
        ],
        cx,
    )?;
    Ok(data.packets)
}

// Decode order matters for B frames. A truncated probe is never evidence of EOF.
fn select(
    input: Vec<Packet>,
    request: Range,
    duration: i64,
    reached_tail: bool,
    origin: i64,
) -> Result<Option<Selection>> {
    let mut keys = Vec::new();
    let mut frames = Vec::new();
    for (index, p) in input.into_iter().enumerate() {
        let t = micros(&p.pts_time)? - origin;
        if p.flags.contains('K') && !p.flags.contains('D') {
            keys.push((index, t));
        }
        frames.push((t, p.size.parse::<u64>().map_err(|_| "视频包大小异常")?));
    }
    let &(first, start) = keys
        .iter()
        .rev()
        .find(|(_, t)| *t <= request.start)
        .ok_or("未找到可独立解码的起点")?;
    let (stop, end) = match keys
        .into_iter()
        .find(|(i, t)| *i > first && *t >= request.end)
    {
        Some(key) => key,
        None if reached_tail => (frames.len(), duration),
        None => return Ok(None),
    };
    if start < 0 || start >= end || end > duration + 2_000 {
        return Err("视频关键帧时间异常".into());
    }
    let selected = frames.get(first..stop).ok_or("视频关键帧顺序异常")?;
    if selected.is_empty()
        || selected.iter().any(|(t, _)| *t < start || *t >= end)
        || frames[stop..].iter().any(|(t, _)| *t < end)
    {
        return Err("关键帧有跨段依赖，无法直接复制".into());
    }
    Ok(Some(Selection {
        range: Range { start, end },
        packets: selected.to_vec(),
    }))
}

fn aligned(job: &Job, media: &Media, mut request: Range, cx: &Context) -> Result<Selection> {
    let duration = media.start + media.duration;
    request.start = request.start.max(media.start);
    // Seek close to A. Expand only when the short probe did not reach a safe B.
    for extra in [9, 60] {
        let from = if request.start < 2 * SECOND {
            0
        } else {
            request.start + media.origin - SECOND
        };
        let until = request.end + extra * SECOND;
        let tail = until >= duration;
        let data = packets(
            &job.source,
            media.video.index,
            from,
            media.origin + if tail { duration + SECOND } else { until },
            cx,
        )?;
        if let Some(selection) = select(data, request, duration, tail, media.origin)? {
            if request.start - selection.range.start > 60 * SECOND {
                return Err("起点前 60 秒内未找到可用关键帧".into());
            }
            return Ok(selection);
        }
    }
    Err("终点后 60 秒内未找到可用关键帧".into())
}

// Keep probes local even for multi-hour inputs. Overlap windows for decoder
// reordering and retain only the PTS in each disjoint presentation interval.
fn timeline(
    path: &Path,
    range: Range,
    origin: i64,
    decoded: bool,
    video: i32,
    cx: &Context,
) -> Result<Vec<i64>> {
    let mut result = Vec::new();
    let mut a = range.start;
    while a < range.end {
        let b = (a + 300 * SECOND).min(range.end);
        let interval = format!(
            "{}%{}",
            if a < 10 * SECOND {
                String::new()
            } else {
                seconds((origin + a - 5 * SECOND).max(0))
            },
            seconds(origin + b + SECOND)
        );
        let bytes = run(
            tool("ffprobe")
                .args([
                    "-of",
                    if decoded { "default=nw=1" } else { "csv=p=0" },
                    "-select_streams",
                    &video.to_string(),
                    "-read_intervals",
                    &interval,
                    "-show_entries",
                    if decoded {
                        "frame=best_effort_timestamp_time,duration_time"
                    } else {
                        "packet=pts_time,flags"
                    },
                ])
                .arg(path),
            "无法读取视频帧时间",
            None,
            cx,
        )?;
        let text = std::str::from_utf8(&bytes).map_err(|_| "无法识别视频时间戳")?;
        let mut next_pts = None;
        let mut last_pts = None;
        let mut inferred = false;
        for line in text.lines().filter(|l| !l.is_empty()) {
            let (time, flags) = if decoded {
                if let Some(length) = line.strip_prefix("duration_time=") {
                    next_pts = last_pts
                        .zip(micros(length).ok().filter(|&d| d > 0))
                        .map(|(t, d)| t + d);
                    continue;
                }
                let Some(time) = line.strip_prefix("best_effort_timestamp_time=") else {
                    continue;
                };
                // Some MPEG-PS decoders have no following packet to timestamp
                // the last frame. Accept one such frame only at the very end.
                if inferred {
                    return Err("视频中途缺少时间戳，无法核实剪辑区间".into());
                }
                (time, "")
            } else {
                line.split_once(',').ok_or("视频帧信息不完整")?
            };
            let pts = if decoded && time == "N/A" {
                inferred = true;
                next_pts.ok_or("无法核实末帧时间戳")?
            } else {
                micros(time)? - origin
            };
            last_pts = Some(pts);
            next_pts = None;
            if !flags.contains('D') && (a..b).contains(&pts) {
                result.push(pts);
            }
        }
        a = b;
    }
    result.sort_unstable();
    Ok(result)
}

pub(crate) fn plan(job: &Job, cx: &Context) -> Result<Plan> {
    let media = inspect_tracks(&job.source, Some(job), cx)?;
    let mut video_end = media.duration + media.start;
    let precise = matches!(job.mode, Mode::Precise(_));
    if media.program_stream
        && match job.mode {
            Mode::Precise(r) => r.end >= video_end - 100_000,
            _ => job.at + 3 * SECOND >= video_end,
        }
    {
        let tail = timeline(
            &job.source,
            Range {
                start: (video_end - 5 * SECOND).max(0),
                end: video_end + 2 * SECOND,
            },
            media.origin,
            true,
            media.video.index,
            cx,
        )?;
        if let [.., prev, last] = tail.as_slice() {
            if last > prev && last - prev < SECOND {
                video_end = last + (last - prev);
            }
        }
    }
    if job.at < 0 || (!precise && job.at > video_end + 100_000) {
        return Err("播放位置已失效，请重新定位".into());
    }
    let request = if let Mode::Precise(mut r) = job.mode {
        if r.start != job.at || r.end <= r.start {
            return Err("选区无效，请重新标记 A 和 B".into());
        }
        // Some VFR tracks report a decode duration shorter than the final
        // presentation timestamp. Only an actual tail probe may extend it.
        if r.end > video_end {
            let tail = timeline(
                &job.source,
                Range {
                    start: (video_end - 5 * SECOND).max(0),
                    end: video_end + 2 * SECOND,
                },
                media.origin,
                !media.iso,
                media.video.index,
                cx,
            )?;
            let mut end = video_end;
            if let [.., prev, last] = tail.as_slice() {
                if *last >= end {
                    end = last + (last - prev);
                }
            }
            if r.start >= end || r.end > end + 100_000 {
                return Err("选区超出视频范围，请重新标记 A 和 B".into());
            }
            // The container may include a short trailing AAC packet.
            r.end = r.end.min(end);
        }
        r
    } else {
        Range {
            start: (job.at - 2 * SECOND).max(0),
            end: (job.at + 3 * SECOND).min(video_end),
        }
    };
    let can_copy = match job.output {
        Output::Mp4 => matches!(media.video.codec_name.as_deref(), Some("h264" | "hevc")),
        Output::Mkv => matches!(
            media.video.codec_name.as_deref(),
            Some("h264" | "hevc" | "vp8" | "vp9" | "av1")
        ),
        Output::Webm => matches!(
            media.video.codec_name.as_deref(),
            Some("vp8" | "vp9" | "av1")
        ),
    };
    // Full-GOP copy also preserves tagged HDR bitstreams on exact boundaries.
    // For SDR ISO BMFF prefer the stricter splice checks in Smart Cut.
    let smart_iso = media.iso && job.output == Output::Mp4;
    if can_copy
        && job.mode != Mode::Short
        && (!precise
            || (job.smart
                && request.length() <= 300 * SECOND
                && ((!smart_iso && media.can_encode) || (job.automatic && !media.can_encode))))
        && !(job.compatible_sdr
            && (media.video.codec_name.as_deref() != Some("h264")
                || !media.can_encode
                || media.video.pix_fmt.as_deref() != Some("yuv420p")))
    {
        let aligned = aligned(job, &media, request, cx);
        cx.check()?;
        match aligned {
            Ok(s)
                if job.mode == Mode::Quick && s.range.length() > request.length() + 5 * SECOND =>
            {
                if job.automatic {
                    return Ok(Plan::Write(Box::new(encode_plan(job, media, request, cx)?)));
                }
                return Ok(Plan::Choose(Choice {
                    request,
                    aligned: Some(s.range),
                    can_encode: media.can_encode
                        || (job.output != Output::Webm
                            && matches!(
                                media.video.color_transfer.as_deref(),
                                Some("smpte2084" | "arib-std-b67")
                            )
                            && encode::Format::choose(job, &media, request, cx).is_ok()),
                    reason: "关键帧间隔较长，请选择保存方式".into(),
                }));
            }
            Ok(s) if !precise || s.range == request => {
                let copy_audio = !precise
                    && media.sound.as_ref().is_some_and(|a| {
                        matches!(
                            (job.output, a.codec_name.as_deref()),
                            (Output::Mp4, Some("aac"))
                                | (
                                    Output::Mkv,
                                    Some(
                                        "aac"
                                            | "opus"
                                            | "vorbis"
                                            | "flac"
                                            | "ac3"
                                            | "mp3"
                                            | "eac3"
                                            | "pcm_s16le"
                                            | "pcm_s24le"
                                    )
                                )
                                | (Output::Webm, Some("opus" | "vorbis"))
                        )
                    });
                return Ok(Plan::Write(Box::new(Export {
                    selected: Some(s),
                    frame_pts: Vec::new(),
                    request,
                    copy_audio,
                    repair: false,
                    stereo: false,
                    decoded: None,
                    media,
                    format: None,
                })));
            }
            Err(reason) if job.mode == Mode::Extended => return Err(reason),
            _ => {}
        }
    }
    Ok(Plan::Write(Box::new(encode_plan(job, media, request, cx)?)))
}

fn encode_plan(job: &Job, media: Media, request: Range, cx: &Context) -> Result<Export> {
    let read = |decoded| {
        timeline(
            &job.source,
            request,
            media.origin,
            decoded,
            media.video.index,
            cx,
        )
    };
    let frame_pts = match read(!media.iso) {
        Err(e) if job.automatic && media.iso => {
            encode::retryable(job, e, cx)?;
            read(true)?
        }
        result => result?,
    };
    if frame_pts.is_empty() {
        return Err("请求时间内没有可输出的视频帧".into());
    }
    let format = encode::Format::choose(job, &media, request, cx)?;
    Ok(Export {
        selected: None,
        frame_pts,
        request,
        copy_audio: false,
        repair: false,
        stereo: false,
        decoded: None,
        media,
        format: Some(format),
    })
}

// This budget is not an upper bound: VBR and re-encoding can diverge from the source.
fn estimate_bytes(
    source: u64,
    duration: i64,
    length: i64,
    packets: Option<u64>,
    smart: bool,
) -> u64 {
    let estimate = (u128::from(source) * length.max(1) as u128)
        .div_ceil(duration.max(1) as u128)
        .min(u64::MAX as u128) as u64;
    let output = packets.map_or_else(
        || estimate.saturating_add(estimate / 2),
        |video| video.max(estimate),
    );
    // Intermediate segments coexist with the final video during the mux.
    output
        .saturating_mul(if smart { 2 } else { 1 })
        .saturating_add(1024 * 1024)
}

impl Export {
    pub fn space_estimate(&self, job: &Job) -> u64 {
        let range = self.selected.as_ref().map_or(self.request, |s| s.range);
        let packets = self.selected.as_ref().map(|s| {
            s.packets
                .iter()
                .fold(0u64, |sum, p| sum.saturating_add(p.1))
        });
        estimate_bytes(
            job.bytes(),
            self.media.duration,
            range.length(),
            packets,
            self.format.is_some() && job.smart && range.length() <= 300 * SECOND,
        )
    }

    fn write_once(&self, job: &Job, path: &Path, cx: &Context) -> Result<PathBuf> {
        let range = self.selected.as_ref().map_or(self.request, |s| s.range);
        (cx.report)(Stage::Range(self.request, range));
        if let Some(format) = &self.format {
            return self.precise(job, path, format, cx);
        }
        let method = if self.copy_audio {
            "音视频直拷"
        } else if self.media.sound.is_none() {
            "视频直拷 · 无声"
        } else if job.output == Output::Webm {
            "视频直拷 · 音频转 Opus"
        } else {
            "视频直拷 · 音频转 AAC"
        };
        (cx.report)(Stage::Method(method.into()));
        self.render(job, path, range, None, cx)?;
        self.verify(job, path, range, cx)
    }

    fn render(
        &self,
        job: &Job,
        path: &Path,
        range: Range,
        encoder: Option<(&encode::Format, &str)>,
        cx: &Context,
    ) -> Result<()> {
        let mut ff = tool("ffmpeg");
        ff.args(["-nostdin", "-nostats", "-progress", "pipe:1"]);
        if self.repair {
            ff.args([
                "-fflags",
                "+genpts+discardcorrupt",
                "-err_detect",
                "ignore_err",
            ]);
        } else {
            ff.arg("-xerror");
        }
        // Some demuxers seek past the nearest sync sample. Keep a small
        // decoder preroll, then trim both tracks against the same origin.
        let exact = self.selected.is_none() && (!self.media.iso || self.repair);
        let absolute = self.media.program_stream && exact && self.decoded.is_none();
        if absolute {
            ff.arg("-copyts");
        }
        let seek = if self.decoded.is_some() {
            range.start
        } else if exact {
            (range.start - 8 * SECOND).max(0)
        } else {
            range.start
        };
        if self.selected.is_some() && seek == self.media.start && seek > 0 {
            // No previous keyframe. An input seek can skip the first GOP,
            // especially on FLV. Rebase the original streams in place.
            ff.args(["-itsoffset", &seconds(-seek)]);
        } else if seek > 0 && self.decoded.is_none() {
            ff.args(["-ss", &seconds(seek)]);
        }
        if let Some(decoded) = &self.decoded {
            // libmpv rebases the first decoded frame to zero. Restore its
            // sub-frame offset within [A,B) and seek audio on the original.
            let offset = self.frame_pts[0] - range.start;
            ff.args(["-itsoffset", &seconds(offset), "-i"]).arg(decoded);
        } else {
            ff.arg("-i").arg(&job.source);
        }
        // Random seeks in MPEG-PS can land in the middle of an MP2 frame.
        // Demux just the audio from its header, keeping video decode local.
        let separate_audio =
            (self.decoded.is_some() || (absolute && seek > 0)) && self.media.sound.is_some();
        if separate_audio {
            if self.decoded.is_some() {
                ff.args(["-ss", &seconds(range.start)]);
            }
            ff.arg("-i").arg(&job.source);
        }
        if absolute {
            ff.args(["-ss", &seconds(range.start + self.media.origin)]);
        } else if seek < range.start {
            ff.args(["-ss", &seconds(range.start - seek)]);
        }
        ff.args([
            "-t",
            &seconds(range.length()),
            "-map",
            &format!(
                "0:{}",
                if self.decoded.is_some() {
                    0
                } else {
                    self.media.video.index
                }
            ),
        ]);
        if let Some(selection) = &self.selected {
            ff.args([
                "-c:v",
                "copy",
                "-frames:v",
                &selection.packets.len().to_string(),
            ]);
        } else if let Some((format, encoder)) = encoder {
            // Use a fine-grained timebase for non-ISO inputs (AVI can have
            // a demux timebase of a whole frame, which rounds off A/B).
            ff.args([
                "-fps_mode",
                "passthrough",
                "-enc_time_base:v",
                if exact { "1:90000" } else { "demux" },
            ]);
            format.args(&mut ff, encoder, true);
            if job.output == Output::Mp4 {
                let last = range.end - self.frame_pts.last().unwrap();
                ff.args([
                    "-bsf:v",
                    &format!(
                        r"setts=duration=if(eq(N\,{})\,round({}/TB)\,DURATION)",
                        self.frame_pts.len() - 1,
                        seconds(last)
                    ),
                ]);
            }
        }
        self.audio(&mut ff, usize::from(separate_audio), job.output);
        if job.output != Output::Mp4 {
            // Keep encoder priming before zero, without shifting video PTS.
            ff.args(["-avoid_negative_ts", "disabled"]);
        } else {
            ff.args(["-movflags", "+faststart"]);
        }
        ff.args(["-map_chapters", "-1", "-f", job.output.muxer(), "-y"])
            .arg(path);
        run(
            &mut ff,
            "导出失败，请检查磁盘空间和视频编码",
            Some(range.length()),
            cx,
        )?;
        Ok(())
    }

    fn audio(&self, ff: &mut std::process::Command, input: usize, output: Output) {
        let Some(sound) = &self.media.sound else {
            return;
        };
        ff.args(["-map", &format!("{input}:{}", sound.index)]);
        if self.copy_audio {
            ff.args(["-c:a", "copy"]);
            return;
        }
        // Preserve delay, padding and channel count. Encode only one continuous
        // stream, including across the boundaries of a Smart Cut.
        let filter = if self.repair {
            "aresample=48000:async=1000:first_pts=0,apad"
        } else if self.media.program_stream && self.selected.is_none() {
            "aresample=async=1,apad"
        } else {
            "aresample=async=1:first_pts=0,apad"
        };
        ff.args(["-af", filter, "-ar", "48000"]);
        let channels = if self.stereo {
            ff.args(["-ac", "2"]);
            2
        } else {
            sound.channels.unwrap_or(2)
        };
        if output == Output::Webm {
            ff.args([
                "-c:a",
                "libopus",
                "-b:a",
                match channels {
                    1 => "128k",
                    2 => "192k",
                    _ => "384k",
                },
            ]);
        } else {
            ff.args([
                "-c:a",
                "aac",
                "-profile:a",
                "aac_low",
                "-b:a",
                match channels {
                    1 => "160k",
                    2 => "256k",
                    _ => "512k",
                },
            ]);
        }
    }

    // MPEG-TS uses Annex B start codes. Converting them to length prefixes
    // changes packet sizes. Compare all decoded frames in this case.
    fn video_digest(
        path: &Path,
        video: i32,
        seek: i64,
        count: usize,
        cx: &Context,
    ) -> Result<Vec<u8>> {
        let mut ff = tool("ffmpeg");
        ff.args(["-nostdin", "-xerror", "-threads:v", "4"]);
        if seek > 0 {
            ff.args(["-ss", &seconds(seek)]);
        }
        let digest = run(
            ff.arg("-i").arg(path).args([
                "-map",
                &format!("0:{video}"),
                "-fps_mode",
                "passthrough",
                "-frames:v",
                &count.to_string(),
                "-f",
                "hash",
                "-",
            ]),
            "无法验证重封装画面",
            None,
            cx,
        )?;
        if !digest.starts_with(b"SHA256=") {
            return Err("未读取到重封装画面校验值".into());
        }
        Ok(digest)
    }

    fn verify(&self, job: &Job, path: &Path, range: Range, cx: &Context) -> Result<PathBuf> {
        (cx.report)(Stage::Checking);
        let written = inspect(path, cx)?;
        let mp4 = job.output == Output::Mp4;
        if let Some(format) = &self.format {
            format.verify(&written.video, path, cx)?;
        } else if written.video.codec_name != self.media.video.codec_name
            || written.video.pix_fmt != self.media.video.pix_fmt
            || written.video.color_transfer != self.media.video.color_transfer
            || written.video.color_primaries != self.media.video.color_primaries
            || written.video.color_space != self.media.video.color_space
        {
            return Err("导出视频编码或色彩与源文件不符".into());
        }
        if let Some(source) = &self.media.sound {
            let sound = written.sound.as_ref().ok_or("导出音轨缺失")?;
            let expected = if self.copy_audio {
                source.codec_name.as_deref()
            } else if job.output == Output::Webm {
                Some("opus")
            } else {
                Some("aac")
            };
            let channels = if self.stereo {
                Some(2)
            } else {
                source.channels
            };
            if sound.codec_name.as_deref() != expected || channels != sound.channels {
                return Err("导出音频编码或声道数量与目标不符".into());
            }
            if !self.copy_audio
                && (sound.sample_rate.as_deref() != Some("48000")
                    || (expected == Some("aac") && sound.profile.as_deref() != Some("LC")))
            {
                return Err("音频采样率或 AAC 规格与目标不符".into());
            }
            if !self.copy_audio
                && !written.audio_duration.is_some_and(|d| {
                    (d - range.length()).abs() <= if mp4 { 25_000 } else { 50_000 }
                })
            {
                return Err("导出音轨与选区时长不符，已停止保存".into());
            }
        } else if written.sound.is_some() {
            return Err("导出轨道不完整，已移除临时文件".into());
        }
        let actual_start = written.start + written.origin;
        let expected_start = self.frame_pts.first().map_or(0, |t| t - range.start);
        if (actual_start - expected_start).abs() > 2_000 {
            return Err("导出首帧与剪辑起点不符，已停止保存".into());
        }
        if let Some(clip) = &self.selected {
            let out = packets(path, written.video.index, 0, written.duration + SECOND, cx)?;
            if out.len() != clip.packets.len() || (written.duration - range.length()).abs() > 2_000
            {
                return Err("导出区间不符合预期，已移除临时文件".into());
            }
            for (p, (pts, size)) in out.iter().zip(&clip.packets) {
                if (!self.media.transport_stream && p.size.parse::<u64>().ok() != Some(*size))
                    || (micros(&p.pts_time)? + range.start - pts).abs()
                        > if mp4 && self.media.iso { 2 } else { 2_000 }
                {
                    return Err("导出视频的帧或时间戳不一致，已停止保存".into());
                }
            }
            if self.media.transport_stream {
                let seek = if range.start == self.media.start {
                    0
                } else {
                    range.start
                };
                if Self::video_digest(&job.source, self.media.video.index, seek, out.len(), cx)?
                    != Self::video_digest(path, written.video.index, 0, out.len(), cx)?
                {
                    return Err("重封装前后的解码画面不一致".into());
                }
            }
        } else {
            let pts = timeline(
                path,
                Range {
                    start: 0,
                    end: written.duration + actual_start + SECOND,
                },
                0,
                false,
                written.video.index,
                cx,
            )?;
            if pts.len() != self.frame_pts.len()
                || pts
                    .iter()
                    .zip(&self.frame_pts)
                    .any(|(dst, src)| (dst + range.start - src).abs() > 2_000)
            {
                return Err("导出帧数或时间与请求不符，已停止保存".into());
            }
            // Matroska's nominal final frame may extend beyond an arbitrary
            // B boundary. Never allow additional frames in the interval.
            let tolerance = if mp4 { 2_000 } else { 100_000 };
            if (written.duration + actual_start - range.length()).abs() > tolerance {
                return Err("末帧显示时长与选区不符，已停止保存".into());
            }
        }
        let decode = [
            "-fps_mode",
            "passthrough",
            "-enc_time_base:v",
            "1:90000",
            "-f",
            "null",
            "-",
        ];
        let mut verify = tool("ffmpeg");
        verify
            .args(["-nostdin", "-xerror", "-threads:v", "4", "-i"])
            .arg(path);
        if self.selected.is_some() {
            verify.args(["-frames:v", "3"]);
        } else {
            verify.args(["-nostats", "-progress", "pipe:1"]);
        }
        run(
            verify.args(decode),
            "导出片段无法解码",
            self.selected.is_none().then_some(range.length()),
            &Context {
                cancel: cx.cancel,
                report: &|_| {},
            },
        )?;
        if self.selected.is_some() && written.duration > SECOND {
            run(
                tool("ffmpeg")
                    .args([
                        "-nostdin",
                        "-xerror",
                        "-ss",
                        &seconds(written.duration - SECOND),
                        "-i",
                    ])
                    .arg(path)
                    .args(decode),
                "片段结尾无法解码，已停止保存",
                None,
                cx,
            )?;
        }
        let stem = job.source.file_stem().unwrap_or_default().to_string_lossy();
        let first = self.frame_pts.first().copied().unwrap_or(range.start);
        let actual = Range {
            start: first,
            end: if job.mode == Mode::Short {
                first + range.length()
            } else {
                first + written.duration
            },
        };
        (cx.report)(Stage::Range(self.request, actual));
        Ok(format!(
            "{stem}_{}_{}.{}",
            stamp(actual.start),
            stamp(actual.end),
            job.output.extension()
        )
        .into())
    }
}

/// Decode one confirmed HDR frame to an SDR PNG, using the same source checks
/// and transfer function as the compatibility preset. No player overlays.
pub fn hdr_frame(source: PathBuf, position: f64) -> Result<Vec<u8>> {
    let mut job = Job::capture(source, None, position, false)?;
    let _input = job.verified()?;
    job.compatible_sdr = true;
    let cx = Context {
        cancel: &std::sync::atomic::AtomicBool::new(false),
        report: &|_| {},
    };
    let media = inspect(&job.source, &cx)?;
    let range = Range {
        start: job.at,
        end: job.at + 1,
    };
    let format = encode::Format::choose(&job, &media, range, &cx)?;
    if !format.tone_map {
        return Err("无法确认 HDR 截图色彩".into());
    }
    let filter = format!(
        "{},scale=in_color_matrix=bt709:in_range=tv:out_range=pc,format=rgb24",
        encode::HDR_FILTER
    );
    let temp = tempfile::Builder::new()
        .suffix(".png")
        .tempfile()
        .map_err(crate::task::write_error)?;
    run(
        tool("ffmpeg")
            .args(["-nostdin", "-xerror", "-ss", &seconds(job.at), "-i"])
            .arg(&job.source)
            .args([
                "-map",
                "0:V:0",
                "-frames:v",
                "1",
                "-vf",
                &filter,
                "-update",
                "1",
                "-y",
            ])
            .arg(temp.path()),
        "HDR 截图失败，请稍后重试",
        None,
        &cx,
    )?;
    job.verified()?;
    let bytes = std::fs::read(temp.path()).map_err(|_| "读取截图失败")?;
    if bytes.is_empty() {
        return Err("未读取到对应的视频帧".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn space_accounts_for_precise_output_and_smart_segments() {
        let mib = 1024 * 1024;
        let estimate =
            |packets, smart| estimate_bytes(100 * mib, 100 * SECOND, 10 * SECOND, packets, smart);
        assert_eq!(estimate(None, false), 16 * mib);
        assert_eq!(estimate(None, true), 31 * mib);
        assert_eq!(estimate(Some(21 * mib), false), 22 * mib);
        assert_eq!(estimate_bytes(u64::MAX, 1, i64::MAX, None, true), u64::MAX);
    }
    #[test]
    #[ignore = "requires scripts/test-media.ps1"]
    fn compare_smart_to_software() {
        let d = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".deps/S0-4K-AVC.mp4");
        for smart in [true, false] {
            let mut job = Job::capture_range(source.clone(), None, 3.2, 8.2).unwrap();
            job.destination(d.path().into()).unwrap();
            job.smart = smart;
            let cx = Context {
                cancel: &std::sync::atomic::AtomicBool::new(false),
                report: &|stage| {
                    if let Stage::Method(s) = stage {
                        eprintln!("{s}")
                    }
                },
            };
            let _lock = job.verified().unwrap();
            eprintln!("BEGIN {smart}");
            let start = std::time::Instant::now();
            let Plan::Write(export) = plan(&job, &cx).unwrap() else {
                panic!()
            };
            let file = tempfile::NamedTempFile::new_in(d.path()).unwrap();
            export.write(&job, file.path(), &cx).unwrap();
            file.as_file().sync_all().unwrap();
            job.verified().unwrap();
            eprintln!("END {smart} {:.3}s", start.elapsed().as_secs_f64());
        }
    }

    #[test]
    fn probe_cannot_claim_eof_without_reaching_it() {
        let packet = Packet {
            pts_time: "0.0".into(),
            flags: "K__".into(),
            size: "42".into(),
        };
        assert!(select(
            vec![packet],
            Range {
                start: SECOND,
                end: 6 * SECOND
            },
            3600 * SECOND,
            false,
            0
        )
        .unwrap()
        .is_none());
    }
}
