//! Decoder thread: Symphonia demux/decode into the CPAL queue.

use std::{
    fs::File,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use symphonia::core::{
    audio::sample::Sample,
    codecs::audio::{AudioDecoder, AudioDecoderOptions},
    errors::Error as SymphoniaError,
    formats::{
        FormatOptions, FormatReader, SeekMode as SymphoniaSeekMode, SeekTo, TrackType,
        probe::Hint,
    },
    io::{MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
    units::{Time as SymphoniaTime, Timestamp},
};

use super::{
    MediaError, MediaErrorKind, MediaRecovery, MediaResult, PlaybackTimeline, SeekMode,
    output::{OutputStatus, PcmOutput, PcmOutputControl},
    player::AudioInfo,
    source::AudioSource,
};

const AUDIO_PREROLL_TARGET: Duration = Duration::from_millis(200);
const AUDIO_BUFFER_TARGET: Duration = Duration::from_millis(500);
const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(5);

/// How long the worker waits for the output device to come back, e.g. while
/// PulseAudio/PipeWire restarts after a crash or the default sink changes.
const OUTPUT_REOPEN_ATTEMPTS: u32 = 20;
const OUTPUT_REOPEN_BACKOFF: Duration = Duration::from_millis(250);
/// A rebuilt stream that fails again before playing this much audio counts as
/// a persistent failure rather than a transient one.
const OUTPUT_RECOVERY_PROGRESS: Duration = Duration::from_secs(2);
/// How long the worker keeps rebuilding the output before reporting an error.
const OUTPUT_RECOVERY_WINDOW: Duration = Duration::from_secs(10);

pub(super) enum AudioWorkerEvent {
    Ready(AudioInfo),
    Ended,
    Error(Arc<MediaError>),
}

enum AudioCommand {
    Seek(Duration, SeekMode),
    Shutdown,
}

struct DesiredState {
    playing: AtomicBool,
    volume: AtomicU64,
    muted: AtomicBool,
    ready: AtomicBool,
    shutdown: AtomicBool,
    seekable: AtomicBool,
}

impl DesiredState {
    fn new(playing: bool, volume: f64, muted: bool) -> Self {
        Self {
            playing: AtomicBool::new(playing),
            volume: AtomicU64::new(volume.to_bits()),
            muted: AtomicBool::new(muted),
            ready: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
            seekable: AtomicBool::new(false),
        }
    }
}

pub(super) struct AudioSession {
    commands: mpsc::Sender<AudioCommand>,
    desired: Arc<DesiredState>,
    output: Arc<Mutex<Option<PcmOutputControl>>>,
    timeline: Arc<Mutex<PlaybackTimeline>>,
    worker: Option<JoinHandle<()>>,
}

impl AudioSession {
    pub(super) fn open(
        source: AudioSource,
        autoplay: bool,
        volume: f64,
        muted: bool,
        events: async_channel::Sender<AudioWorkerEvent>,
    ) -> MediaResult<Self> {
        let desired = Arc::new(DesiredState::new(autoplay, volume, muted));
        let output: Arc<Mutex<Option<PcmOutputControl>>> = Arc::new(Mutex::new(None));
        let timeline = Arc::new(Mutex::new(PlaybackTimeline::default()));
        let (commands, command_receiver) = mpsc::channel();

        let worker_desired = desired.clone();
        let worker_output = output.clone();
        let worker_timeline = timeline.clone();
        let worker = thread::Builder::new()
            .name("romus-audio-decoder".to_owned())
            .spawn(move || {
                if let Err(error) = playback_worker(
                    source,
                    command_receiver,
                    &worker_desired,
                    &worker_output,
                    &worker_timeline,
                    &events,
                ) {
                    worker_desired.playing.store(false, Ordering::Release);
                    if let Some(output) = worker_output
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .as_ref()
                    {
                        output.set_playing(false);
                    }
                    if !worker_desired.shutdown.load(Ordering::Acquire) {
                        log::error!("audio playback failed: {error}");
                        let _ = events.send_blocking(AudioWorkerEvent::Error(Arc::new(error)));
                    }
                }
            })
            .map_err(|error| MediaError::io("failed to start the audio decoder thread", error))?;

        Ok(Self {
            commands,
            desired,
            output,
            timeline,
            worker: Some(worker),
        })
    }

    pub(super) fn play(&self) -> MediaResult<()> {
        self.desired.playing.store(true, Ordering::Release);
        self.apply_playing();
        Ok(())
    }

    pub(super) fn pause(&self) {
        self.desired.playing.store(false, Ordering::Release);
        self.apply_playing();
    }

    pub(super) fn set_volume(&self, volume: f64) {
        self.desired.volume.store(volume.to_bits(), Ordering::Release);
        if let Some(output) = self.output() {
            output.set_volume(volume);
        }
    }

    pub(super) fn set_muted(&self, muted: bool) {
        self.desired.muted.store(muted, Ordering::Release);
        if let Some(output) = self.output() {
            output.set_muted(muted);
        }
    }

    pub(super) fn seek_to(&self, position: Duration, mode: SeekMode) -> MediaResult<()> {
        if !self.desired.seekable.load(Ordering::Acquire) {
            return Err(MediaError::unsupported("this audio source is not seekable"));
        }
        self.commands
            .send(AudioCommand::Seek(position, mode))
            .map_err(|_| MediaError::backend("audio playback worker has stopped"))
    }

    pub(super) fn timeline(&self) -> PlaybackTimeline {
        *self
            .timeline
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub(super) fn is_seekable(&self) -> bool {
        self.desired.seekable.load(Ordering::Acquire)
    }

    fn apply_playing(&self) {
        let output = self
            .output
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(output) = output.as_ref() {
            output.set_playing(
                self.desired.ready.load(Ordering::Acquire)
                    && self.desired.playing.load(Ordering::Acquire),
            );
        }
    }

    fn output(&self) -> Option<PcmOutputControl> {
        self.output
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

impl Drop for AudioSession {
    fn drop(&mut self) {
        self.desired.shutdown.store(true, Ordering::Release);
        let _ = self.commands.send(AudioCommand::Shutdown);
        self.worker.take();
    }
}

fn playback_worker(
    source: AudioSource,
    commands: mpsc::Receiver<AudioCommand>,
    desired: &Arc<DesiredState>,
    shared_output: &Arc<Mutex<Option<PcmOutputControl>>>,
    shared_timeline: &Arc<Mutex<PlaybackTimeline>>,
    events: &async_channel::Sender<AudioWorkerEvent>,
) -> MediaResult<()> {
    let (mut format, seekable) = open_format(source.path())?;
    desired.seekable.store(seekable, Ordering::Release);
    let track = format
        .default_track(TrackType::Audio)
        .cloned()
        .ok_or_else(|| {
            MediaError::new(
                MediaErrorKind::UnsupportedContainer,
                "audio source contains no decodable audio track",
                MediaRecovery::None,
            )
        })?;
    let codec_parameters = track
        .codec_params
        .as_ref()
        .and_then(|parameters| parameters.audio())
        .ok_or_else(|| {
            MediaError::new(
                MediaErrorKind::UnsupportedCodec,
                "audio track has no decoder configuration",
                MediaRecovery::None,
            )
        })?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(codec_parameters, &AudioDecoderOptions::default())
        .map_err(|error| symphonia_error("failed to create the audio decoder", error))?;
    let codec = decoder.codec_info().long_name;
    let track_id = track.id;
    let duration = track
        .time_base
        .zip(track.duration)
        .and_then(|(time_base, duration)| {
            i64::try_from(duration.get())
                .ok()
                .and_then(|duration| time_base.calc_time(Timestamp::new(duration)))
        })
        .and_then(std_duration);
    *shared_timeline
        .lock()
        .unwrap_or_else(|error| error.into_inner()) =
        PlaybackTimeline::new(Duration::ZERO, duration, seekable);

    let mut output: Option<PcmOutput> = None;
    let mut samples = Vec::new();
    let mut end_of_stream = false;
    let mut ended_emitted = false;
    let mut last_failure_position = Duration::ZERO;
    let mut recovery_deadline: Option<Instant> = None;

    loop {
        if desired.shutdown.load(Ordering::Acquire) {
            return Ok(());
        }

        while let Ok(command) = commands.try_recv() {
            match command {
                AudioCommand::Seek(position, mode) => {
                    seek(
                        &mut *format,
                        &mut *decoder,
                        output.as_mut(),
                        position,
                        mode,
                        track_id,
                    )?;
                    desired.ready.store(false, Ordering::Release);
                    if let Some(output) = output.as_ref() {
                        output.control().set_playing(false);
                    }
                    *shared_timeline
                        .lock()
                        .unwrap_or_else(|error| error.into_inner()) =
                        PlaybackTimeline::new(position, duration, seekable);
                    end_of_stream = false;
                    ended_emitted = false;
                }
                AudioCommand::Shutdown => return Ok(()),
            }
        }

        if let Some(current) = output.as_ref() {
            match current.take_status()? {
                OutputStatus::Ok => {
                    update_timeline(current.position(), duration, seekable, shared_timeline);
                }
                OutputStatus::Interrupted { reason } => {
                    let position = current.position();
                    let channels = current.source_channels();
                    let sample_rate = current.source_sample_rate();
                    desired.ready.store(false, Ordering::Release);
                    current.control().set_playing(false);
                    update_timeline(position, duration, seekable, shared_timeline);
                    log::warn!("audio output interrupted at {position:?}: {reason}");

                    if position < last_failure_position
                        || position
                            >= last_failure_position.saturating_add(OUTPUT_RECOVERY_PROGRESS)
                    {
                        recovery_deadline = None;
                    }
                    last_failure_position = position;
                    let deadline = *recovery_deadline
                        .get_or_insert_with(|| Instant::now() + OUTPUT_RECOVERY_WINDOW);
                    if Instant::now() >= deadline {
                        return Err(MediaError::new(
                            MediaErrorKind::AudioOutput,
                            format!("the audio output stream keeps failing: {reason}"),
                            MediaRecovery::Retry,
                        ));
                    }

                    // Stop the broken stream before reopening the device.
                    drop(output.take());
                    *shared_output
                        .lock()
                        .unwrap_or_else(|error| error.into_inner()) = None;

                    // The samples queued ahead of the playhead are lost with the
                    // broken stream, so rewind the decoder to the last audible
                    // position instead of skipping the buffered tail.
                    if seekable
                        && let Err(error) = seek(
                            &mut *format,
                            &mut *decoder,
                            None,
                            position,
                            SeekMode::Accurate,
                            track_id,
                        )
                    {
                        log::warn!("unable to rewind audio after an output failure: {error}");
                    }
                    end_of_stream = false;
                    ended_emitted = false;

                    match reopen_output_at(
                        position,
                        channels,
                        sample_rate,
                        desired,
                        shared_output,
                    )? {
                        Some(reopened) => output = Some(reopened),
                        None => return Ok(()),
                    }
                    continue;
                }
            }
        }

        if end_of_stream {
            let Some(current) = output.as_ref() else {
                return Err(MediaError::new(
                    MediaErrorKind::Decode,
                    "audio stream ended before producing decoded samples",
                    MediaRecovery::None,
                ));
            };
            if current.is_drained() && !ended_emitted {
                ended_emitted = true;
                desired.playing.store(false, Ordering::Release);
                current.control().set_playing(false);
                let position = duration.unwrap_or_else(|| current.position());
                update_timeline(position, duration, seekable, shared_timeline);
                let _ = events.send_blocking(AudioWorkerEvent::Ended);
            }
            match commands.recv_timeout(WORKER_POLL_INTERVAL) {
                Ok(AudioCommand::Seek(position, mode)) => {
                    seek(
                        &mut *format,
                        &mut *decoder,
                        output.as_mut(),
                        position,
                        mode,
                        track_id,
                    )?;
                    desired.ready.store(false, Ordering::Release);
                    if let Some(output) = output.as_ref() {
                        output.control().set_playing(false);
                    }
                    end_of_stream = false;
                    ended_emitted = false;
                }
                Ok(AudioCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Ok(());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            continue;
        }

        let target = if desired.ready.load(Ordering::Acquire) {
            AUDIO_BUFFER_TARGET
        } else {
            AUDIO_PREROLL_TARGET
        };
        if output
            .as_ref()
            .is_some_and(|output| output.buffered_duration() >= target)
        {
            if !desired.ready.swap(true, Ordering::AcqRel) {
                let output = output.as_ref().expect("audio output exists after preroll");
                apply_desired_output(output, desired, shared_output);
                let _ = events.send_blocking(AudioWorkerEvent::Ready(audio_info(
                    output, duration, seekable, codec,
                )));
            }
            thread::sleep(WORKER_POLL_INTERVAL);
            continue;
        }

        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => {
                if let Some(output) = output.as_mut() {
                    output.flush();
                }
                end_of_stream = true;
                continue;
            }
            Err(SymphoniaError::DecodeError(error)) => {
                log::debug!("symphonia skipped malformed audio packet: {error}");
                continue;
            }
            Err(error) => {
                return Err(symphonia_error("failed to read audio", error));
            }
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(error)) => {
                log::debug!("symphonia skipped undecodable audio packet: {error}");
                continue;
            }
            Err(error) => return Err(symphonia_error("failed to decode audio", error)),
        };
        let channels = u16::try_from(decoded.spec().channels().count()).map_err(|_| {
            MediaError::new(
                MediaErrorKind::Decode,
                "decoded audio channel count exceeds the supported range",
                MediaRecovery::None,
            )
        })?;
        let sample_rate = decoded.spec().rate();
        if let Some(output) = output.as_ref()
            && !output.matches_format(channels, sample_rate)
        {
            return Err(MediaError::new(
                MediaErrorKind::AudioOutput,
                "mid-stream audio format changes are not supported",
                MediaRecovery::None,
            ));
        }
        if output.is_none() {
            let opened_output = reopen_pcm_output(channels, sample_rate, desired, shared_output)?;
            output = Some(opened_output);
        }
        samples.resize(decoded.samples_interleaved(), f32::MID);
        decoded.copy_to_slice_interleaved(&mut samples);
        output
            .as_mut()
            .expect("audio output was opened for the decoded format")
            .enqueue(&samples);
    }
}

fn open_format(path: &Path) -> MediaResult<(Box<dyn FormatReader>, bool)> {
    let file = File::open(path)
        .map_err(|error| MediaError::io(format!("failed to open {}", path.display()), error))?;
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        hint.with_extension(extension);
    }
    let stream = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| symphonia_error("failed to detect the audio container", error))?;
    Ok((format, true))
}

fn seek(
    format: &mut dyn FormatReader,
    decoder: &mut dyn AudioDecoder,
    output: Option<&mut PcmOutput>,
    position: Duration,
    mode: SeekMode,
    track_id: u32,
) -> MediaResult<()> {
    let time = SymphoniaTime::try_from_nanos_u128(position.as_nanos()).ok_or_else(|| {
        MediaError::invalid_input("audio seek position exceeds the supported range")
    })?;
    format
        .seek(
            match mode {
                SeekMode::Accurate => SymphoniaSeekMode::Accurate,
                SeekMode::Interactive | SeekMode::KeyFrame => SymphoniaSeekMode::Coarse,
            },
            SeekTo::Time {
                time,
                track_id: Some(track_id),
            },
        )
        .map_err(|error| symphonia_error("failed to seek the audio stream", error))?;
    decoder.reset();
    if let Some(output) = output {
        output.reset(position);
    }
    Ok(())
}

fn reopen_pcm_output(
    channels: u16,
    sample_rate: u32,
    desired: &DesiredState,
    shared_output: &Arc<Mutex<Option<PcmOutputControl>>>,
) -> MediaResult<PcmOutput> {
    let opened = PcmOutput::open(channels, sample_rate)?;
    opened.set_volume(f64::from_bits(desired.volume.load(Ordering::Acquire)));
    opened.set_muted(desired.muted.load(Ordering::Acquire));
    opened.start()?;
    opened.control().set_playing(
        desired.ready.load(Ordering::Acquire) && desired.playing.load(Ordering::Acquire),
    );
    *shared_output
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(opened.control());
    Ok(opened)
}

/// Reopens the default output device at `position`, retrying while the audio
/// service restarts. `Ok(None)` means the session was shut down meanwhile.
fn reopen_output_at(
    position: Duration,
    channels: u16,
    sample_rate: u32,
    desired: &DesiredState,
    shared_output: &Arc<Mutex<Option<PcmOutputControl>>>,
) -> MediaResult<Option<PcmOutput>> {
    let mut last_error = None;
    for attempt in 0..OUTPUT_REOPEN_ATTEMPTS {
        if desired.shutdown.load(Ordering::Acquire) {
            return Ok(None);
        }
        if attempt > 0 {
            thread::sleep(OUTPUT_REOPEN_BACKOFF);
            if desired.shutdown.load(Ordering::Acquire) {
                return Ok(None);
            }
        }
        log::debug!(
            "audio output reopen attempt {}/{}",
            attempt + 1,
            OUTPUT_REOPEN_ATTEMPTS
        );
        let opened = PcmOutput::open(channels, sample_rate).and_then(|mut opened| {
            opened.set_volume(f64::from_bits(desired.volume.load(Ordering::Acquire)));
            opened.set_muted(desired.muted.load(Ordering::Acquire));
            opened.reset(position);
            opened.start()?;
            Ok(opened)
        });
        match opened {
            Ok(opened) => {
                log::info!("audio output stream reopened at {position:?}");
                opened.control().set_playing(
                    desired.ready.load(Ordering::Acquire)
                        && desired.playing.load(Ordering::Acquire),
                );
                *shared_output
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()) = Some(opened.control());
                return Ok(Some(opened));
            }
            Err(error) => {
                log::warn!(
                    "audio output reopen attempt {}/{} failed: {error}",
                    attempt + 1,
                    OUTPUT_REOPEN_ATTEMPTS
                );
                last_error = Some(error);
            }
        }
    }
    let error = last_error.unwrap_or_else(|| {
        MediaError::new(
            MediaErrorKind::AudioOutput,
            "the audio output device did not come back",
            MediaRecovery::Retry,
        )
    });
    Err(MediaError::new(
        MediaErrorKind::AudioOutput,
        format!("the audio output device is unavailable: {error}"),
        MediaRecovery::Retry,
    ))
}

fn apply_desired_output(
    output: &PcmOutput,
    desired: &DesiredState,
    shared_output: &Arc<Mutex<Option<PcmOutputControl>>>,
) {
    output.set_volume(f64::from_bits(desired.volume.load(Ordering::Acquire)));
    output.set_muted(desired.muted.load(Ordering::Acquire));
    output.control().set_playing(
        desired.ready.load(Ordering::Acquire) && desired.playing.load(Ordering::Acquire),
    );
    *shared_output
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(output.control());
}

fn update_timeline(
    position: Duration,
    duration: Option<Duration>,
    seekable: bool,
    shared_timeline: &Arc<Mutex<PlaybackTimeline>>,
) {
    let mut timeline = shared_timeline
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let next = PlaybackTimeline::new(position, duration, seekable);
    if *timeline != next {
        *timeline = next;
    }
}

fn audio_info(
    output: &PcmOutput,
    duration: Option<Duration>,
    seekable: bool,
    codec: &str,
) -> AudioInfo {
    AudioInfo {
        sample_rate: output.source_sample_rate(),
        channels: output.source_channels(),
        duration,
        seekable,
        codec: codec.to_owned().into(),
    }
}

fn symphonia_error(context: impl std::fmt::Display, error: SymphoniaError) -> MediaError {
    MediaError::from_error(
        MediaErrorKind::Decode,
        MediaRecovery::None,
        context,
        error,
    )
}

fn std_duration(time: SymphoniaTime) -> Option<Duration> {
    let nanos = time.as_nanos();
    if nanos < 0 {
        return None;
    }
    u64::try_from(nanos)
        .ok()
        .map(Duration::from_nanos)
}
