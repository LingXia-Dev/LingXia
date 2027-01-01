use super::*;
use crate::audio::protocol::SessionOutput;
use crate::audio::types::RouteOutput;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

struct Harness {
    coordinator: Coordinator,
    commands: Arc<Mutex<Vec<Command>>>,
    next_req: u64,
}

struct TestPlayer {
    id: u64,
    shared: Arc<Mutex<PlayerSnapshot>>,
    events: UnboundedReceiver<PlayerEvent>,
}

impl TestPlayer {
    fn drain(&mut self) -> Vec<PlayerEvent> {
        let mut out = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            out.push(event);
        }
        out
    }

    fn status(&self) -> PlayerStatus {
        self.shared.lock().unwrap().status
    }
}

fn entry(name: &str) -> QueueEntry {
    QueueEntry {
        uri: format!("/media/{name}.mp3"),
        headers: BTreeMap::new(),
        mime_type: None,
        start_ms: 0,
    }
}

fn statuses(events: &[PlayerEvent]) -> Vec<PlayerStatus> {
    events
        .iter()
        .filter_map(|e| match e {
            PlayerEvent::State(s) => Some(s.status),
            _ => None,
        })
        .collect()
}

fn replies(events: &[PlayerEvent]) -> Vec<(u64, Result<Reply, AudioErrorCode>)> {
    events
        .iter()
        .filter_map(|e| match e {
            PlayerEvent::Reply { req, result } => {
                Some((*req, result.clone().map_err(|error| error.code)))
            }
            _ => None,
        })
        .collect()
}

fn interruptions(events: &[PlayerEvent]) -> Vec<Interruption> {
    events
        .iter()
        .filter_map(|e| match e {
            PlayerEvent::Interruption(i) => Some(*i),
            _ => None,
        })
        .collect()
}

impl Harness {
    fn new(capabilities: AudioDeviceCapabilities) -> Self {
        let commands = Arc::new(Mutex::new(Vec::new()));
        let sink_commands = commands.clone();
        let coordinator = Coordinator::new(
            Box::new(move |command| sink_commands.lock().unwrap().push(command)),
            capabilities,
            Arc::new(Mutex::new(Route::default())),
        );
        Self {
            coordinator,
            commands,
            next_req: 1000,
        }
    }

    fn take(&self) -> Vec<Command> {
        std::mem::take(&mut *self.commands.lock().unwrap())
    }

    fn player(&mut self, id: u64, owner: OwnerId, options: PlayerOptions) -> TestPlayer {
        let shared = Arc::new(Mutex::new(PlayerSnapshot::new(&options, Route::default())));
        let (tx, events) = unbounded_channel();
        self.coordinator.handle(Input::CreatePlayer {
            id,
            owner,
            options,
            shared: shared.clone(),
            tx,
        });
        self.take();
        TestPlayer { id, shared, events }
    }

    fn command(&mut self, player: &TestPlayer, command: PlayerCommand) -> u64 {
        self.next_req += 1;
        let req = self.next_req;
        self.coordinator.handle(Input::Player {
            id: player.id,
            req,
            command,
        });
        req
    }

    fn native(&mut self, event: NativeEvent) {
        self.coordinator.handle(Input::Native(event));
    }

    fn last_load_req(&self, id: u64) -> u64 {
        self.commands
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find_map(|c| match c {
                Command::PlayerLoad { id: i, req, .. } if *i == id => Some(*req),
                _ => None,
            })
            .expect("a load was issued")
    }

    /// Load `items`, confirm natively, and leave the player paused.
    fn loaded(&mut self, player: &mut TestPlayer, items: Vec<QueueEntry>) {
        self.command(
            player,
            PlayerCommand::SetQueue {
                items,
                start_index: 0,
                autoplay: false,
            },
        );
        let req = self.last_load_req(player.id);
        self.native(NativeEvent::PlayerLoaded {
            id: player.id,
            req,
            duration_ms: Some(10_000),
        });
        self.take();
        player.drain();
    }

    fn playing(&mut self, player: &mut TestPlayer) {
        self.command(player, PlayerCommand::Play);
        self.native(NativeEvent::PlayerPlaying {
            id: player.id,
            position_ms: Some(0),
        });
        player.drain();
    }
}

fn phone() -> AudioDeviceCapabilities {
    AudioDeviceCapabilities {
        earpiece: true,
        proximity: true,
    }
}

#[test]
fn load_then_play_walks_the_lifecycle_and_resolves_after_each_transition() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    let load = h.command(
        &p,
        PlayerCommand::SetQueue {
            items: vec![entry("a")],
            start_index: 0,
            autoplay: false,
        },
    );
    let commands = h.take();
    assert!(matches!(commands[0], Command::PlayerLoad { id: 1, .. }));
    let events = p.drain();
    assert_eq!(statuses(&events), vec![PlayerStatus::Loading]);
    assert!(events.iter().any(|e| matches!(
        e,
        PlayerEvent::Item {
            index: 0,
            reason: ItemReason::Load
        }
    )));
    assert!(replies(&events).is_empty());

    let req = match commands[0] {
        Command::PlayerLoad { req, .. } => req,
        _ => unreachable!(),
    };
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req,
        duration_ms: Some(4_000),
    });
    let events = p.drain();
    assert_eq!(statuses(&events), vec![PlayerStatus::Paused]);
    assert_eq!(
        replies(&events),
        vec![(
            load,
            Ok(Reply::Loaded {
                duration_ms: Some(4_000),
                index: 0
            })
        )]
    );

    let play = h.command(&p, PlayerCommand::Play);
    let commands = h.take();
    assert_eq!(
        commands,
        vec![
            Command::Session {
                active: true,
                focus: Some(Focus::Exclusive),
                obey_silent_switch: false,
                output: SessionOutput::Speaker,
                proximity: false,
            },
            Command::PlayerPlay { id: 1 },
        ]
    );
    assert!(replies(&p.drain()).is_empty(), "play waits for audio");
    h.native(NativeEvent::PlayerPlaying {
        id: 1,
        position_ms: Some(0),
    });
    let events = p.drain();
    assert_eq!(statuses(&events), vec![PlayerStatus::Playing]);
    assert_eq!(replies(&events), vec![(play, Ok(Reply::Done))]);
    // The state event precedes the reply that it caused.
    assert!(matches!(events.last(), Some(PlayerEvent::Reply { .. })));

    let pause = h.command(&p, PlayerCommand::Pause);
    let events = p.drain();
    assert_eq!(statuses(&events), vec![PlayerStatus::Paused]);
    assert_eq!(replies(&events), vec![(pause, Ok(Reply::Done))]);
    assert_eq!(
        h.take(),
        vec![
            Command::PlayerPause { id: 1 },
            SessionSpec::INACTIVE.command()
        ]
    );
}

