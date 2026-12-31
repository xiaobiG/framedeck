# 自动化证据索引

[返回设计矩阵](qa-matrix.md) · [按编号查用例](qa-cases.md) · [构建说明](building.md)

编号用于定位测试逻辑和输出标记，和用例是多对多关系。仓库保留可复现的测试和判断依据，不存放个人运行日志。R 对应 Rust 测试，U 对应窗口交互及成品检查，V 对应视频包校验，Z 对应应用封装检查。运行时的数量、时间和编码器名称可以变化。

## 执行组

macOS 使用[本机构建与验收流程](macos.md)。播放和剪辑脚本覆盖 U106 至 U115，U116 在普通包上单独验证。独立封装按 Z24 复核。0.8.0 新增 U117、Z25 至 Z27，分别检查更新偏好、DMG、发布保护与更新组件启动。

下表为 Windows 流程。在 PowerShell 7 中完成构建环境准备，执行 `. ./scripts/env.ps1`。运行桌面回归前先执行 `./scripts/build.ps1 -Smoke`、`./scripts/stage.ps1 -Name FrameDeck-Test`。正式 ZIP 另用 `./scripts/portable.ps1` 重新构建，排除测试驱动。

| 执行组 | 范围 | 命令或步骤 | 条件 |
| --- | --- | --- | --- |
| 核心 | Rust 默认回归 | cargo test --locked -p framedeck-core -- --test-threads=2 | 默认跳过 3 项依赖专用样片的测试和 1 项需桌面构建的测试。 |
| 播放器 | 备用解码 | cargo test --locked -p framedeck-core --test decoder -- --ignored | 先构建 FrameDeck-Test，实际启动随包播放器解码。 |
| 大样片 | Rust 完整回归 | ./scripts/test-media.ps1 -Large 后执行 cargo test --locked -p framedeck-core -- --include-ignored --test-threads=2 | 需可用的 NVENC 和额外磁盘空间，含超过 7 GiB 的合成视频。 |
| 浏览 | 双列表、续播 | ./scripts/smoke-library.ps1 -Staged -Name FrameDeck-Test | 包括目录恢复、命令行、SQLite 检查。 |
| 定位精剪 | 定位、手势、选区、色彩 | ./scripts/smoke-library.ps1 -Staged -Name FrameDeck-Test -PrecisionOnly | 校验编号画面、音频脉冲、静态标签和手势。 |
| 格式 | 容器和音轨 | ./scripts/smoke-library.ps1 -Staged -Name FrameDeck-Test -FormatsOnly | 双音轨样片，用频率识别实际轨道。 |
| 任务 | 排队、退出及恢复 | ./scripts/smoke-library.ps1 -Staged -Name FrameDeck-Test -TasksOnly | 脚本会中止自己启动的隔离测试进程。 |
| 4K 窗口 | G 后连续换片 | ./scripts/smoke.ps1 -Staged -Name FrameDeck-Test -Large | 生成样片后执行。用 python ./scripts/check-media.py <本次测试目录> 复核。 |
| 绿色包 | 正式 ZIP 交互验收 | ./scripts/test-portable.ps1 和 ./scripts/test-portable.ps1 -WebmSource | 每次解压到临时目录，要求可交互桌面和 OpenGL。 |
| 人工 | 未覆盖的场景 | 按用例准备一次性素材，单独记录结果。 | 无样片或设备填阻塞并注明原因，不能标为通过。 |

## 定位断言

