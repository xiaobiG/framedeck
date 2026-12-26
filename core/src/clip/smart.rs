//! Restricted MP4 splices. Container sync flags alone are insufficient: inspect
//! the actual IDR, the decode order, and the parameter sets at each transition.
use super::*;
use crate::task::write_error;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use tempfile::Builder;

const UNSAFE: &str = "未找到可独立解码的完整帧组。";
const TIMING: &str = "帧时间或解码顺序不适合直接拼接。";
const PARAMS: &str = "分段的编码参数不兼容。";
const DATA: &str = "无法确认视频包的内容或位置。";

struct Sample {
    pts: i64,
    dts: i64,
    size: usize,
    pos: u64,
    key: bool,
}

fn samples(path: &Path, range: Range, cx: &Context) -> Result<Vec<Sample>> {
    let interval = format!(
        "{}%{}",
        seconds((range.start - SECOND).max(0)),
        seconds(range.end + SECOND)
    );
    let bytes = run(
        tool("ffprobe")
            .args([
                "-of",
                "csv=p=0",
                "-select_streams",
                "V:0",
                "-read_intervals",
                &interval,
                "-show_entries",
                "packet=pts,dts,size,pos,flags",
            ])
            .arg(path),
        DATA,
        None,
        cx,
    )?;
    std::str::from_utf8(&bytes)
        .map_err(|_| DATA)?
        .lines()
        .filter(|l| !l.is_empty())
        .map(|line| {
            let mut values = line.split(',');
            let mut take = || values.next().ok_or(DATA);
            let pts = take()?.parse().map_err(|_| TIMING)?;
            let dts = take()?.parse().map_err(|_| TIMING)?;
            let size = take()?.parse().map_err(|_| DATA)?;
            let pos = take()?.parse().map_err(|_| DATA)?;
            let flags = take()?;
            if flags.contains(['D', 'C']) || size > 32 * 1024 * 1024 {
                return Err(DATA.into());
            }
            Ok(Sample {
                pts,
                dts,
                size,
                pos,
                key: flags.contains('K'),
            })
        })
        .collect()
}

impl Sample {
    fn read(&self, file: &mut File, buf: &mut Vec<u8>) -> Result<()> {
        buf.resize(self.size, 0);
        file.seek(SeekFrom::Start(self.pos))
            .and_then(|_| file.read_exact(buf))
            .map_err(|e| format!("读写失败，请检查源文件 · {e}"))
    }
}

fn units(mut bytes: &[u8], hevc: bool) -> Result<Vec<(u8, &[u8])>> {
    let mut result = Vec::new();
    while !bytes.is_empty() {
        let (size, rest) = bytes.split_at_checked(4).ok_or(DATA)?;
        let len = u32::from_be_bytes(size.try_into().unwrap()) as usize;
        let (data, tail) = rest.split_at_checked(len).ok_or(DATA)?;
        let first = data.first().ok_or(DATA)?;
        let kind = if hevc { (first >> 1) & 63 } else { first & 31 };
        result.push((kind, data));
        if result.len() > 4096 {
            return Err(DATA.into());
        }
        bytes = tail;
    }
    Ok(result)
}

fn independent(bytes: &[u8], hevc: bool) -> Result<bool> {
    let mut idr = false;
    for (kind, _) in units(bytes, hevc)? {
        if hevc {
            if kind <= 31 && !matches!(kind, 19 | 20) {
                return Ok(false);
            }
            idr |= matches!(kind, 19 | 20);
        } else {
            if (1..=4).contains(&kind) {
                return Ok(false);
            }
            idr |= kind == 5;
        }
    }
    Ok(idr)
}

// Read MP4 decoder configuration records. Mixed AVC segments must carry their
// own SPS/PPS in-band (avc3). HEVC is accepted only with unchanged hvcC.
fn config(path: &Path, cx: &Context) -> Result<Vec<u8>> {
    let data: serde_json::Value = probe(
        path,
        &[
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=extradata",
            "-show_data",
        ],
        cx,
    )?;
    let hex = data["streams"][0]["extradata"].as_str().ok_or(PARAMS)?;
    let mut raw = Vec::new();
    for line in hex.lines().filter(|l| !l.is_empty()) {
        let (_, values) = line.split_once(": ").ok_or(PARAMS)?;
        let values = values.split("  ").next().ok_or(PARAMS)?.replace(' ', "");
        if !values.is_ascii() || values.len() % 2 != 0 {
            return Err(PARAMS.into());
        }
        for i in (0..values.len()).step_by(2) {
            raw.push(u8::from_str_radix(&values[i..i + 2], 16).map_err(|_| PARAMS)?);
        }
    }
    if raw.first() != Some(&1) {
        return Err(PARAMS.into());
    }
    Ok(raw)
}

