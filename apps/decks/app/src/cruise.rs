//! Cruise mode (manual 4844-4883): the playing track plays on with its channel fader fully up,
//! the next deck's fader is at minimum, the crossfader goes to the centre and stays there; the
//! next track of the list is loaded into the opposite deck and starts a few seconds before the
//! current one ends, the channel faders crossing over. Pulling down the playing deck's channel
//! fader starts the transition at once; Fade Out / Fade In cue points set where it happens.

use crate::engine::{Engine, NDECKS};
use crate::grid::CueType;

/// The next track starts this many seconds before the end of the playing one, and the channel
/// faders cross over in that time ("a few seconds", manual 4868-4870: **estimated**).
pub const LEAD_SECS: f64 = 8.0;
/// Pulling the playing deck's channel fader below this starts the transition (**estimated**).
pub const PULL_LEVEL: f32 = 0.7;
/// Transition length when started by pulling the fader or at a Fade Out marker, seconds (**estimated**).
pub const PULL_SECS: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    pub from: usize,
    pub to: usize,
    pub t: f64,
    pub dur: f64,
    from_vol: f32,
}

#[derive(Default, Debug)]
pub struct Cruise {
    pub on: bool,
    /// The deck Cruise is playing.
    pub cur: Option<usize>,
    pub fade: Option<Fade>,
}

/// What Cruise asks the app to do.
#[derive(Debug, PartialEq)]
pub enum Ask {
    /// Load this list entry into this deck.
    Load(usize, usize),
    /// The list is over (Cruise loops playlist off): Cruise switches off.
    End,
}