| 证据 | 执行组 | 位置 | 函数或输出标记 |
| --- | --- | --- | --- |
| R01 | 核心 | [core/src/clip.rs](../core/src/clip.rs) | `probe_cannot_claim_eof_without_reaching_it` |
| R02 | 核心 | [core/src/clip.rs](../core/src/clip.rs) | `space_accounts_for_precise_output_and_smart_segments` |
| R03 | 核心 | [core/src/task.rs](../core/src/task.rs) | `full_disk_is_reported_before_and_during_writes` |
| R04 | 大样片 | [core/src/clip.rs](../core/src/clip.rs) | `compare_smart_to_software` |
| R05 | 核心 | [core/tests/export.rs](../core/tests/export.rs) | `invalid_input_never_creates_output` |
| R06 | 核心 | [core/tests/export.rs](../core/tests/export.rs) | `g_at_start_middle_end_keeps_original_packets` |
| R07 | 核心 | [core/tests/export.rs](../core/tests/export.rs) | `queued_files_and_output_names_are_independent` |
| R08 | 核心 | [core/tests/formats.rs](../core/tests/formats.rs) | `explicit_video_signature_and_approved_track_are_frozen` |
| R09 | 核心 | [core/tests/formats.rs](../core/tests/formats.rs) | `seek_late_in_non_iso_sources` |
| R10 | 核心 | [core/tests/formats.rs](../core/tests/formats.rs) | `switch_output_and_restore_job` |
| R11 | 核心 | [core/tests/formats.rs](../core/tests/formats.rs) | `default_mp4_matrix` |
| R12 | 核心 | [core/tests/library.rs](../core/tests/library.rs) | `extensionless_video_uses_signature_instead_of_accepting_every_file` |
| R13 | 核心 | [core/tests/library.rs](../core/tests/library.rs) | `explicit_files_preserve_input_order_and_repeated_drops` |
| R14 | 核心 | [core/tests/library.rs](../core/tests/library.rs) | `ignored_subtrees_and_duplicate_names_under_explicit_dot_root` |
| R15 | 核心 | [core/tests/library.rs](../core/tests/library.rs) | `portable_storage_preserves_external_paths_and_rejects_parent_traversal` |
| R16 | 核心 | [core/tests/library.rs](../core/tests/library.rs) | `portable_folder_moves_bookmarks_output_and_interrupted_tasks_together` |
| R17 | 核心 | [core/tests/library.rs](../core/tests/library.rs) | `reopen_restores_the_correct_directory_and_output_without_cross_writes` |
| R18 | 核心 | [core/tests/library.rs](../core/tests/library.rs) | `skips_windows_hidden_files` |
| R19 | 核心 | [core/tests/library.rs](../core/tests/library.rs) | `scan_is_batched_and_cancellable_and_reports_invalid_roots` |
| R20 | 核心 | [core/tests/precision.rs](../core/tests/precision.rs) | `invalid_and_cancelled_ranges_leave_no_output` |
| R21 | 核心 | [core/tests/precision.rs](../core/tests/precision.rs) | `non_key_boundaries_aac_sync_and_frozen_retry` |
| R22 | 核心 | [core/tests/precision.rs](../core/tests/precision.rs) | `shifted_movie_origin_fractional_rate_and_long_selection` |
| R23 | 大样片 | [core/tests/precision.rs](../core/tests/precision.rs) | `precise_cut_beyond_seven_gib` |
| R24 | 核心 | [core/tests/precision.rs](../core/tests/precision.rs) | `tagged_ten_bit_sdr_is_preserved_and_incomplete_hdr_is_rejected` |
| R25 | 核心 | [core/tests/precision.rs](../core/tests/precision.rs) | `variable_rate_long_gop_hevc_silent_and_single_frame` |
| R26 | 核心 | [core/tests/precision.rs](../core/tests/precision.rs) | `webm_and_transport_stream_frame_ids_and_audio` |
| R27 | 核心 | [core/tests/smart.rs](../core/tests/smart.rs) | `closed_hevc_copy_and_compatibility` |
| R28 | 核心 | [core/tests/smart.rs](../core/tests/smart.rs) | `hdr_output_contract_per_container` |
| R29 | 核心 | [core/tests/smart.rs](../core/tests/smart.rs) | `closed_gop_avc_edges_and_continuous_aac` |
| R30 | 核心 | [core/tests/smart.rs](../core/tests/smart.rs) | `incompatible_boundaries_use_full_render` |
| R31 | 核心 | [core/tests/smart.rs](../core/tests/smart.rs) | `preserve_and_map_pq_and_hlg` |
| R32 | 核心 | [core/tests/smart.rs](../core/tests/smart.rs) | `splice_cancel_and_failed_seam_are_atomic` |
| R33 | 大样片 | [core/tests/smart.rs](../core/tests/smart.rs) | `native_4k_and_hardware_probe` |
| R34 | 核心 | [core/tests/tasks.rs](../core/tests/tasks.rs) | `cancel_mid_copy_and_reject_replaced_or_missing_source` |
| R35 | 核心 | [core/tests/tasks.rs](../core/tests/tasks.rs) | `copy_preserves_layout_bytes_extension_and_existing_files` |
| R36 | 核心 | [core/tests/tasks.rs](../core/tests/tasks.rs) | `invalid_destination_then_retry_without_overwrite` |
| R37 | 核心 | [core/tests/tasks.rs](../core/tests/tasks.rs) | `interrupted_jobs_are_directory_only_and_revalidate_on_retry` |
| R38 | 核心 | [core/tests/tasks.rs](../core/tests/tasks.rs) | `long_gop_offers_verified_boundaries_or_only_requested_frames` |
| R39 | 核心 | [core/tests/automatic.rs](../core/tests/automatic.rs) | `default_long_gop_is_exact_and_faststart` |
| R40 | 核心 | [core/tests/automatic.rs](../core/tests/automatic.rs) | `chosen_tracks_survive_recovery_and_follow_playback` |
| R41 | 核心 | [core/tests/automatic.rs](../core/tests/automatic.rs) | `language_fallback_and_legacy_manual_settings` |
| R42 | 核心 | [core/tests/automatic.rs](../core/tests/automatic.rs) | `automatic_repair_mkv_and_silent_are_verified_and_disclosed` |
| R43 | 核心 | [core/tests/automatic.rs](../core/tests/automatic.rs) | `remux_retries_audio_then_uses_alternate_and_respects_cancel` |
| R44 | 核心 | [core/tests/automatic.rs](../core/tests/automatic.rs) | `surround_sound_retained_then_downmixed_on_failure` |
| R45 | 播放器 | [core/tests/decoder.rs](../core/tests/decoder.rs) | `staged_player_decodes_and_validates_recovery_fragment` |
| R46 | 核心 | [core/tests/automatic.rs](../core/tests/automatic.rs) | `corrupt_middle_of_aac_is_not_published_as_a_clean_remux` |
| R47 | Mac 色彩 | [core/tests/macos.rs](../core/tests/macos.rs) | `highlight_steps_survive_sdr_mapping` |
| U01 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS restore exact entry, pause and time` |
| U02 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS restore mode and output, exclude temporary files` |
| U03 | 浏览 | [scripts/smoke-library.ps1](../scripts/smoke-library.ps1) | `PASS SQLite integrity, bookmark and temporary path isolation` |
| U04 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS missing entry falls back to remaining file` |
| U05 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS missing source falls back to Clips` |
| U06 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS empty replacement root` |
| U07 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS ignore stale scans, hidden items, and empty files` |
| U08 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS directory argument and three batches` |
| U09 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS previous wraps to the last batch` |
| U10 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS restore item from last batch` |
| U11 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS refresh keeps current position` |
| U12 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS append temporary batch, play first accepted` |
| U13 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS repeated import remains distinct` |
| U14 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS remove an earlier row without changing playback or deleting files` |
| U15 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS list clear keeps source and submitted job` |
| U16 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS late drops respect clear and subsequent directory selection` |
| U17 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS directory state independent` |
| U18 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS temporary state independent` |
| U19 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS command-line files take priority` |
| U20 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS background restore did not hijack command-line selection` |
| U21 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS single loop at EOF` |
| U22 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS list advances at EOF` |
| U23 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS advance and wrap around` |
| U24 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS pause immediately after EOF advance` |
| U25 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS resume after EOF advance` |
| U26 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS random mode avoids immediate repeat` |
| U27 | 浏览 | [tests/library.cpp](../tests/library.cpp) | `PASS temporary pause` |
| U28 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS space copies, advances and avoids overwrite` |
| U29 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS speed shortcut reaches mpv` |
| U30 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS speed reset` |
| U31 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS 1.5x via menu` |
| U32 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS volume slider reaches mpv` |
| U33 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS volume -5` |
| U34 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS volume +5` |
| U35 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS M mutes mpv` |
| U36 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS unmute preserves volume` |
| U37 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS release keeps requested position` |
| U38 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS confirmed frame` |
| U39 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS no stale refresh` |
| U40 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS latest seek blocks stale snapshots` |
| U41 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS coalesced seeks` |
| U42 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS next clears old seek` |
| U43 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS lost seek event releases UI` |
| U44 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS drag stays in original zone` |
| U45 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS fine seek +1 s` |
| U46 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS right third pauses` |
| U47 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS classic click mode` |
| U48 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS classic toggle` |
| U49 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS zones restored` |
| U50 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS full screen zones` |
| U51 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS move full screen dock` |
| U52 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS dock consumes right clicks` |
| U53 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS previous in full screen` |
| U54 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS popup prevents accidental clip` |
| U55 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS *.jpg original size` |
| U56 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS *.png original size` |
| U57 | 定位精剪 | [scripts/smoke-library.ps1](../scripts/smoke-library.ps1) | `PASS mapped PQ screenshot primary colors and dimensions` |
| U58 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS saved mapped HDR PNG, settings restored` |
| U59 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS long GOP awaits decision before writing` |
| U60 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS short encode in frozen original folder` |
| U61 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS confirmed expanded stream copy` |
| U62 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS forward exactly one frame` |
| U63 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS back exactly one frame` |
| U64 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS cannot step before frame zero` |
| U65 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS step at EOF remains on current video` |
| U66 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS equal boundaries cannot submit` |
| U67 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS L repeats twice inside A/B` |
| U68 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS L disables loop, K pauses` |
| U69 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS Ctrl+] sets end of file` |
| U70 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS clear A/B` |
| U71 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS F5 submits one job` |
| U72 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS switch resets A/B only` |
| U73 | 定位精剪 | [scripts/smoke-library.ps1](../scripts/smoke-library.ps1) | `PASS actual frames 78 to 101 inclusive, 24 frames, 1s, audio intact` |
| U74 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS mark uses displayed VFR PTS` |
| U75 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS step follows 12 fps section` |
| U76 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS back-step follows VFR PTS` |
| U77 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS drawer describes smart splice` |
| U78 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS reopen smart result in mpv` |
| U79 | 定位精剪 | [tests/library.cpp](../tests/library.cpp) | `PASS seek across seams` |
| U80 | 格式 | [tests/library.cpp](../tests/library.cpp) | `PASS WebM loads` |
| U81 | 格式 | [tests/library.cpp](../tests/library.cpp) | `PASS export .mp4` |
| U82 | 格式 | [tests/library.cpp](../tests/library.cpp) | `PASS export .webm` |
| U83 | 格式 | [tests/library.cpp](../tests/library.cpp) | `PASS format persisted on restart` |
| U84 | 格式 | [tests/library.cpp](../tests/library.cpp) | `PASS cancelled before submission` |
| U85 | 格式 | [tests/library.cpp](../tests/library.cpp) | `PASS two audio options` |
| U86 | 格式 | [scripts/smoke-library.ps1](../scripts/smoke-library.ps1) | `PASS second audio track, no embedded subtitle 704` |
| U87 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS temporary copy goes to target root` |
| U88 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS missing output becomes actionable failure` |
| U89 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS F4 copy can pass a waiting decision` |
| U90 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS consecutive requests queued` |
| U91 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS cancel queued request` |
| U92 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS cancel running request` |
| U93 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS retry cancelled request` |
| U94 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS T hides tasks` |
| U95 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS clear history keeps saved files` |
| U96 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS return from close prompt` |
| U97 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS click exitWait` |
| U98 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS click exitCancel` |
| U99 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS both requests resolved before close` |
| U100 | 任务 | [scripts/smoke-library.ps1](../scripts/smoke-library.ps1) | `PASS interrupted test process while awaiting choice` |
| U101 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS startup offers interrupted job without auto-running` |
| U102 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS retry re-probes boundaries` |
| U103 | 任务 | [tests/library.cpp](../tests/library.cpp) | `PASS discard recovered job` |
| U104 | 任务 | [scripts/smoke-library.ps1](../scripts/smoke-library.ps1) | `PASS no stale journals or temporary outputs` |
| U105 | 格式 | [tests/library.cpp](../tests/library.cpp) | `PASS no audio or subtitle prompt` |
| U106 | Mac 播放 | [tests/playback.cpp](../tests/playback.cpp) · [样片与入口](../scripts/test-macos.py) | 三组分别以 `PASS playback` 结束，核对实际解码器及 [Mac 验证条件](macos.md) |
| U107 | Mac 浏览和剪辑 | [tests/library.cpp](../tests/library.cpp) · [窗口及成品核验](../scripts/test-macos-workflow.py) | `PASS Launch Services opened the video`、`PASS AppKit reads the isolated pasteboard`、`PASS mac-interrupt journal`，脚本成功退出 |
| U108 | Mac 子进程 | [scripts/test-macos.py](../scripts/test-macos.py) · [监督进程](../app/watch.cpp) | `PASS interrupted worker reaped, partial file stopped growing` |
| U109 | Mac 时间轴 | [tests/library.cpp](../tests/library.cpp) · [窗口检查](../scripts/test-macos-workflow.py) | `PASS native thumbnail strip`、`PASS hover does not seek`、`PASS scrubbing keeps A/B`、`PASS stable preview` |
| U110 | Mac 编码 | [tests/library.cpp](../tests/library.cpp) · [窗口及成品核验](../scripts/test-macos-workflow.py) | `PASS task confirms Apple hardware encoding`，24 帧的帧号和原声检查通过 |
| U111 | Mac 缩放 | [tests/library.cpp](../tests/library.cpp) · [窗口检查](../scripts/test-macos-workflow.py) | `PASS wheel keeps cursor time`、`PASS overview pans without seeking`、`PASS absolute position in zoomed view`、`PASS switch resets timeline and peaks` |
| U112 | Mac 波形 | [tests/library.cpp](../tests/library.cpp) · [样片生成](../scripts/test-macos-workflow.py) | `PASS real silence and changing peaks`、`PASS silent track collapsed`、`PASS hour peak budget and alignment`、`PASS second stream with delay and no stale peaks` |
| U113 | Mac 手柄 | [tests/library.cpp](../tests/library.cpp) · [窗口及成品核验](../scripts/test-macos-workflow.py) | `PASS handle snaps to displayed frame`、`PASS drag cancelled`、`PASS VFR handle time`、`PASS same frame refused`、`PASS new seek cancels pending trim` |
| U114 | Mac 预览偏好 | [tests/library.cpp](../tests/library.cpp) · [独立进程](../scripts/test-macos-workflow.py) | `PASS first clip uses persisted preview`、`PASS zero volume and default destination restored`、`PASS invalid preview values ignored`、`PASS temporary instance cannot overwrite saved preferences` |
| U115 | Mac 默认目录 | [tests/library.cpp](../tests/library.cpp) · [副本核对](../scripts/test-macos-workflow.py) | `PASS cancel keeps default directory`、`PASS accept new default directory`、`PASS restored folder contains original demo bytes`、`PASS restore platform default` |
| U116 | Mac 普通包交互 | [原生面板复测步骤和结果](macos.md#正式版偏好复核) | 在安装版独立操作，核对重启后的音量、静音、倍速、实际写入的三份文件及原声。此项需在桌面复测，不随 Qt 测试脚本执行。 |
| U117 | Mac 更新 | [tests/library.cpp](../tests/library.cpp) · [独立进程](../scripts/test-macos-workflow.py) | `PASS restored update policy`、`PASS isolated update preference`、`PASS daily schedule and clock rollback`。可选联网阶段应出现 `PASS manual HTTPS check with automatic checks off` |
| U118 | Windows 播放与导出 | [编辑器专项](../scripts/test-windows-editor.py) `--only preferences` | `PASS first clip uses persisted preview`、`PASS F4 identical copy`、`PASS three-second selection contains 72 frames` |
| U119 | Windows 更新逻辑 | [编辑器专项](../scripts/test-windows-editor.py) `--only updates` | `PASS Windows prerelease sorted numerically`、`PASS verify local ZIP digest`、`PASS restored update policy`。不含可选联网测试。 |
| U120 | Windows 胶片和波形 | [编辑器专项](../scripts/test-windows-editor.py) `--only timeline` | `PASS stable preview`、`PASS fullscreen editor`、`PASS VFR handle time`、`PASS second stream with delay and no stale peaks` |
| U121 | Windows 换片布局 | [编辑器专项](../scripts/test-windows-editor.py) `--only switching`，见 [win-switch](../tests/library.cpp) | 四组 `PASS stable layout throughout video switches`，`max_delta_px` 各项均为零，胶片模式还有 `PASS silent thumbnails fill waveform space`。可设置 `QT_SCALE_FACTOR` 为 1、1.25、1.5、1.75、2 复测。 |
| V01 | 4K 窗口 | [tests/smoke.cpp](../tests/smoke.cpp)、[scripts/check-media.py](../scripts/check-media.py) | `OK S0-4K-，10 份成品` |
| Z01 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Verified … packaged files` |
| Z02 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS No sessions, debug tools or user files` |
| Z03 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Package-local Qt6Core.dll` |
| Z04 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Package-local libmpv-2.dll` |
| Z05 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Package-local MpvQt.dll` |
| Z06 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Package-local qwindows.dll` |
| Z07 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Package-local msvcp140.dll` |
| Z08 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS G and F5 create two distinct exports using only bundled tools` |
| Z09 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS WebM to MP4 h264 aac` |
| Z10 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Decoded both outputs` |
| Z11 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Source unchanged` |
| Z12 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS No residual export work files` |
| Z13 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Missing tool warning` |
| Z14 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Incomplete bundle did not silently export` |
| Z15 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Created settings and SQLite next to EXE, lock released` |
| Z16 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS FrameDeck AppData files unchanged` |
| Z17 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Second instance uses temporary mode` |
| Z18 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Read-only settings switch to temporary mode` |
| Z19 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Temporary session left persistent data unchanged` |
| Z20 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Resume after moving the directory without passing any arguments` |
| Z21 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Clips is created only on first export` |
| Z22 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Long GOP exports only the requested interval` |
| Z23 | 绿色包 | [scripts/test-portable.ps1](../scripts/test-portable.ps1) | `PASS Two tracks to MP4 h264 aac` |
| Z24 | Mac 本地普通包 | [封装](../scripts/package-macos.py) · [独立验证](../scripts/test-macos.py) | 按[本机说明](macos.md#独立封装)解压并执行 `--verify` 和 `--decode-only`，核对 `all links inside the bundle or macOS, signature valid` 及两组 `FFV1 frames 78..101, no overwrite` |
| Z25 | Mac 拖放安装包 | [制作和核验](../scripts/dmg-macos.py) · [发布预检](../scripts/release-macos.py) | `PASS mounted DMG`、`Local review only`。确认本地普通包只有说明，没有更新清单 |
| Z26 | Mac 发行保护 | [离线单测](../scripts/test-macos-release.py) · [发行流程](macos-release.md) | 验证版本与标识、清单字段、错误公钥、缺少签名、已有输出及摘要错误。测试隔离外部命令，不上传或签名 |
| Z27 | Mac 更新组件 | [隔离测试](../scripts/test-macos-sparkle.py) · [启动入口](../tests/updates.mm) | `PASS packaged Sparkle started with checks and downloads off`，仅此测试使用独立的临时应用标识 |