fn avc_params(data: &[u8]) -> Result<[&[u8]; 2]> {
    if data.len() < 8 || data[4] & 3 != 3 || data[5] & 31 != 1 {
        return Err(PARAMS.into());
    }
    let mut rest = &data[6..];
    let mut sets = [&[][..]; 2];
    for (i, slot) in sets.iter_mut().enumerate() {
        if i == 1 {
            if rest.first() != Some(&1) {
                return Err(PARAMS.into());
            }
            rest = &rest[1..];
        }
        let (size, raw) = rest.split_at_checked(2).ok_or(PARAMS)?;
        let n = u16::from_be_bytes(size.try_into().unwrap()) as usize;
        let (value, tail) = raw.split_at_checked(n).ok_or(PARAMS)?;
        if value.first().map(|v| v & 31) != Some(7 + i as u8) {
            return Err(PARAMS.into());
        }
        *slot = value;
        rest = tail;
    }
    Ok(sets)
}

pub(super) struct Splice {
    head: usize,
    middle: Vec<Sample>,
    step: i64,
    start: i64,
    end: i64,
    config: Vec<u8>,
}
impl Splice {
    pub fn copied(&self) -> usize {
        self.middle.len()
    }
}

fn timescale(s: &Stream) -> Result<i64> {
    s.time_base
        .as_deref()
        .and_then(|s| s.strip_prefix("1/"))
        .and_then(|n| n.parse().ok())
        .filter(|v| (1..=1_000_000_000).contains(v))
        .ok_or_else(|| TIMING.into())
}

fn us(ticks: i64, scale: i64) -> i64 {
    ((ticks as i128 * SECOND as i128 + (scale / 2) as i128) / scale as i128) as i64
}

impl Export {
    pub(super) fn splice_plan(
        &self,
        job: &Job,
        format: &encode::Format,
        cx: &Context,
    ) -> Result<Splice> {
        let v = &self.media.video;
        if format.tone_map {
            return Err("色调映射需要处理所有帧。".into());
        }
        if format.hdr {
            return Err("HDR 暂用完整编码，保留色彩信息。".into());
        }
        if self.request.length() > 300 * SECOND {
            return Err("选区超过 5 分钟，使用分窗探测和整段编码。".into());
        }
        if self.media.origin != 0
            || self.media.start != 0
            || self.frame_pts.len() < 2
            || !v.side_data_list.is_empty()
        {
            return Err(TIMING.into());
        }
        if v.codec_name.as_deref() != Some(if format.hevc { "hevc" } else { "h264" })
            || !matches!(v.pix_fmt.as_deref(), Some("yuv420p" | "yuv420p10le"))
            || (v.pix_fmt.as_deref() == Some("yuv420p10le")) != format.ten
        {
            return Err("目标格式需要重新编码。".into());
        }
        let scale = timescale(v)?;
        let input = samples(&job.source, self.request, cx)?;
        let step = input
            .get(1)
            .and_then(|p| p.dts.checked_sub(input[0].dts))
            .filter(|d| (1..=scale).contains(d))
            .ok_or(TIMING)?;
        if input
            .windows(2)
            .any(|p| p[1].dts.checked_sub(p[0].dts) != Some(step))
        {
            return Err(TIMING.into());
        }
        let pts = |i: usize| self.frame_pts.get(i).copied().unwrap_or(self.request.end);
        if self.request.start != pts(0)
            || (0..=self.frame_pts.len())
                .any(|i| (pts(i) - pts(0) - us(i as i64 * step, scale)).abs() > 1)
        {
            return Err(TIMING.into());
        }
        let mut cuts = Vec::new();
        let mut file = job.verified()?;
        let mut bytes = Vec::with_capacity(4096);
        for (i, s) in input.iter().enumerate().filter(|(_, s)| s.key) {
            cx.check()?;
            let t = us(s.pts, scale);
            if t < self.request.start || t > self.request.end {
                continue;
            }
            s.read(&mut file, &mut bytes)?;
            if !independent(&bytes, format.hevc)? {
                return Err(UNSAFE.into());
            }
            if input[..i].iter().rev().take(32).any(|p| p.pts >= s.pts)
                || input[i..].iter().take(32).any(|p| p.pts < s.pts)
            {
                return Err(UNSAFE.into());
            }
            cuts.push((i, t));
        }
        if self.request.end == self.media.duration {
            cuts.push((input.len(), self.request.end));
        }
        if cuts.len() < 2 {
            return Err(UNSAFE.into());
        }
        let (first, start) = cuts[0];
        let (stop, end) = *cuts.last().unwrap();
        let head = self.frame_pts.binary_search(&start).map_err(|_| TIMING)?;
        let count = stop - first;
        if count == 0 || head + count > self.frame_pts.len() || end != pts(head + count) {
            return Err(TIMING.into());
        }
        if count != self.frame_pts.len()
            && (format.hevc
                || format.ten
                || !matches!(
                    v.profile.as_deref(),
                    Some("Main" | "High" | "Constrained Baseline")
                )
                || !matches!(v.has_b_frames, Some(0..=2))
                || v.level.is_none())
        {
            return Err("该编码档次仅支持安全边界直拷。".into());
        }
        let config = config(&job.source, cx)?;
        if !format.hevc {
            avc_params(&config)?;
        }
        let middle: Vec<_> = input.into_iter().skip(first).take(count).collect();
        let mut display: Vec<_> = middle.iter().map(|p| us(p.pts, scale)).collect();
        display.sort_unstable();
        if display != self.frame_pts[head..head + count] {
            return Err(TIMING.into());
        }
        Ok(Splice {
            head,
            middle,
            step,
            start,
            end,
            config,
        })
    }