#[test]
fn play_before_load_rejects_and_failed_load_reports_error() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    let play = h.command(&p, PlayerCommand::Play);
    assert_eq!(
        replies(&p.drain()),
        vec![(play, Err(AudioErrorCode::NotLoaded))]
    );

    let load = h.command(
        &p,
        PlayerCommand::SetQueue {
            items: vec![entry("missing")],
            start_index: 0,
            autoplay: true,
        },
    );
    let req = h.last_load_req(1);
    h.native(NativeEvent::PlayerError {
        id: 1,
        req: Some(req),
        code: "source_not_found".into(),
        message: "no such file".into(),
    });
    let events = p.drain();
    assert_eq!(
        statuses(&events),
        vec![PlayerStatus::Loading, PlayerStatus::Failed]
    );
    assert_eq!(
        replies(&events),
        vec![(load, Err(AudioErrorCode::SourceNotFound))]
    );
    assert!(events.iter().any(|e| matches!(
        e,
        PlayerEvent::Error { error, index: Some(0) } if error.code == AudioErrorCode::SourceNotFound
    )));
    assert_eq!(
        p.shared.lock().unwrap().error.as_ref().map(|e| e.code),
        Some(AudioErrorCode::SourceNotFound)
    );
}

#[test]
fn a_superseded_load_answer_is_ignored() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    let first = h.command(
        &p,
        PlayerCommand::SetQueue {
            items: vec![entry("a")],
            start_index: 0,
            autoplay: false,
        },
    );
    let stale = h.last_load_req(1);
    let second = h.command(
        &p,
        PlayerCommand::SetQueue {
            items: vec![entry("b")],
            start_index: 0,
            autoplay: false,
        },
    );
    let current = h.last_load_req(1);
    h.native(NativeEvent::PlayerError {
        id: 1,
        req: Some(stale),
        code: "network".into(),
        message: String::new(),
    });
    assert_eq!(p.status(), PlayerStatus::Loading);
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req: current,
        duration_ms: None,
    });
    let events = p.drain();
    assert_eq!(
        replies(&events),
        vec![
            (first, Err(AudioErrorCode::Superseded)),
            (
                second,
                Ok(Reply::Loaded {
                    duration_ms: None,
                    index: 0
                })
            )
        ]
    );
    assert_eq!(p.status(), PlayerStatus::Paused);
}

#[test]
fn one_exclusive_player_at_a_time_but_mix_plays_alongside() {
    let mut h = Harness::new(phone());
    let mut a = h.player(1, 7, PlayerOptions::default());
    let mut b = h.player(2, 8, PlayerOptions::default());
    let mut m = h.player(
        3,
        8,
        PlayerOptions {
            focus: Focus::Mix,
            obey_silent_switch: true,
            ..PlayerOptions::default()
        },
    );
    for p in [&mut a, &mut b, &mut m] {
        h.loaded(p, vec![entry("x")]);
    }
    h.playing(&mut a);
    h.playing(&mut m);
    h.take();

    h.command(&b, PlayerCommand::Play);
    let commands = h.take();
    assert!(commands.contains(&Command::PlayerPause { id: 1 }));
    assert!(!commands.contains(&Command::PlayerPause { id: 3 }));
    let events = a.drain();
    assert_eq!(statuses(&events), vec![PlayerStatus::Paused]);
    assert_eq!(
        interruptions(&events),
        vec![Interruption {
            phase: InterruptionPhase::Began,
            reason: InterruptionReason::FocusTaken,
            should_resume: false,
            resumed: false,
        }]
    );
    assert!(m.drain().is_empty());
}

#[test]
fn queue_advances_repeats_and_ends() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a"), entry("b")]);
    h.playing(&mut p);
    h.take();

    h.native(NativeEvent::PlayerEnded { id: 1 });
    let events = p.drain();
    assert!(events.iter().any(|e| matches!(
        e,
        PlayerEvent::Item {
            index: 1,
            reason: ItemReason::Auto
        }
    )));
    let req = h.last_load_req(1);
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req,
        duration_ms: Some(1_000),
    });
    // Focus is still held across the item change: play, no new session.
    assert_eq!(h.take().last(), Some(&Command::PlayerPlay { id: 1 }));
    h.native(NativeEvent::PlayerPlaying {
        id: 1,
        position_ms: Some(0),
    });
    p.drain();

    h.native(NativeEvent::PlayerEnded { id: 1 });
    let events = p.drain();
    assert_eq!(statuses(&events), vec![PlayerStatus::Ended]);
    assert_eq!(h.take(), vec![SessionSpec::INACTIVE.command()]);

    // play() after the end restarts the queue from the first item.
    let play = h.command(&p, PlayerCommand::Play);
    let events = p.drain();
    assert!(events.iter().any(|e| matches!(
        e,
        PlayerEvent::Item {
            index: 0,
            reason: ItemReason::Load
        }
    )));
    let req = h.last_load_req(1);
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req,
        duration_ms: Some(1_000),
    });
    h.native(NativeEvent::PlayerPlaying {
        id: 1,
        position_ms: Some(0),
    });
    assert_eq!(replies(&p.drain()), vec![(play, Ok(Reply::Done))]);

    p.shared.lock().unwrap().repeat = Repeat::One;
    h.command(&p, PlayerCommand::ApplySettings);
    h.take();
    h.native(NativeEvent::PlayerEnded { id: 1 });
    let commands = h.take();
    assert!(matches!(
        commands[0],
        Command::PlayerSeek { position_ms: 0, .. }
    ));
    assert_eq!(commands[1], Command::PlayerPlay { id: 1 });
}

