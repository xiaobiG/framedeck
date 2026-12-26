//! Bounded retries. Reuse the transaction's private output and publish only
//! the name returned by a successful, verified attempt.
use super::*;

impl Export {
    fn decode_fragment(&self, job: &Job, path: &Path, cx: &Context) -> Result<tempfile::TempDir> {
        let mut worker = crate::tools::decoder().ok_or("未配置播放器解码器")?;
        let folder = path.parent().ok_or("目标目录不可写")?;
        let v = &self.media.video;
        // A short FFV1 intermediate may need far more room than the final
        // file. Reserve a raw-frame budget and leave room for the final mux.
        let need = u64::from(v.width.unwrap_or_default())
            .saturating_mul(u64::from(v.height.unwrap_or_default()))
            .saturating_mul(self.frame_pts.len() as u64)
            .saturating_mul(4)
            .saturating_add(self.space_estimate(job));
        if crate::task::available(folder).is_some_and(|n| n < need) {
            return Err("跳过临时无损片段，剩余空间不足".into());
        }
        let dir = tempfile::Builder::new()
            .prefix(".framedeck-mpv-")
            .tempdir_in(folder)
            .map_err(crate::task::write_error)?;
        (cx.report)(Stage::Method("正在使用播放器解码选区".into()));
        run(
            worker
                .arg(&job.source)
                .arg(dir.path())
                .arg(self.request.start.to_string())
                .arg(self.request.end.to_string()),
            "播放器无法重建片段",
            None,
            cx,
        )?;
        let actual = inspect(&dir.path().join("decoded.mkv"), cx)?;
        if actual.video.codec_name.as_deref() != Some("ffv1")
            || actual.video.width != v.width
            || actual.video.height != v.height
            || actual.video.pix_fmt != v.pix_fmt
            || actual.video.color_transfer != v.color_transfer
            || (v.color_space.is_some() && actual.video.color_space != v.color_space)
            || (v.color_primaries.is_some() && actual.video.color_primaries != v.color_primaries)
            || (v.color_range.is_some() && actual.video.color_range != v.color_range)
        {
            return Err("播放器解码的画面参数与源视频不符".into());
        }
        Ok(dir)
    }

    fn notice(&self, original: &Job, job: &Job, first: Option<i32>) -> String {
        let mut notes = Vec::new();
        if job.output != original.output {
            notes.push("改存 MKV".to_owned());
        }
        if self.format.as_ref().is_some_and(|f| f.tone_map) {
            notes.push("HDR 已转 SDR".to_owned());
        }
        if self.decoded.is_some() {
            notes.push("播放器解码".to_owned());
        } else if self.repair {
            notes.push("已启用容错解码，请检查片段".to_owned());
        }
        match &self.media.sound {
            None if first.is_some() => notes.insert(0, "音轨不可用，仅保存画面".to_owned()),
            Some(s) if Some(s.index) != first => notes.push(format!("已改用音频流 #{}", s.index)),
            _ => {}
        }
        if self.stereo {
            notes.push("已转立体声".to_owned());
        }
        notes.join(" · ")
    }

