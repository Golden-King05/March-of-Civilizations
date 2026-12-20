//! The sound of the game: its music, and the volumes it is played at.
//!
//! There are two playlists, one for the title screen and one for the campaign, and a track may be on either or both
//! (`assets/music/music.tsv`). A track on both is one file, and when the player goes from the menu into a campaign it
//! is not started again: if what is playing is on the new list too it plays on, and only otherwise does it fade out
//! and a track from the new list fade in. Tracks come in an order shuffled afresh, none twice in a row.
//!
//! Four volumes are kept (`audio.txt` in the data directory): the master, and the music, the sound effects and the
//! interface under it. Only the music has anything to play yet; the others are there for what comes.
//!
//! A machine with no sound device, or a bundle with no music, leaves the game silent and nothing else the worse.

use std::collections::VecDeque;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rodio::{OutputStream, OutputStreamHandle, Sink, Source};

/// How long a track takes to fade in, and the old one to fade out when the list changes.
const FADE_SECONDS: f32 = 1.5;

/// Where in the game the player is, as far as music goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// The menus.
    Title,
    /// A campaign.
    Game,
}

/// One piece of music.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub file: String,
    pub title: String,
    pub composer: String,
    pub performer: String,
    /// On the title screen's list.
    pub on_title: bool,
    /// On the campaign's list.
    pub in_game: bool,
}

impl Track {
    fn plays_in(&self, setting: Setting) -> bool {
        match setting {
            Setting::Title => self.on_title,
            Setting::Game => self.in_game,
        }
    }

    /// The credit, as it is shown.
    pub fn credit(&self) -> String {
        format!(
            "{} \u{2014} {}, {}",
            self.title, self.composer, self.performer
        )
    }
}

/// Reads `music.tsv`: lines of file, title, composer, performer and the lists it is on (`title`, `game`, or both
/// with a comma), separated by tabs. Blank lines and lines beginning with `#` are skipped, and so is a line that has
/// not all five or is on no list.
pub fn parse(text: &str) -> Vec<Track> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t').map(str::trim);
            let file = fields.next()?.to_owned();
            let title = fields.next()?.to_owned();
            let composer = fields.next()?.to_owned();
            let performer = fields.next()?.to_owned();
            let lists = fields.next()?;
            let track = Track {
                file,
                title,
                composer,
                performer,
                on_title: lists.split(',').any(|name| name.trim() == "title"),
                in_game: lists.split(',').any(|name| name.trim() == "game"),
            };
            (!track.file.is_empty() && (track.on_title || track.in_game)).then_some(track)
        })
        .collect()
}

/// The four volumes, each from nothing to one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volumes {
    pub master: f32,
    pub music: f32,
    pub effects: f32,
    pub interface: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            master: 0.8,
            music: 0.7,
            effects: 0.8,
            interface: 0.8,
        }
    }
}

impl Volumes {
    /// What the music is played at: its own volume under the master's.
    pub fn music_gain(self) -> f32 {
        (self.master * self.music).clamp(0.0, 1.0)
    }

    /// Reads saved volumes, `name = percent` a line. What is missing or unreadable stays as by default.
    pub fn parse(text: &str) -> Volumes {
        let mut volumes = Volumes::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let Ok(percent) = value.trim().parse::<f32>() else {
                continue;
            };
            let share = (percent / 100.0).clamp(0.0, 1.0);
            match name.trim() {
                "master" => volumes.master = share,
                "music" => volumes.music = share,
                "effects" => volumes.effects = share,
                "interface" => volumes.interface = share,
                _ => {}
            }
        }
        volumes
    }

    pub fn to_text(self) -> String {
        format!(
            "master = {:.0}\nmusic = {:.0}\neffects = {:.0}\ninterface = {:.0}\n", // no-tr: file format
            self.master * 100.0,
            self.music * 100.0,
            self.effects * 100.0,
            self.interface * 100.0
        )
    }

    fn file() -> Option<PathBuf> {
        moc_core::data_root().map(|root| root.join("audio.txt"))
    }

    /// Reads what is saved in the player's data directory, if anything is.
    pub fn load() -> Volumes {
        Self::file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map_or_else(Volumes::default, |text| Volumes::parse(&text))
    }

    /// Saves them. A failure to is not worth interrupting the game for.
    pub fn save(self) {
        if let Some(path) = Self::file() {
            if let Some(directory) = path.parent() {
                let _ = std::fs::create_dir_all(directory);
            }
            let _ = std::fs::write(path, self.to_text());
        }
    }
}

/// The tracks still to come on a list, in a shuffled order, and the one before so that none comes twice running.
#[derive(Debug, Default)]
struct Queue {
    waiting: VecDeque<usize>,
    last: Option<usize>,
}

impl Queue {
    /// The next of the `candidates` (indexes into the tracks), refilling the queue when it has run out.
    fn next(&mut self, candidates: &[usize], seed: u64) -> Option<usize> {
        // What is waiting may be for the other list, if the player has moved from one to the other.
        self.waiting.retain(|index| candidates.contains(index));
        if self.waiting.is_empty() {
            let mut order = candidates.to_vec();
            shuffle(&mut order, seed);
            // The new round does not begin with the track the last ended on.
            if order.len() > 1 && order.first() == self.last.as_ref() {
                order.rotate_left(1);
            }
            self.waiting = order.into();
        }
        let next = self.waiting.pop_front();
        self.last = next.or(self.last);
        next
    }
}