#[test]
fn next_previous_and_skip_validate_the_queue() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a"), entry("b")]);
    let previous = h.command(&p, PlayerCommand::Previous);
    // At index 0 near the start, previous rewinds instead.
    assert!(matches!(
        h.take()[0],
        Command::PlayerSeek { position_ms: 0, .. }
    ));
    let seek_req = match p.shared.lock().unwrap().seeking {
        true => h.coordinator.players[&1].seek.unwrap().0,
        false => panic!("seeking"),
    };
    h.native(NativeEvent::PlayerSeeked {
        id: 1,
        req: seek_req,
        position_ms: 0,
    });
    assert_eq!(replies(&p.drain()), vec![(previous, Ok(Reply::Done))]);

    let skip = h.command(&p, PlayerCommand::SkipTo(5));
    assert_eq!(
        replies(&p.drain()),
        vec![(skip, Err(AudioErrorCode::InvalidOptions))]
    );
    let next = h.command(&p, PlayerCommand::Next);
    let events = p.drain();
    assert!(events.iter().any(|e| matches!(
        e,
        PlayerEvent::Item {
            index: 1,
            reason: ItemReason::Next
        }
    )));
    let req = h.last_load_req(1);
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req,
        duration_ms: None,
    });
    assert_eq!(
        replies(&p.drain()),
        vec![(
            next,
            Ok(Reply::Loaded {
                duration_ms: None,
                index: 1
            })
        )]
    );
    let beyond = h.command(&p, PlayerCommand::Next);
    assert_eq!(
        replies(&p.drain()),
        vec![(beyond, Err(AudioErrorCode::InvalidOptions))]
    );
}

#[test]
fn external_interruption_resumes_only_when_asked_and_hinted() {
    let mut h = Harness::new(phone());
    let mut keep = h.player(
        1,
        7,
        PlayerOptions {
            resume_after_interruption: true,
            ..PlayerOptions::default()
        },
    );
    h.loaded(&mut keep, vec![entry("a")]);
    h.playing(&mut keep);
    let (host_tx, _host) = unbounded_channel();
    h.coordinator.handle(Input::RegisterOwner {
        owner: 7,
        tx: host_tx,
        visible: true,
    });
    h.take();

    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Began,
        reason: InterruptionReason::Call,
        should_resume: false,
    });
    assert_eq!(keep.status(), PlayerStatus::Paused);
    assert_eq!(
        interruptions(&keep.drain())[0].reason,
        InterruptionReason::Call
    );
    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Ended,
        reason: InterruptionReason::Call,
        should_resume: true,
    });
    let ended = interruptions(&keep.drain());
    assert_eq!(ended.len(), 1);
    assert!(ended[0].resumed);
    assert!(h.take().contains(&Command::PlayerPlay { id: 1 }));
}

fn recording(active: bool, should_resume: bool) -> NativeEvent {
    NativeEvent::Recording {
        active,
        should_resume,
    }
}

fn resuming_player(h: &mut Harness) -> TestPlayer {
    let mut player = h.player(
        1,
        7,
        PlayerOptions {
            resume_after_interruption: true,
            ..PlayerOptions::default()
        },
    );
    h.loaded(&mut player, vec![entry("a")]);
    h.playing(&mut player);
    h.take();
    player
}

#[test]
fn a_recording_gives_playback_back_when_it_ends() {
    let mut h = Harness::new(phone());
    let mut p = resuming_player(&mut h);
    h.native(recording(true, false));
    assert_eq!(p.status(), PlayerStatus::Paused);
    let began = interruptions(&p.drain());
    assert_eq!(began[0].reason, InterruptionReason::Recording);
    h.native(recording(false, true));
    let ended = interruptions(&p.drain());
    assert!(ended[0].resumed);
    assert_eq!(ended[0].reason, InterruptionReason::Recording);
    assert!(h.take().contains(&Command::PlayerPlay { id: 1 }));
}

#[test]
fn playback_waits_for_the_call_that_ended_a_recording() {
    let mut h = Harness::new(phone());
    let mut p = resuming_player(&mut h);
    let call = |phase, should_resume| NativeEvent::Interruption {
        phase,
        reason: InterruptionReason::Call,
        should_resume,
    };
    h.native(recording(true, false));
    h.native(call(InterruptionPhase::Began, false));
    p.drain();
    h.take();
    h.native(recording(false, true));
    assert!(interruptions(&p.drain()).is_empty());
    assert!(!h.take().contains(&Command::PlayerPlay { id: 1 }));
    h.native(call(InterruptionPhase::Ended, true));
    assert!(interruptions(&p.drain())[0].resumed);
    assert!(h.take().contains(&Command::PlayerPlay { id: 1 }));
}

#[test]
fn an_interruption_over_before_its_recording_waits_for_the_recording() {
    let mut h = Harness::new(phone());
    let mut p = resuming_player(&mut h);
    h.native(recording(true, false));
    for phase in [InterruptionPhase::Began, InterruptionPhase::Ended] {
        h.native(NativeEvent::Interruption {
            phase,
            reason: InterruptionReason::Call,
            should_resume: true,
        });
    }
    assert_eq!(p.status(), PlayerStatus::Paused);
    p.drain();
    h.native(recording(false, true));
    assert!(interruptions(&p.drain())[0].resumed);
}

#[test]
fn an_interrupted_recording_leaves_playback_paused_but_playable() {
    let mut h = Harness::new(phone());
    let mut p = resuming_player(&mut h);
    h.native(recording(true, false));
    p.drain();
    h.take();
    h.native(recording(false, false));
    let ended = interruptions(&p.drain());
    assert_eq!(ended[0].phase, InterruptionPhase::Ended);
    assert!(!ended[0].resumed);
    assert!(!h.take().contains(&Command::PlayerPlay { id: 1 }));
    h.playing(&mut p);
    assert_eq!(p.status(), PlayerStatus::Playing);
    h.native(recording(true, false));
    p.drain();
    h.native(recording(false, true));
    assert!(interruptions(&p.drain())[0].resumed);
}