    pub fn write(&self, job: &Job, path: &Path, cx: &Context) -> Result<PathBuf> {
        let first = self.media.sound.as_ref().map(|s| s.index);
        let mut failure = String::new();
        let mut attempt = |p: &Export, j: &Job| -> Result<Option<PathBuf>> {
            cx.check()?;
            let detail = match &p.media.sound {
                Some(s) if !p.media.alternates.is_empty() => format!(" · 音频流 #{}", s.index),
                _ => String::new(),
            };
            let report = |stage| {
                (cx.report)(match stage {
                    Stage::Method(method) if !detail.is_empty() => {
                        let (main, reason) =
                            method.split_at(method.find('\n').unwrap_or(method.len()));
                        Stage::Method(format!("{main}{detail}{reason}"))
                    }
                    stage => stage,
                })
            };
            let status = Context {
                cancel: cx.cancel,
                report: &report,
            };
            match p.write_once(j, path, &status) {
                Ok(name) => {
                    (cx.report)(Stage::Notice(p.notice(job, j, first)));
                    Ok(Some(name))
                }
                Err(e) => {
                    encode::retryable(job, e.clone(), cx)?;
                    failure = e;
                    Ok(None)
                }
            }
        };
        if let Some(name) = attempt(self, job)? {
            return Ok(name);
        }
        if job.mode == Mode::Extended {
            return Err(failure);
        }
        let mut next = self.clone();
        if next.selected.is_some() {
            next.copy_audio = false;
            if job.automatic && self.copy_audio {
                if let Some(name) = attempt(&next, job)? {
                    return Ok(name);
                }
            }
            // Preserve the original video if a different embedded track
            // makes the aligned clip independently decodable.
            if job.automatic {
                for other in &self.media.alternates {
                    next.media.sound = Some(other.clone());
                    if let Some(name) = attempt(&next, job)? {
                        return Ok(name);
                    }
                }
                next.media.sound.clone_from(&self.media.sound);
            }
            (cx.report)(Stage::Method("直拷未通过检查，按请求区间重新编码".into()));
            match encode_plan(job, self.media.clone(), self.request, cx) {
                Ok(full) => {
                    next = full;
                    if let Some(name) = attempt(&next, job)? {
                        return Ok(name);
                    }
                }
                Err(e) if job.automatic => {
                    // A stream with unknown color may still be salvageable
                    // by copying the original video with different audio.
                    encode::retryable(job, e, cx)?;
                }
                Err(e) => return Err(e),
            }
        }
        if !job.automatic {
            return Err(failure);
        }
        let mut safe = job.clone();
        safe.smart = false;
        safe.hardware = false;
        let source = next.media.sound.clone();
        if source.as_ref().is_some_and(|s| s.channels.unwrap_or(0) > 2) {
            next.stereo = true;
            if let Some(name) = attempt(&next, &safe)? {
                return Ok(name);
            }
        }
        // A tolerant decoder can pad a broken track with silence. Prefer
        // clean audio over doing that, including on a precise selection.
        if next.format.is_some() {
            for other in &self.media.alternates {
                let mut alt = next.clone();
                alt.media.sound = Some(other.clone());
                alt.stereo = false;
                if let Some(name) = attempt(&alt, &safe)? {
                    return Ok(name);
                }
            }
        }
        if next.format.as_ref().is_some_and(|f| f.ten || f.hevc) {
            safe.compatible_sdr = true;
            next.format = Some(encode::Format::choose(
                &safe,
                &next.media,
                self.request,
                cx,
            )?);
            if let Some(name) = attempt(&next, &safe)? {
                return Ok(name);
            }
        }
        if next.format.is_some() {
            next.repair = true;
            if let Some(name) = attempt(&next, &safe)? {
                return Ok(name);
            }
        }
        for other in &self.media.alternates {
            next.media.sound = Some(other.clone());
            next.stereo = other.channels.unwrap_or(0) > 2;
            if let Some(name) = attempt(&next, &safe)? {
                return Ok(name);
            }
        }
        if !job.rescue {
            return Err(failure);
        }
        next.media.sound = source;
        next.stereo = next
            .media
            .sound
            .as_ref()
            .is_some_and(|s| s.channels.unwrap_or(0) > 2);
        if job.output == Output::Mp4 {
            let mut mkv = safe.clone();
            mkv.output = Output::Mkv;
            let mut alt = next.clone();
            if alt.format.is_some() {
                alt.format = Some(encode::Format::choose(&mkv, &alt.media, self.request, cx)?);
            }
            if let Some(name) = attempt(&alt, &mkv)? {
                return Ok(name);
            }
        }
        // libmpv chooses its own primary video. Limit this last independent
        // decoder to unambiguous, short, timestamp-verifiable selections.
        let decoded = if next.format.is_some()
            && !next.media.multi_video
            && next.request.length() <= 30 * SECOND
            && crate::tools::decoder().is_some()
        {
            match next.decode_fragment(&safe, path, cx) {
                Ok(dir) => Some(dir),
                Err(e) => {
                    encode::retryable(job, e, cx)?;
                    None
                }
            }
        } else {
            None
        };
        if let Some(dir) = &decoded {
            next.decoded = Some(dir.path().join("decoded.mkv"));
            if let Some(name) = attempt(&next, &safe)? {
                return Ok(name);
            }
        }
        if next.media.sound.take().is_some() {
            next.stereo = false;
            if next.decoded.is_some() {
                if let Some(name) = attempt(&next, &safe)? {
                    return Ok(name);
                }
                next.decoded = None;
            }
            if let Some(name) = attempt(&next, &safe)? {
                return Ok(name);
            }
        }
        Err(failure)
    }
}