    fn part(
        &self,
        job: &Job,
        path: &Path,
        range: Range,
        copy: Option<usize>,
        cx: &Context,
    ) -> Result<Vec<u8>> {
        let mut ff = tool("ffmpeg");
        ff.args([
            "-nostdin",
            "-v",
            "warning",
            "-xerror",
            "-ss",
            &seconds(range.start),
            "-i",
        ])
        .arg(&job.source)
        .args([
            "-t",
            &seconds(range.length()),
            "-map",
            "0:V:0",
            "-map_chapters",
            "-1",
        ]);
        let v = &self.media.video;
        if let Some(n) = copy {
            ff.args(["-c:v", "copy", "-frames:v", &n.to_string()]);
        } else {
            let profile = match v.profile.as_deref() {
                Some("High") => "high",
                Some("Main") => "main",
                _ => "baseline",
            };
            self.format
                .as_ref()
                .unwrap()
                .args(&mut ff, "libx264", false);
            ff.args([
                "-fps_mode",
                "passthrough",
                "-enc_time_base:v",
                "demux",
                "-profile:v",
                profile,
                "-level:v",
                &format!("{:.1}", v.level.ok_or(PARAMS)? as f64 / 10.),
                "-bf",
                &v.has_b_frames.ok_or(PARAMS)?.to_string(),
                "-x264-params",
                "open-gop=0:b-adapt=0:scenecut=0",
            ]);
        }
        run(ff.arg(path), "视频分段处理失败", None, cx)?;
        let written = inspect(path, cx)?.video;
        if v.profile != written.profile
            || v.level != written.level
            || v.has_b_frames != written.has_b_frames
            || v.width != written.width
            || v.height != written.height
            || v.time_base != written.time_base
            || v.sample_aspect_ratio != written.sample_aspect_ratio
            || v.pix_fmt != written.pix_fmt
            || v.color_range != written.color_range
            || v.color_space != written.color_space
            || v.color_transfer != written.color_transfer
            || v.color_primaries != written.color_primaries
        {
            return Err(PARAMS.into());
        }
        config(path, cx)
    }

    pub(super) fn splice(&self, job: &Job, path: &Path, plan: &Splice, cx: &Context) -> Result<()> {
        let dir = Builder::new()
            .prefix(".framedeck-cut-")
            .tempdir_in(path.parent().ok_or(DATA)?)
            .map_err(write_error)?;
        let mut list = String::from("ffconcat version 1.0\n");
        let mut configs = Vec::new();
        let mut index = 0;
        for (name, a, b, count, copy) in [
            ("head.mp4", self.request.start, plan.start, plan.head, false),
            ("middle.mp4", plan.start, plan.end, plan.copied(), true),
            (
                "tail.mp4",
                plan.end,
                self.request.end,
                self.frame_pts.len() - plan.head - plan.copied(),
                false,
            ),
        ] {
            if count == 0 {
                continue;
            }
            let range = Range { start: a, end: b };
            let data = self.part(
                job,
                &dir.path().join(name),
                range,
                copy.then_some(count),
                cx,
            )?;
            if copy && data != plan.config {
                return Err(PARAMS.into());
            }
            configs.push((index, data));
            index += count;
            list.push_str(&format!(
                "file {name}\nduration {}\n",
                seconds(range.length())
            ));
            (cx.report)(Stage::Writing((index * 60 / self.frame_pts.len()) as i32));
        }
        let mut ff = tool("ffmpeg");
        ff.args(["-nostdin", "-v", "warning", "-xerror"]);
        if configs.len() == 1 {
            ff.arg("-i").arg(dir.path().join("middle.mp4"));
        } else {
            let concat = dir.path().join("parts.ffconcat");
            fs::write(&concat, list).map_err(write_error)?;
            ff.args(["-f", "concat", "-safe", "1", "-i"]).arg(concat);
        }
        if self.media.sound.is_some() {
            ff.args(["-ss", &seconds(self.request.start), "-i"])
                .arg(&job.source)
                .args(["-map", "0:V:0"]);
            self.audio(&mut ff, 1, job.output);
        } else {
            ff.args(["-map", "0:v:0"]);
        }
        ff.args([
            "-c:v",
            "copy",
            "-t",
            &seconds(self.request.length()),
            "-map_chapters",
            "-1",
        ]);
        if configs.len() > 1 {
            ff.args(["-tag:v", "avc3"]);
        }
        run(
            ff.args(["-movflags", "+faststart", "-f", "mp4", "-y"])
                .arg(path),
            "智能剪辑封装失败",
            None,
            cx,
        )?;
        (cx.report)(Stage::Checking);
        self.check_splice(job, path, plan, &configs, cx)?;
        if plan.end < self.request.end {
            let actual = decoded(path, plan.end - self.request.start, cx)?;
            if actual != decoded(&dir.path().join("tail.mp4"), 0, cx)? {
                return Err("尾段随机定位不一致".into());
            }
        }
        Ok(())
    }