#[test]
fn route_loss_pauses_focus_holders_but_not_mix() {
    let mut h = Harness::new(phone());
    let mut music = h.player(1, 7, PlayerOptions::default());
    let mut ambient = h.player(
        2,
        7,
        PlayerOptions {
            focus: Focus::Mix,
            ..PlayerOptions::default()
        },
    );
    h.loaded(&mut music, vec![entry("a")]);
    h.loaded(&mut ambient, vec![entry("b")]);
    h.playing(&mut music);
    h.playing(&mut ambient);
    h.native(NativeEvent::Route {
        output: RouteOutput::Headphones,
        name: Some("Wired".into()),
        reason: RouteReason::DeviceAdded,
        lost: false,
    });
    music.drain();
    ambient.drain();
    h.native(NativeEvent::Route {
        output: RouteOutput::Speaker,
        name: None,
        reason: RouteReason::Other,
        lost: true,
    });
    assert_eq!(music.status(), PlayerStatus::Paused);
    assert_eq!(ambient.status(), PlayerStatus::Playing);
    assert_eq!(
        ambient.shared.lock().unwrap().route.output,
        RouteOutput::Speaker
    );
}

#[test]
fn earpiece_needs_a_receiver_and_owns_the_output() {
    let mut desktop = Harness::new(AudioDeviceCapabilities::default());
    let mut p = desktop.player(
        1,
        7,
        PlayerOptions {
            output: OutputRequest::Earpiece,
            ..PlayerOptions::default()
        },
    );
    desktop.loaded(&mut p, vec![entry("a")]);
    let play = desktop.command(&p, PlayerCommand::Play);
    assert_eq!(
        replies(&p.drain()),
        vec![(play, Err(AudioErrorCode::OutputUnsupported))]
    );
    let set = desktop.command(&p, PlayerCommand::SetOutput(OutputRequest::Earpiece));
    assert_eq!(
        replies(&p.drain()),
        vec![(set, Err(AudioErrorCode::OutputUnsupported))]
    );

    let mut h = Harness::new(phone());
    let mut voice = h.player(
        1,
        7,
        PlayerOptions {
            focus: Focus::Duck,
            output: OutputRequest::Earpiece,
            ..PlayerOptions::default()
        },
    );
    h.loaded(&mut voice, vec![entry("v")]);
    h.command(&voice, PlayerCommand::Play);
    assert!(matches!(
        h.take()[0],
        Command::Session {
            output: SessionOutput::Earpiece,
            focus: Some(Focus::Duck),
            ..
        }
    ));
    h.command(&voice, PlayerCommand::SetOutput(OutputRequest::Speaker));
    assert!(matches!(
        h.take()[0],
        Command::Session {
            output: SessionOutput::Speaker,
            ..
        }
    ));
}

#[test]
fn proximity_switches_the_built_in_route() {
    let mut h = Harness::new(phone());
    let mut voice = h.player(
        1,
        7,
        PlayerOptions {
            focus: Focus::Duck,
            proximity: true,
            ..PlayerOptions::default()
        },
    );
    h.loaded(&mut voice, vec![entry("v")]);
    h.playing(&mut voice);
    h.take();
    h.native(NativeEvent::Proximity { near: true });
    assert!(matches!(
        h.take()[0],
        Command::Session {
            output: SessionOutput::Earpiece,
            proximity: true,
            ..
        }
    ));
    assert_eq!(
        voice.shared.lock().unwrap().route.output,
        RouteOutput::Earpiece
    );
    h.native(NativeEvent::Proximity { near: false });
    assert!(matches!(
        h.take()[0],
        Command::Session {
            output: SessionOutput::Speaker,
            ..
        }
    ));
}

#[test]
fn hiding_the_lxapp_pauses_its_players_without_resuming_on_show() {
    let mut h = Harness::new(phone());
    let mut mine = h.player(1, 7, PlayerOptions::default());
    let mut other = h.player(
        2,
        8,
        PlayerOptions {
            focus: Focus::Mix,
            ..PlayerOptions::default()
        },
    );
    h.loaded(&mut mine, vec![entry("a")]);
    h.loaded(&mut other, vec![entry("b")]);
    h.playing(&mut mine);
    h.playing(&mut other);
    h.coordinator.handle(Input::OwnerVisible {
        owner: 7,
        visible: false,
    });
    assert_eq!(mine.status(), PlayerStatus::Paused);
    assert_eq!(other.status(), PlayerStatus::Playing);
    assert_eq!(
        interruptions(&mine.drain())[0].reason,
        InterruptionReason::AppHidden
    );
    h.coordinator.handle(Input::OwnerVisible {
        owner: 7,
        visible: true,
    });
    let shown = interruptions(&mine.drain());
    assert_eq!(shown[0].phase, InterruptionPhase::Ended);
    assert!(shown[0].should_resume && !shown[0].resumed);
    assert_eq!(mine.status(), PlayerStatus::Paused);
}

#[test]
fn owner_shutdown_and_dispose_end_every_command() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    let dispose = h.command(&p, PlayerCommand::Dispose);
    let events = p.drain();
    assert_eq!(statuses(&events), vec![PlayerStatus::Disposed]);
    assert_eq!(replies(&events), vec![(dispose, Ok(Reply::Done))]);
    assert!(h.take().contains(&Command::PlayerDispose { id: 1 }));
    // The channel closes with the player.
    assert!(p.events.try_recv().is_err());

    let mut q = h.player(2, 9, PlayerOptions::default());
    h.loaded(&mut q, vec![entry("a")]);
    h.coordinator.handle(Input::OwnerShutdown { owner: 9 });
    assert_eq!(q.status(), PlayerStatus::Disposed);
    assert!(h.coordinator.players.is_empty());
}

#[test]
fn video_and_players_share_exclusive_focus() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    h.playing(&mut p);
    h.take();
    h.native(NativeEvent::Video {
        component_id: "v1".into(),
        playing: true,
    });
    assert_eq!(p.status(), PlayerStatus::Paused);
    assert_eq!(
        interruptions(&p.drain())[0].reason,
        InterruptionReason::FocusTaken
    );
    h.take();
    h.command(&p, PlayerCommand::Play);
    assert!(h.take().contains(&Command::VideoPause {
        component_id: "v1".into()
    }));
    h.native(NativeEvent::Video {
        component_id: "v1".into(),
        playing: false,
    });
    assert!(h.coordinator.videos.is_empty());
}