impl Cruise {
    /// Switch Cruise on: needs a playing track (manual 4874).
    pub fn start(&mut self, eng: &mut Engine) -> Result<usize, &'static str> {
        // the playing deck that is heard most
        let p = (0..NDECKS)
            .filter(|&d| eng.decks[d].playing && eng.decks[d].track.is_some())
            .max_by(|&a, &b| eng.decks[a].volume.total_cmp(&eng.decks[b].volume))
            .ok_or("Cruise needs a playing track: start a track first, then switch Cruise on.")?;
        self.on = true;
        self.cur = Some(p);
        self.fade = None;
        eng.decks[p].volume = 1.0;
        eng.decks[p ^ 1].volume = 0.0;
        eng.xfader = 0.0;
        eng.xf_target = None;
        Ok(p)
    }
    pub fn stop(&mut self) {
        self.on = false;
        self.fade = None;
        self.cur = None;
    }

    /// One user-interface frame of `dt` seconds. `next_of` gives the list entry after a track
    /// (None at the end of the list); `loading[d]` is true while a deck loads.
    pub fn step(&mut self, eng: &mut Engine, dt: f64, next_of: impl Fn(Option<usize>) -> Option<usize>, loading: [bool; NDECKS]) -> Option<Ask> {
        if !self.on {
            return None;
        }
        let Some(p) = self.cur else {
            self.on = false;
            return None;
        };
        // the crossfader stays in the centre (manual 4866)
        eng.xfader = 0.0;
        eng.xf_target = None;
        if let Some(f) = &mut self.fade {
            f.t += dt;
            let k = if f.dur <= 0.0 { 1.0 } else { (f.t / f.dur).clamp(0.0, 1.0) } as f32;
            eng.decks[f.from].volume = f.from_vol * (1.0 - k);
            eng.decks[f.to].volume = k;
            if k >= 1.0 {
                if eng.decks[f.from].playing {
                    eng.decks[f.from].play_why = "Cruise ended its fade";
                }
                eng.decks[f.from].playing = false;
                self.cur = Some(f.to);
                self.fade = None;
            }
            return None;
        }
        let q = p ^ 1;
        let want = next_of(eng.decks[p].lib_idx);
        let ready = want.is_some() && eng.decks[q].lib_idx == want && eng.decks[q].track.is_some() && !eng.decks[q].playing && !eng.decks[q].covered;
        // the next deck waits at minimum
        if !eng.decks[q].playing {
            eng.decks[q].volume = 0.0;
        }
        let d = &eng.decks[p];
        let playing = d.playing && d.track.is_some() && d.remaining_secs() > 0.05;
        if want.is_none() && !playing {
            self.stop();
            return Some(Ask::End);
        }
        // a Fade Out marker ahead sets where the transition starts (manual 4878-4881)
        let sr = d.sr();
        let fade_out = d.cues.iter().filter(|c| c.kind == CueType::FadeOut && c.pos > d.pos - sr * 0.05).map(|c| c.pos).min_by(|a, b| a.total_cmp(b));
        let rem = d.remaining_secs();
        let pulled = d.volume < PULL_LEVEL;
        let (go, dur) = if pulled {
            (true, PULL_SECS)
        } else if !playing {
            (true, 0.5)
        } else if let Some(f) = fade_out {
            ((f - d.pos) <= sr * dt.max(0.001) * d.speed(), PULL_SECS.min(rem.max(0.5)))
        } else {
            (rem <= LEAD_SECS, rem.clamp(0.5, LEAD_SECS))
        };
        if go && ready {
            let from_vol = eng.decks[p].volume;
            let o = &mut eng.decks[q];
            // the next track starts at its Fade In marker if it has one
            if let Some(fi) = o.cues.iter().filter(|c| c.kind == CueType::FadeIn).map(|c| c.pos).min_by(|a, b| a.total_cmp(b)) {
                o.pos = fi;
            }
            o.playing = true;
            o.volume = 0.0;
            self.fade = Some(Fade { from: p, to: q, t: 0.0, dur, from_vol });
            return None;
        }
        // the next track goes into the opposite deck (manual 4867)
        if !ready && !loading[q] && !eng.decks[q].playing {
            if let Some(w) = want {
                return Some(Ask::Load(q, w));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::grid::CuePoint;
    use crate::track::{Track, WAVE_HOP};

    const SR: f64 = 44100.0;
    fn synth(secs: f64) -> Arc<Track> {
        let frames = (secs * SR) as usize;
        Arc::new(Track {
            title: "t".into(),
            artist: "a".into(),
            sr: SR as u32,
            data: vec![0.1; frames * 2],
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / WAVE_HOP + 1],
            key: None,
        })
    }
    fn run(e: &mut Engine, c: &mut Cruise, secs: f64, list: &[usize]) -> Vec<Ask> {
        let mut asks = Vec::new();
        let mut buf = vec![0.0f32; 2 * 441];
        for _ in 0..(secs * 100.0) as usize {
            e.render(&mut buf, 2);
            let next = |cur: Option<usize>| cur.and_then(|c| list.iter().position(|&x| x == c)).and_then(|p| list.get(p + 1).copied());
            if let Some(a) = c.step(e, 0.01, next, [false; NDECKS]) {
                if let Ask::Load(d, i) = a {
                    // the app loads the track at once here
                    e.decks[d].load(synth(60.0), Some(i));
                }
                asks.push(a);
            }
        }
        asks
    }

    #[test]
    fn cruise_follows_the_manual() {
        let mut e = Engine::new(SR as f32);
        e.decks[0].load(synth(60.0), Some(10));
        e.decks[1].load(synth(60.0), Some(99));
        e.xfader = -1.0;
        e.decks[1].volume = 0.8;
        let mut c = Cruise::default();
        // needs a playing track
        assert!(c.start(&mut e).is_err());
        assert!(!c.on);
        e.decks[0].playing = true;
        assert_eq!(c.start(&mut e), Ok(0));
        // faders: playing deck up, next deck down; crossfader to the centre
        assert_eq!((e.decks[0].volume, e.decks[1].volume, e.xfader), (1.0, 0.0, 0.0));
        let list = [10, 11, 12];
        // the next track is loaded into the opposite deck
        let asks = run(&mut e, &mut c, 0.05, &list);
        assert_eq!(asks, vec![Ask::Load(1, 11)]);
        assert!(!e.decks[1].playing);
        // nothing starts long before the end
        e.decks[0].pos = 30.0 * SR;
        run(&mut e, &mut c, 1.0, &list);
        assert!(!e.decks[1].playing && c.fade.is_none());
        // a few seconds before the end the next track starts and the faders cross over
        e.decks[0].pos = (60.0 - LEAD_SECS - 0.5) * SR;
        run(&mut e, &mut c, 1.0, &list);
        assert!(e.decks[1].playing, "next track did not start");
        let f = c.fade.expect("transition");
        assert!(e.decks[1].volume > 0.0 && e.decks[0].volume < 1.0);
        let asks = run(&mut e, &mut c, f.dur + 0.2, &list);
        assert_eq!(c.cur, Some(1));
        assert_eq!((e.decks[0].volume, e.decks[1].volume), (0.0, 1.0));
        assert!(!e.decks[0].playing);
        assert_eq!(e.xfader, 0.0, "the crossfader stays in the centre");
        // after the transition the following track goes into deck A
        assert_eq!(asks, vec![Ask::Load(0, 12)]);
        assert_eq!(e.decks[0].lib_idx, Some(12));
        // pulling down the playing deck's fader starts the transition now; a Fade In marker
        // sets where the next track starts
        e.decks[0].cues.push(CuePoint::new(CueType::FadeIn, 5.0 * SR, 0.0));
        e.decks[1].volume = 0.4;
        run(&mut e, &mut c, 0.05, &list);
        assert!(e.decks[0].playing && c.fade.is_some());
        assert!((e.decks[0].pos - 5.0 * SR).abs() < 0.2 * SR);
        run(&mut e, &mut c, PULL_SECS + 0.2, &list);
        assert_eq!(c.cur, Some(0));
        // the list ends: Cruise stops when the last track has ended
        e.decks[0].pos = 59.99 * SR;
        let asks = run(&mut e, &mut c, 0.5, &list);
        assert!(asks.contains(&Ask::End) && !c.on);
    }

    #[test]
    fn fade_out_marker_starts_the_transition() {
        let mut e = Engine::new(SR as f32);
        e.decks[0].load(synth(60.0), Some(0));
        e.decks[1].load(synth(60.0), Some(1));
        e.decks[0].cues.push(CuePoint::new(CueType::FadeOut, 20.0 * SR, 0.0));
        e.decks[0].playing = true;
        e.decks[0].pos = 19.0 * SR;
        let mut c = Cruise::default();
        c.start(&mut e).unwrap();
        run(&mut e, &mut c, 0.5, &[0, 1]);
        assert!(!e.decks[1].playing, "too early");
        run(&mut e, &mut c, 0.7, &[0, 1]);
        assert!(e.decks[1].playing, "the Fade Out marker did not start the next track");
    }

    /// HV-214 step 6: a 8 s crossfade lasts 8 s of real time at 60, 40 and 10 frames a second.
    #[test]
    fn hv214s6_the_cruise_fade_lasts_the_same_real_time_at_any_frame_rate() {
        use crate::screen_rate::{FrameClock, product_dt};
        use std::time::{Duration, Instant};
        for fps in [60u32, 40, 10] {
            let mut e = Engine::new(SR as f32);
            e.decks[0].load(synth(60.0), Some(1));
            e.decks[1].load(synth(60.0), Some(2));
            e.decks[0].playing = true;
            let mut c = Cruise { on: true, cur: Some(0), fade: Some(Fade { from: 0, to: 1, t: 0.0, dur: 8.0, from_vol: 1.0 }) };
            let (t0, mut clock) = (Instant::now(), FrameClock::default());
            let mut frames = 0u32;
            while c.fade.is_some() && frames < 100 * fps {
                let dt = product_dt(clock.tick(t0 + Duration::from_micros(frames as u64 * 1_000_000 / fps as u64)));
                c.step(&mut e, dt, |_| None, [false; NDECKS]);
                frames += 1;
            }
            let secs = frames as f64 / fps as f64;
            assert!((secs - 8.0).abs() < 0.3, "at {fps} fps an 8 s fade took {secs} s");
        }
    }
}