    fn check_splice(
        &self,
        job: &Job,
        path: &Path,
        plan: &Splice,
        configs: &[(usize, Vec<u8>)],
        cx: &Context,
    ) -> Result<()> {
        let out = inspect(path, cx)?.video;
        let hevc = self.format.as_ref().unwrap().hevc;
        if config(path, cx)? != configs[0].1
            || out.time_base != self.media.video.time_base
            || (configs.len() > 1 && out.codec_tag_string.as_deref() != Some("avc3"))
        {
            return Err(PARAMS.into());
        }
        let result = samples(
            path,
            Range {
                start: 0,
                end: self.request.length(),
            },
            cx,
        )?;
        if result.len() != self.frame_pts.len()
            || result
                .windows(2)
                .any(|s| s[1].dts.checked_sub(s[0].dts) != Some(plan.step))
        {
            return Err(TIMING.into());
        }
        let mut source = job.verified()?;
        let mut dest = File::open(path).map_err(write_error)?;
        let mut old = Vec::new();
        let mut new = Vec::new();
        let mut part = 0;
        for (i, sample) in result.iter().enumerate() {
            cx.check()?;
            if configs.get(part + 1).is_some_and(|c| c.0 == i) {
                part += 1;
            }
            let boundary = i == configs[part].0;
            sample.read(&mut dest, &mut new)?;
            if boundary && (!sample.key || !independent(&new, hevc)?) {
                return Err(UNSAFE.into());
            }
            let output = units(&new, hevc)?;
            if !hevc {
                let sets = avc_params(&configs[part].1)?;
                for (kind, set) in [(7, sets[0]), (8, sets[1])] {
                    if output.iter().any(|(k, v)| *k == kind && *v != set)
                        || (boundary && i > 0 && !output.contains(&(kind, set)))
                    {
                        return Err(PARAMS.into());
                    }
                }
            }
            if let Some(input) = i.checked_sub(plan.head).and_then(|n| plan.middle.get(n)) {
                input.read(&mut source, &mut old)?;
                let slices = |s: &(u8, &[u8])| (1..=5).contains(&s.0);
                if (hevc && old != new)
                    || (!hevc
                        && (!output.iter().any(slices)
                            || units(&old, false)?
                                .into_iter()
                                .filter(slices)
                                .ne(output.into_iter().filter(slices))))
                {
                    return Err("复制的压缩图像数据发生变化".into());
                }
                if sample.pts
                    != input
                        .pts
                        .checked_sub(plan.middle[0].pts)
                        .and_then(|p| p.checked_add(plan.head as i64 * plan.step))
                        .ok_or(TIMING)?
                {
                    return Err(TIMING.into());
                }
            }
        }
        for time in [plan.start, self.frame_pts[plan.head + plan.copied() - 1]] {
            if decoded(&job.source, time, cx)? != decoded(path, time - self.request.start, cx)? {
                return Err("接缝随机定位的解码画面不一致".into());
            }
        }
        Ok(())
    }
}

fn decoded(path: &Path, at: i64, cx: &Context) -> Result<String> {
    let raw = run(
        tool("ffmpeg")
            .args([
                "-nostdin",
                "-xerror",
                "-threads:v",
                "4",
                "-ss",
                &seconds(at),
                "-i",
            ])
            .arg(path)
            .args(["-map", "0:V:0", "-frames:v", "1", "-f", "framehash", "-"]),
        "未能独立解码接缝",
        None,
        cx,
    )?;
    String::from_utf8_lossy(&raw)
        .lines()
        .find(|line| line.starts_with("0,"))
        .and_then(|s| s.rsplit(',').next())
        .map(|s| s.trim().to_string())
        .ok_or_else(|| UNSAFE.into())
}