fn web_audio(key: &str, focus: Focus, playing: bool) -> NativeEvent {
    NativeEvent::WebAudio {
        key: key.into(),
        focus,
        playing,
    }
}

#[test]
fn game_web_audio_mixes_and_obeys_the_silent_switch() {
    let mut h = Harness::new(phone());
    h.native(NativeEvent::Video {
        component_id: "gpu:v1".into(),
        playing: true,
    });
    h.take();
    h.native(web_audio("view:pond", Focus::Mix, true));
    let sent = h.take();
    assert!(!sent.iter().any(|c| matches!(
        c,
        Command::VideoPause { .. } | Command::WebAudioInterrupt { .. }
    )));
    h.native(NativeEvent::Video {
        component_id: "gpu:v1".into(),
        playing: false,
    });
    assert!(matches!(
        h.take()[..],
        [Command::Session {
            active: true,
            focus: Some(Focus::Mix),
            obey_silent_switch: true,
            ..
        }]
    ));
}

#[test]
fn a_playback_session_takes_focus_and_loses_it_until_it_sounds_again() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    h.playing(&mut p);
    h.take();
    h.native(web_audio("view:lumen", Focus::Exclusive, true));
    assert_eq!(p.status(), PlayerStatus::Paused);
    h.take();
    h.command(&p, PlayerCommand::Play);
    assert!(h.take().contains(&Command::WebAudioInterrupt {
        key: "view:lumen".into(),
        interrupted: true,
    }));
    // A focus loss outlives an OS interruption's end.
    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Ended,
        reason: InterruptionReason::Call,
        should_resume: true,
    });
    assert!(
        !h.take()
            .iter()
            .any(|c| matches!(c, Command::WebAudioInterrupt { .. }))
    );
    // The page shown again sounds again: focus moves back.
    h.native(web_audio("view:lumen", Focus::Exclusive, true));
    assert_eq!(p.status(), PlayerStatus::Paused);
    assert!(h.coordinator.web_audio["view:lumen"].interrupted.is_none());
}

#[test]
fn an_os_interruption_silences_web_audio_and_gives_it_back() {
    let mut h = Harness::new(phone());
    h.native(web_audio("view:pond", Focus::Mix, true));
    h.take();
    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Began,
        reason: InterruptionReason::Call,
        should_resume: false,
    });
    assert!(h.take().contains(&Command::WebAudioInterrupt {
        key: "view:pond".into(),
        interrupted: true,
    }));
    h.native(web_audio("view:pond", Focus::Mix, false));
    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Ended,
        reason: InterruptionReason::Call,
        should_resume: true,
    });
    assert!(h.take().contains(&Command::WebAudioInterrupt {
        key: "view:pond".into(),
        interrupted: false,
    }));
}

#[test]
fn sounds_mix_steal_voices_and_report_ends() {
    let mut h = Harness::new(phone());
    let (tx, mut events) = unbounded_channel();
    let (reply, mut loaded) = oneshot::channel();
    h.coordinator.handle(Input::LoadSound {
        id: 5,
        owner: 7,
        options: SoundOptions {
            focus: Focus::Mix,
            obey_silent_switch: true,
            max_voices: 2,
        },
        path: "/tap.wav".into(),
        tx,
        reply,
    });
    let req = match h.take()[0] {
        Command::SoundLoad { req, .. } => req,
        _ => panic!("load"),
    };
    // A voice before the load completes ends at once.
    h.coordinator.handle(Input::PlayVoice {
        id: 5,
        voice: 1,
        params: VoiceParams {
            volume: 1.0,
            rate: 1.0,
            pan: 0.0,
            looping: false,
        },
    });
    assert_eq!(events.try_recv(), Ok(SoundEvent::VoiceEnded(1)));
    h.native(NativeEvent::SoundLoaded {
        id: 5,
        req,
        duration_ms: 120,
    });
    assert_eq!(loaded.try_recv(), Ok(Ok(120)));
    let params = VoiceParams {
        volume: 0.5,
        rate: 1.0,
        pan: -1.0,
        looping: false,
    };
    for voice in [2, 3, 4] {
        h.coordinator.handle(Input::PlayVoice {
            id: 5,
            voice,
            params,
        });
    }
    let commands = h.take();
    assert!(matches!(
        commands[0],
        Command::Session {
            focus: Some(Focus::Mix),
            obey_silent_switch: true,
            ..
        }
    ));
    assert!(commands.contains(&Command::SoundStop { id: 5, voice: 2 }));
    assert_eq!(events.try_recv(), Ok(SoundEvent::VoiceEnded(2)));
    h.native(NativeEvent::SoundEnded { id: 5, voice: 3 });
    assert_eq!(events.try_recv(), Ok(SoundEvent::VoiceEnded(3)));
    h.coordinator.handle(Input::StopAllVoices { id: 5 });
    assert_eq!(events.try_recv(), Ok(SoundEvent::VoiceEnded(4)));
    assert_eq!(h.take().last(), Some(&SessionSpec::INACTIVE.command()));
}

#[test]
fn position_ticks_arrive_as_state_while_playing() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    h.playing(&mut p);
    p.drain();
    h.native(NativeEvent::PlayerProgress {
        id: 1,
        position_ms: 1_250,
        buffered_ms: Some(4_000),
        duration_ms: Some(10_000),
    });
    let events = p.drain();
    assert!(events.iter().any(|e| matches!(
        e,
        PlayerEvent::State(snap) if snap.position_ms == 1_250 && snap.duration_ms == Some(10_000)
    )));

    h.command(&p, PlayerCommand::Pause);
    p.drain();
    h.native(NativeEvent::PlayerProgress {
        id: 1,
        position_ms: 1_300,
        buffered_ms: None,
        duration_ms: None,
    });
    assert!(statuses(&p.drain()).is_empty());
}