fn shuffle(items: &mut [usize], mut seed: u64) {
    seed |= 1;
    for index in (1..items.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        items.swap(index, (seed % (index as u64 + 1)) as usize);
    }
}

/// The music player.
pub struct Music {
    folder: PathBuf,
    tracks: Vec<Track>,
    volumes: Volumes,
    queue: Queue,
    /// The output device, opened when first wanted; `None` once it has been found that there is none.
    output: Option<(OutputStream, OutputStreamHandle)>,
    unavailable: bool,
    sink: Option<Sink>,
    playing: Option<usize>,
    setting: Setting,
    /// How far through fading out a track that is leaving, from one (playing) to nothing.
    leaving: Option<f32>,
    clock: Instant,
    last_update: f32,
}

impl Music {
    /// Reads the list from the assets and the volumes from the data directory. Nothing is played yet.
    pub fn load(assets: &Path) -> Self {
        let folder = assets.join("music");
        let tracks = std::fs::read_to_string(folder.join("music.tsv"))
            .map(|text| parse(&text))
            .unwrap_or_default();
        Self {
            folder,
            tracks,
            volumes: Volumes::load(),
            queue: Queue::default(),
            output: None,
            unavailable: false,
            sink: None,
            playing: None,
            setting: Setting::Title,
            leaving: None,
            clock: Instant::now(),
            last_update: 0.0,
        }
    }

    pub fn volumes(&self) -> Volumes {
        self.volumes
    }

    pub fn set_volumes(&mut self, volumes: Volumes) {
        self.volumes = volumes;
        volumes.save();
    }

    /// What is playing now.
    pub fn now_playing(&self) -> Option<&Track> {
        self.playing.and_then(|index| self.tracks.get(index))
    }

    /// Whether there is any music to play at all, and a device to play it on.
    pub fn is_available(&self) -> bool {
        !self.tracks.is_empty() && !self.unavailable
    }

    /// Goes on to the next track of the list.
    pub fn skip(&mut self) {
        if self.sink.is_some() {
            self.leaving = Some(1.0);
        }
    }

    /// Called every frame, with where in the game the player is.
    pub fn update(&mut self, setting: Setting) {
        if self.tracks.is_empty() || self.unavailable {
            return;
        }
        let now = self.clock.elapsed().as_secs_f32();
        let elapsed = (now - self.last_update).clamp(0.0, 0.5);
        self.last_update = now;

        // A new list: what is playing carries on if it is on that list too, and is faded out if it is not.
        if setting != self.setting {
            self.setting = setting;
            if self
                .now_playing()
                .is_some_and(|track| !track.plays_in(setting))
            {
                self.leaving = Some(1.0);
            }
        }

        if let Some(level) = self.leaving {
            let level = level - elapsed / FADE_SECONDS;
            if level <= 0.0 {
                if let Some(sink) = self.sink.take() {
                    sink.stop();
                }
                self.playing = None;
                self.leaving = None;
            } else {
                self.leaving = Some(level);
            }
        }

        // Between tracks: what was playing has finished, or been faded away.
        if self.leaving.is_none() && self.sink.as_ref().is_none_or(|sink| sink.empty()) {
            self.start_next(now);
        }

        if let Some(sink) = &self.sink {
            let fade = self.leaving.unwrap_or(1.0);
            sink.set_volume(self.volumes.music_gain() * fade);
        }
    }