#[test]
fn a_later_command_supersedes_a_pending_play() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.command(
        &p,
        PlayerCommand::SetQueue {
            items: vec![entry("a")],
            start_index: 0,
            autoplay: false,
        },
    );
    let play = h.command(&p, PlayerCommand::Play);
    let pause = h.command(&p, PlayerCommand::Pause);
    let replies = replies(&p.drain());
    assert!(replies.contains(&(play, Err(AudioErrorCode::Superseded))));
    assert!(replies.contains(&(pause, Ok(Reply::Done))));
}

#[test]
fn a_hidden_lxapp_cannot_start_a_player_until_it_shows_again() {
    let mut h = Harness::new(phone());
    let (tx, _rx) = unbounded_channel();
    h.coordinator.handle(Input::RegisterOwner {
        owner: 7,
        tx,
        visible: true,
    });
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    h.coordinator.handle(Input::OwnerVisible {
        owner: 7,
        visible: false,
    });
    p.drain();
    let play = h.command(&p, PlayerCommand::Play);
    let events = p.drain();
    assert_eq!(replies(&events), vec![(play, Err(AudioErrorCode::Hidden))]);
    assert_eq!(
        interruptions(&events)[0].reason,
        InterruptionReason::AppHidden
    );
    assert_eq!(p.status(), PlayerStatus::Paused);
    assert!(!h.take().contains(&Command::PlayerPlay { id: 1 }));
    h.coordinator.handle(Input::OwnerVisible {
        owner: 7,
        visible: true,
    });
    let shown = interruptions(&p.drain());
    assert_eq!(shown[0].phase, InterruptionPhase::Ended);
    h.command(&p, PlayerCommand::Play);
    assert!(h.take().contains(&Command::PlayerPlay { id: 1 }));
}

#[test]
fn a_load_about_to_autoplay_yields_focus_like_a_live_player() {
    let mut h = Harness::new(phone());
    let mut first = h.player(1, 7, PlayerOptions::default());
    let mut second = h.player(2, 7, PlayerOptions::default());
    h.loaded(&mut second, vec![entry("b")]);
    let load = h.command(
        &first,
        PlayerCommand::SetQueue {
            items: vec![entry("a")],
            start_index: 0,
            autoplay: true,
        },
    );
    let first_req = h.last_load_req(1);
    first.drain();
    h.playing(&mut second);
    // The second player took exclusive focus while the first was still loading.
    assert_eq!(
        interruptions(&first.drain())[0].reason,
        InterruptionReason::FocusTaken
    );
    h.take();
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req: first_req,
        duration_ms: Some(1_000),
    });
    let events = first.drain();
    assert_eq!(
        replies(&events),
        vec![(
            load,
            Ok(Reply::Loaded {
                duration_ms: Some(1_000),
                index: 0
            })
        )]
    );
    assert_eq!(first.status(), PlayerStatus::Paused);
    assert!(!h.take().contains(&Command::PlayerPlay { id: 1 }));
    assert_eq!(second.status(), PlayerStatus::Playing);
}

#[test]
fn a_track_change_while_playing_goes_from_loading_straight_to_playing() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a"), entry("b")]);
    h.playing(&mut p);
    h.take();

    let next = h.command(&p, PlayerCommand::Next);
    let req = h.last_load_req(1);
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req,
        duration_ms: Some(3_000),
    });
    assert_eq!(p.status(), PlayerStatus::Loading);
    assert!(h.take().contains(&Command::PlayerPlay { id: 1 }));
    h.native(NativeEvent::PlayerPlaying {
        id: 1,
        position_ms: Some(0),
    });
    let events = p.drain();
    assert_eq!(
        statuses(&events),
        vec![
            PlayerStatus::Loading,
            PlayerStatus::Loading,
            PlayerStatus::Playing
        ]
    );
    assert!(replies(&events).contains(&(
        next,
        Ok(Reply::Loaded {
            duration_ms: Some(3_000),
            index: 1
        })
    )));
}

#[test]
fn a_pause_before_the_loaded_item_starts_settles_paused() {
    let mut h = Harness::new(phone());
    let p = h.player(1, 7, PlayerOptions::default());
    h.command(
        &p,
        PlayerCommand::SetQueue {
            items: vec![entry("a")],
            start_index: 0,
            autoplay: true,
        },
    );
    let req = h.last_load_req(1);
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req,
        duration_ms: Some(3_000),
    });
    assert_eq!(p.status(), PlayerStatus::Loading);
    h.take();

    h.command(&p, PlayerCommand::Pause);
    assert_eq!(p.status(), PlayerStatus::Paused);
    assert!(h.take().contains(&Command::PlayerPause { id: 1 }));
    // The native start that was already on its way is ignored.
    h.native(NativeEvent::PlayerPlaying {
        id: 1,
        position_ms: Some(0),
    });
    assert_eq!(p.status(), PlayerStatus::Paused);
}

#[test]
fn an_autoplay_load_refused_for_a_hidden_lxapp_settles_paused() {
    let mut h = Harness::new(phone());
    let (tx, _rx) = unbounded_channel();
    h.coordinator.handle(Input::RegisterOwner {
        owner: 7,
        tx,
        visible: true,
    });
    let p = h.player(1, 7, PlayerOptions::default());
    h.coordinator.handle(Input::OwnerVisible {
        owner: 7,
        visible: false,
    });
    h.command(
        &p,
        PlayerCommand::SetQueue {
            items: vec![entry("a")],
            start_index: 0,
            autoplay: true,
        },
    );
    let req = h.last_load_req(1);
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req,
        duration_ms: Some(3_000),
    });
    assert_eq!(p.status(), PlayerStatus::Paused);
    assert!(!h.take().contains(&Command::PlayerPlay { id: 1 }));
}

#[test]
fn an_interruption_reported_after_its_native_pause_still_resumes() {
    let mut h = Harness::new(phone());
    let mut p = h.player(
        1,
        7,
        PlayerOptions {
            resume_after_interruption: true,
            ..PlayerOptions::default()
        },
    );
    h.loaded(&mut p, vec![entry("a")]);
    h.playing(&mut p);
    h.take();

    h.native(NativeEvent::PlayerPaused {
        id: 1,
        position_ms: Some(1_000),
    });
    assert_eq!(p.status(), PlayerStatus::Paused);
    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Began,
        reason: InterruptionReason::OtherApp,
        should_resume: false,
    });
    assert_eq!(interruptions(&p.drain()).len(), 1);
    h.take();
    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Ended,
        reason: InterruptionReason::OtherApp,
        should_resume: true,
    });
    let ended = interruptions(&p.drain());
    assert_eq!(ended.len(), 1);
    assert!(ended[0].resumed);
    assert!(h.take().contains(&Command::PlayerPlay { id: 1 }));
}

#[test]
fn a_command_after_a_native_pause_keeps_a_later_interruption_away() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    h.playing(&mut p);
    h.native(NativeEvent::PlayerPaused {
        id: 1,
        position_ms: Some(1_000),
    });
    h.command(&p, PlayerCommand::Pause);
    p.drain();
    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Began,
        reason: InterruptionReason::OtherApp,
        should_resume: false,
    });
    assert!(interruptions(&p.drain()).is_empty());
}

fn lose_route(h: &mut Harness) {
    h.native(NativeEvent::Route {
        output: RouteOutput::Speaker,
        name: None,
        reason: RouteReason::DeviceRemoved,
        lost: true,
    });
}

#[test]
fn route_loss_cancels_an_autoplay_load_and_a_pending_play() {
    let mut h = Harness::new(phone());
    let p = h.player(1, 7, PlayerOptions::default());
    h.command(
        &p,
        PlayerCommand::SetQueue {
            items: vec![entry("a")],
            start_index: 0,
            autoplay: true,
        },
    );
    let req = h.last_load_req(1);
    lose_route(&mut h);
    h.take();
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req,
        duration_ms: Some(3_000),
    });
    assert_eq!(p.status(), PlayerStatus::Paused);
    assert!(!h.take().contains(&Command::PlayerPlay { id: 1 }));

    let mut q = h.player(2, 7, PlayerOptions::default());
    h.loaded(&mut q, vec![entry("b")]);
    let play = h.command(&q, PlayerCommand::Play);
    h.take();
    lose_route(&mut h);
    assert_eq!(
        replies(&q.drain()),
        vec![(play, Err(AudioErrorCode::Interrupted))]
    );
    assert_eq!(q.status(), PlayerStatus::Paused);
    assert!(h.take().contains(&Command::PlayerPause { id: 2 }));
    assert!(!h.coordinator.players[&2].live);
}

#[test]
fn route_loss_during_a_track_change_does_not_restart_on_the_speaker() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a"), entry("b")]);
    h.playing(&mut p);
    let next = h.command(&p, PlayerCommand::Next);
    let req = h.last_load_req(1);
    lose_route(&mut h);
    h.take();
    h.native(NativeEvent::PlayerLoaded {
        id: 1,
        req,
        duration_ms: Some(3_000),
    });
    assert_eq!(p.status(), PlayerStatus::Paused);
    assert!(!h.take().contains(&Command::PlayerPlay { id: 1 }));
    assert!(replies(&p.drain()).contains(&(
        next,
        Ok(Reply::Loaded {
            duration_ms: Some(3_000),
            index: 1
        })
    )));
}

#[test]
fn an_interruption_ending_while_hidden_waits_for_on_show() {
    let mut h = Harness::new(phone());
    let (tx, _rx) = unbounded_channel();
    h.coordinator.handle(Input::RegisterOwner {
        owner: 7,
        tx,
        visible: true,
    });
    let mut p = h.player(
        1,
        7,
        PlayerOptions {
            resume_after_interruption: true,
            ..PlayerOptions::default()
        },
    );
    h.loaded(&mut p, vec![entry("a")]);
    h.playing(&mut p);
    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Began,
        reason: InterruptionReason::Call,
        should_resume: false,
    });
    h.coordinator.handle(Input::OwnerVisible {
        owner: 7,
        visible: false,
    });
    p.drain();
    h.take();
    h.native(NativeEvent::Interruption {
        phase: InterruptionPhase::Ended,
        reason: InterruptionReason::Call,
        should_resume: true,
    });
    let events = interruptions(&p.drain());
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].phase, InterruptionPhase::Ended);
    assert!(events[0].should_resume && !events[0].resumed);
    assert_eq!(events[1].phase, InterruptionPhase::Began);
    assert_eq!(events[1].reason, InterruptionReason::AppHidden);
    assert!(!h.take().contains(&Command::PlayerPlay { id: 1 }));
    assert_eq!(p.status(), PlayerStatus::Paused);

    h.coordinator.handle(Input::OwnerVisible {
        owner: 7,
        visible: true,
    });
    let shown = interruptions(&p.drain());
    assert_eq!(shown[0].phase, InterruptionPhase::Ended);
    assert_eq!(shown[0].reason, InterruptionReason::AppHidden);
    assert!(shown[0].should_resume);
}

#[test]
fn a_system_pause_before_a_play_starts_settles_it() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    let play = h.command(&p, PlayerCommand::Play);
    h.take();
    h.native(NativeEvent::PlayerPaused {
        id: 1,
        position_ms: Some(0),
    });
    assert_eq!(
        replies(&p.drain()),
        vec![(play, Err(AudioErrorCode::Interrupted))]
    );
    assert!(!h.coordinator.players[&1].live);
    assert_eq!(h.take(), vec![SessionSpec::INACTIVE.command()]);
}

#[test]
fn a_late_pause_confirmation_does_not_cancel_a_newer_play() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    h.playing(&mut p);
    h.command(&p, PlayerCommand::Pause);
    let play = h.command(&p, PlayerCommand::Play);
    p.drain();
    // The confirmation of the pause arrives after the play was issued.
    h.native(NativeEvent::PlayerPaused {
        id: 1,
        position_ms: Some(500),
    });
    assert!(h.coordinator.players[&1].live);
    assert!(replies(&p.drain()).is_empty());
    h.native(NativeEvent::PlayerPlaying {
        id: 1,
        position_ms: Some(500),
    });
    assert_eq!(replies(&p.drain()), vec![(play, Ok(Reply::Done))]);
    assert_eq!(p.status(), PlayerStatus::Playing);
}