    fn start_next(&mut self, now: f32) {
        let candidates: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| track.plays_in(self.setting))
            .map(|(index, _)| index)
            .collect();
        let seed = (now.to_bits() as u64) ^ (self.clock.elapsed().as_nanos() as u64);
        let Some(index) = self.queue.next(&candidates, seed) else {
            return;
        };
        if self.output.is_none() {
            match OutputStream::try_default() {
                Ok(output) => self.output = Some(output),
                Err(error) => {
                    log::warn!("no sound device, so no music: {error}");
                    self.unavailable = true;
                    return;
                }
            }
        }
        let Some((_, handle)) = &self.output else {
            return;
        };
        let path = self.folder.join(&self.tracks[index].file);
        let source = File::open(&path)
            .map_err(|error| error.to_string())
            .and_then(|file| {
                rodio::Decoder::new(BufReader::new(file)).map_err(|error| error.to_string())
            });
        match (source, Sink::try_new(handle)) {
            (Ok(source), Ok(sink)) => {
                sink.set_volume(self.volumes.music_gain());
                sink.append(source.fade_in(Duration::from_secs_f32(FADE_SECONDS)));
                self.sink = Some(sink);
                self.playing = Some(index);
            }
            (Err(error), _) => {
                // Passed over, to be tried again as the next one on the next frame.
                log::warn!("cannot play {}: {error}", path.display());
                self.playing = None;
                self.sink = None;
            }
            (_, Err(error)) => {
                log::warn!("no sound device, so no music: {error}");
                self.unavailable = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read_a_line_to_a_track() {
        let text = "# file\ttitle\tcomposer\tperformer\tlists\n\
                    a.ogg\tVltava\tSmetana\tCzech National Symphony Orchestra\ttitle,game\n\
                    \n\
                    b.ogg\tAria\tBach\tShelley Katz\ttitle\n\
                    c.ogg\tOverture\tBeethoven\tCzech National Symphony Orchestra\tgame\n\
                    d.ogg\tNowhere\tNobody\tNobody\tnone\n\
                    broken.ogg\tNo performer\n";
        let tracks = parse(text);
        assert_eq!(tracks.len(), 3);
        assert!(tracks[0].on_title && tracks[0].in_game, "on both lists");
        assert!(tracks[1].on_title && !tracks[1].in_game);
        assert!(!tracks[2].on_title && tracks[2].in_game);
        assert_eq!(tracks[1].credit(), "Aria \u{2014} Bach, Shelley Katz");
    }

    #[test]
    fn a_track_on_both_lists_is_one_file() {
        let tracks = parse("a.ogg\tVltava\tSmetana\tOrchestra\ttitle, game\n");
        assert_eq!(tracks.len(), 1);
        assert!(tracks[0].plays_in(Setting::Title));
        assert!(tracks[0].plays_in(Setting::Game));
    }

    #[test]
    fn volumes_are_read_and_written_whole() {
        let saved = Volumes {
            master: 0.5,
            music: 0.25,
            effects: 1.0,
            interface: 0.0,
        };
        assert_eq!(Volumes::parse(&saved.to_text()), saved);
        // What is missing is as by default, and what is out of range is brought in.
        let read = Volumes::parse("music = 900\nnonsense\nmaster = abc\n");
        assert_eq!(read.music, 1.0);
        assert_eq!(read.master, Volumes::default().master);
    }

    #[test]
    fn the_music_is_played_under_the_master() {
        let volumes = Volumes {
            master: 0.5,
            music: 0.5,
            ..Volumes::default()
        };
        assert!((volumes.music_gain() - 0.25).abs() < 1e-6);
        assert_eq!(
            Volumes {
                master: 0.0,
                ..Volumes::default()
            }
            .music_gain(),
            0.0
        );
    }

    #[test]
    fn the_queue_plays_every_track_once_and_never_repeats_across_rounds() {
        let candidates = [3, 5, 8, 9];
        let mut queue = Queue::default();
        let mut previous = None;
        for round in 0..20u64 {
            let mut seen = Vec::new();
            for step in 0..candidates.len() as u64 {
                let next = queue.next(&candidates, round * 7919 + step).unwrap();
                assert_ne!(Some(next), previous, "no track twice running");
                previous = Some(next);
                seen.push(next);
            }
            seen.sort_unstable();
            assert_eq!(seen, candidates.to_vec(), "every track once in a round");
        }
    }

    #[test]
    fn the_queue_follows_the_list_the_player_is_on() {
        let mut queue = Queue::default();
        // Waiting tracks that are not on the new list are dropped rather than played.
        queue.next(&[0, 1, 2], 1);
        let next = queue.next(&[4, 5], 2).unwrap();
        assert!([4, 5].contains(&next));
        assert_eq!(Queue::default().next(&[], 1), None);
    }

    #[test]
    fn the_bundled_lists_share_some_tracks_and_each_have_their_own() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let text = std::fs::read_to_string(assets.join("music/music.tsv")).expect("the music list");
        let tracks = parse(&text);
        let count = |keep: fn(&Track) -> bool| tracks.iter().filter(|track| keep(track)).count();
        assert!(
            count(|track| track.on_title && track.in_game) > 0,
            "some are shared"
        );
        assert!(
            count(|track| track.on_title && !track.in_game) > 0,
            "the title has its own"
        );
        assert!(
            count(|track| !track.on_title && track.in_game) > 0,
            "the game has its own"
        );
        let mut files: Vec<&str> = tracks.iter().map(|track| track.file.as_str()).collect();
        files.sort_unstable();
        files.dedup();
        assert_eq!(
            files.len(),
            tracks.len(),
            "a track is listed once, not once a list"
        );
    }

    #[test]
    fn a_bundled_track_decodes() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let tracks = std::fs::read_to_string(assets.join("music/music.tsv"))
            .map(|text| parse(&text))
            .unwrap_or_default();
        // The music is optional, so a bundle without it is nothing to fail over.
        for track in tracks {
            let file = File::open(assets.join("music").join(&track.file)).unwrap_or_else(|error| {
                panic!("{} is listed but cannot be opened: {error}", track.file)
            });
            let decoder = rodio::Decoder::new(BufReader::new(file))
                .unwrap_or_else(|error| panic!("{} cannot be decoded: {error}", track.file));
            assert!(decoder.sample_rate() >= 22_050, "{}", track.file);
            assert!(decoder.channels() >= 1, "{}", track.file);
        }
    }
}