#[test]
fn a_repeat_or_an_end_settles_a_pending_seek() {
    let mut h = Harness::new(phone());
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    h.playing(&mut p);
    p.shared.lock().unwrap().repeat = Repeat::One;
    h.command(&p, PlayerCommand::ApplySettings);
    let seek = h.command(&p, PlayerCommand::Seek(9_000));
    let js_native = h.coordinator.players[&1].seek.unwrap().0;
    p.drain();
    h.take();
    h.native(NativeEvent::PlayerEnded { id: 1 });
    assert_eq!(
        replies(&p.drain()),
        vec![(seek, Err(AudioErrorCode::Superseded))]
    );
    let repeat_native = match h.take()[0] {
        Command::PlayerSeek { req, .. } => req,
        _ => panic!("repeat seeks to the start"),
    };
    // The superseded seek answers late and is ignored; the restart's lands.
    h.native(NativeEvent::PlayerSeeked {
        id: 1,
        req: js_native,
        position_ms: 9_000,
    });
    assert_eq!(p.shared.lock().unwrap().position_ms, 0);
    h.native(NativeEvent::PlayerSeeked {
        id: 1,
        req: repeat_native,
        position_ms: 0,
    });
    assert!(h.coordinator.players[&1].seek.is_none());

    p.shared.lock().unwrap().repeat = Repeat::Off;
    h.command(&p, PlayerCommand::ApplySettings);
    let seek = h.command(&p, PlayerCommand::Seek(9_000));
    let js_native = h.coordinator.players[&1].seek.unwrap().0;
    p.drain();
    h.native(NativeEvent::PlayerEnded { id: 1 });
    let events = p.drain();
    assert_eq!(
        replies(&events),
        vec![(seek, Err(AudioErrorCode::Superseded))]
    );
    assert_eq!(p.status(), PlayerStatus::Ended);
    assert!(!p.shared.lock().unwrap().seeking);
    h.native(NativeEvent::PlayerSeeked {
        id: 1,
        req: js_native,
        position_ms: 9_000,
    });
    assert_eq!(p.shared.lock().unwrap().position_ms, 10_000);
}

#[test]
fn a_hidden_owner_cannot_start_voices_or_players() {
    let mut h = Harness::new(phone());
    let (tx, _rx) = unbounded_channel();
    h.coordinator.handle(Input::RegisterOwner {
        owner: 7,
        tx,
        visible: false,
    });
    let (sound_tx, mut events) = unbounded_channel();
    let (reply, _loaded) = oneshot::channel();
    h.coordinator.handle(Input::LoadSound {
        id: 5,
        owner: 7,
        options: SoundOptions {
            focus: Focus::Mix,
            obey_silent_switch: false,
            max_voices: 2,
        },
        path: "/tap.wav".into(),
        tx: sound_tx,
        reply,
    });
    let req = match h.take()[0] {
        Command::SoundLoad { req, .. } => req,
        _ => panic!("load"),
    };
    h.native(NativeEvent::SoundLoaded {
        id: 5,
        req,
        duration_ms: 120,
    });
    h.coordinator.handle(Input::PlayVoice {
        id: 5,
        voice: 1,
        params: VoiceParams {
            volume: 1.0,
            rate: 1.0,
            pan: 0.0,
            looping: false,
        },
    });
    assert_eq!(events.try_recv(), Ok(SoundEvent::VoiceEnded(1)));
    assert!(h.take().is_empty());

    // Registered hidden: no onHide is needed to keep players in the background.
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    let play = h.command(&p, PlayerCommand::Play);
    assert_eq!(
        replies(&p.drain()),
        vec![(play, Err(AudioErrorCode::Hidden))]
    );
    assert!(!h.take().contains(&Command::PlayerPlay { id: 1 }));
}

#[test]
fn media_keys_go_to_what_sounds_else_to_what_last_did() {
    let mut h = Harness::new(phone());
    let owner = |h: &Harness| {
        h.coordinator
            .media_keys()
            .lock()
            .unwrap()
            .owner
            .as_ref()
            .map(|target| target.owner.clone())
    };
    let player = |h: &Harness| {
        h.coordinator
            .media_keys()
            .lock()
            .unwrap()
            .player
            .as_ref()
            .map(|target| target.owner.clone())
    };
    let mut p = h.player(1, 7, PlayerOptions::default());
    h.loaded(&mut p, vec![entry("a")]);
    assert_eq!(
        owner(&h),
        None,
        "a loaded player that never played takes none"
    );
    h.playing(&mut p);
    assert_eq!(owner(&h), Some(MediaOwner::Player(1)));
    // A muted video plays without sounding: it is never reported audible.
    h.take();
    h.native(NativeEvent::Video {
        component_id: "gpu:1/muted".into(),
        playing: false,
    });
    assert_eq!(
        owner(&h),
        Some(MediaOwner::Player(1)),
        "a muted video takes none"
    );
    assert!(
        !h.take().contains(&Command::PlayerPause { id: 1 }),
        "nor the sounding player's focus"
    );
    h.native(NativeEvent::Video {
        component_id: "gpu:1/hero".into(),
        playing: true,
    });
    assert_eq!(owner(&h), Some(MediaOwner::Video("1/hero".into())));
    assert_eq!(
        player(&h),
        Some(MediaOwner::Player(1)),
        "the player that last sounded takes what the video declines"
    );
    h.native(NativeEvent::Video {
        component_id: "gpu:1/hero".into(),
        playing: false,
    });
    assert_eq!(
        owner(&h),
        Some(MediaOwner::Video("1/hero".into())),
        "paused, it still was the last to sound"
    );
    h.native(NativeEvent::Video {
        component_id: "webview-video".into(),
        playing: true,
    });
    assert_eq!(
        owner(&h),
        Some(MediaOwner::Video("1/hero".into())),
        "a WebView's video has its page's own media keys"
    );
    h.native(NativeEvent::Video {
        component_id: "webview-video".into(),
        playing: false,
    });
    h.command(&p, PlayerCommand::Play);
    h.native(NativeEvent::PlayerPlaying {
        id: 1,
        position_ms: Some(0),
    });
    assert_eq!(owner(&h), Some(MediaOwner::Player(1)));
    h.command(&p, PlayerCommand::Dispose);
    assert_eq!(owner(&h), None, "a disposed player gives them back");
    assert_eq!(player(&h), None);
}
