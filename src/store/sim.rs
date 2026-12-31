//! The store's life, an hour at a time. Nothing here reads a clock, a disk or the network: the same
//! store with the same films always lives the same way.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub(super) const DAY: i64 = 24;
pub(super) const WEEK: i64 = 7 * DAY;
pub(super) const OPENS: i64 = 12;
pub(super) const CLUBS: usize = 8;
pub(super) const ROUNDS: usize = 2 * (CLUBS - 1);
/// How close a regular has to be to bring other people along.
pub(super) const FRIEND: f64 = 60.0;
const LEAGUES: [&str; 5] = [
    "Strip Mall League",
    "Main Street League",
    "City League",
    "Provincial League",
    "National League",
];
/// What a middling rival rents in a week, league by league.
const LEVEL: [f64; 5] = [175.0, 420.0, 740.0, 1050.0, 1330.0];
const RENT: [i64; 5] = [240, 800, 1900, 3200, 4800];

/// Aisles, by TMDB's genres. The first that fits is where a tape stands.
pub(super) const AISLES: [(&str, &[i64]); 9] = [
    ("Horror", &[27]),
    ("Family", &[10751, 16]),
    ("Science fiction", &[878, 14]),
    ("Crime and mystery", &[80, 9648, 53]),
    ("Action", &[28, 12, 37, 10752]),
    ("Comedy", &[35]),
    ("Romance", &[10749, 10402]),
    ("Documentary", &[99, 36]),
    ("Drama", &[]),
];
pub(super) fn aisle_of(genres: &[i64]) -> usize {
    AISLES
        .iter()
        .position(|(_, ids)| ids.iter().any(|g| genres.contains(g)))
        .unwrap_or(AISLES.len() - 1)
}

/// A film as the lists know it, before anyone buys it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct Film {
    pub id: i64,
    pub title: String,
    pub year: i64,
    pub poster: Option<String>,
    pub genres: Vec<i64>,
    /// How many lists agree on it, and the names of a few.
    pub lists: u32,
    pub on: Vec<String>,
    /// TMDB's score, out of ten.
    pub score: f64,
}
fn mix(id: i64) -> f64 {
    let mut n = (id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    n ^= n >> 29;
    (n % 1000) as f64 / 1000.0
}
impl Film {
    /// How many people want it. Lists that agree count most, then how new it is.
    pub fn appeal(&self, this_year: i64) -> u8 {
        let age = this_year - self.year;
        let new = match age {
            ..=1 => 16.0,
            2..=4 => 9.0,
            5..=12 => 3.0,
            _ => 0.0,
        };
        let score = if self.score > 0.0 {
            (self.score - 6.0) * 6.0
        } else {
            0.0
        };
        (32.0 + f64::from(self.lists.min(9)) * 4.6 + new + score + mix(self.id) * 10.0)
            .clamp(12.0, 99.0) as u8
    }
    /// How much those who want it love it.
    pub fn cult(&self, this_year: i64) -> u8 {
        let age = this_year - self.year;
        let odd = if self.genres.iter().any(|g| [27, 878, 14].contains(g)) {
            20.0
        } else {
            0.0
        };
        let old = if (25..=60).contains(&age) { 22.0 } else { 6.0 };
        let rare = if self.lists <= 2 { 14.0 } else { 0.0 };
        (18.0 + odd + old + rare + mix(self.id + 7) * 22.0).clamp(5.0, 99.0) as u8
    }
    pub fn price(&self, this_year: i64, haggle: u8) -> i64 {
        let a = f64::from(self.appeal(this_year));
        let full = 3.0 + a * a / 210.0 + if this_year - self.year < 2 { 9.0 } else { 0.0 };
        ((full * (1.0 - 0.04 * f64::from(haggle))).round() as i64).max(3)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Tape {
    #[serde(flatten)]
    pub film: Film,
    pub appeal: u8,
    pub cult: u8,
    /// When each copy that is out is due back.
    pub outs: Vec<i64>,
    /// Copies that are back, but still in the bin.
    pub bin: usize,
    pub wear: f64,
    pub rented: u32,
    pub week: u32,
    pub last_week: u32,
    pub earned: i64,
    pub paid: i64,
    pub since: i64,
    /// Someone at home rated it highly, or has watched it.
    pub pick: bool,
    pub seen: bool,
    /// What it earned on the stand by the counter.
    pub fame: u8,
}
/// How many of each film stand on the shelf.
pub(super) const COPIES: usize = 3;
impl Tape {
    pub fn home(&self) -> bool {
        self.outs.len() + self.bin < COPIES
    }
    pub fn worth(&self) -> i64 {
        ((self.paid.max(6) as f64) * 0.55 * (1.0 - self.wear * 0.7)).round() as i64
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Worker {
    pub id: u32,
    pub name: String,
    /// Out of 20, the way scouts write it.
    pub speed: u8,
    pub charm: u8,
    pub care: u8,
    /// The aisle they never stop talking about.
    pub loves: usize,
    pub wage: i64,
    pub mood: f64,
    pub xp: u32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Regular {
    pub name: String,
    pub loves: usize,
    pub bond: f64,
    pub visits: u32,
    pub last: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Wish {
    pub film: Film,
    pub who: String,
    pub until: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Club {
    pub name: String,
    pub strength: f64,
    pub won: u32,
    pub drawn: u32,
    pub lost: u32,
    pub rentals: u32,
}
impl Club {
    pub fn points(&self) -> u32 {
        self.won * 3 + self.drawn
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct League {
    pub tier: usize,
    pub season: u32,
    pub round: usize,
    /// What everyone will have rented by the end of this week.
    pub due: Vec<u32>,
    /// The first is yours.
    pub clubs: Vec<Club>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Report {
    pub week: i64,
    pub rentals: u32,
    pub takings: i64,
    pub costs: i64,
    pub turned: u32,
    pub rival: String,
    pub theirs: u32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Mail {
    pub id: u32,
    pub hour: i64,
    pub from: String,
    pub title: String,
    pub text: String,
    pub choices: Vec<Choice>,
    pub chosen: Option<usize>,
    pub until: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Choice {
    pub text: String,
    pub cash: i64,
    pub rep: f64,
    pub xp: i64,
    /// Days of extra visitors, or of fewer when it is below zero.
    pub buzz: i64,
    pub after: String,
    /// What else it does: "tapes", "raise", "sulk", "lose".
    pub does: String,
    pub about: i64,
}
/// The film someone brought in this week. It has the stand by the counter to itself.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Mine {
    pub film: Film,
    /// How it will go down, from 0 to 1. Nobody knows this until the week is over.
    pub luck: f64,
    pub since: i64,
    /// When each copy that is out comes back.
    pub out: Vec<i64>,
    pub rented: u32,
    /// Everything that left the store meanwhile.
    pub all: u32,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Verdict {
    Smash,
    Hit,
    #[default]
    Steady,
    Flop,
}
/// How a film someone brought in turned out.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Past {
    pub id: i64,
    pub title: String,
    pub poster: Option<String>,
    pub verdict: Verdict,
    pub rented: u32,
    pub week: i64,
}
/// Someone on the floor who wants to be told what to watch.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Ask {
    pub id: u32,
    pub who: String,
    pub loves: usize,
    /// "old", "new", "loved" or "odd".
    pub mood: String,
    pub options: Vec<i64>,
}
/// Somebody who left with a tape in the last hour, for whoever is watching.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Visit {
    pub who: String,
    pub id: i64,
}
/// Paint, carpet, lights, posters and things to put in the room.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Look {
    pub walls: String,
    pub carpet: String,
    pub sign: String,
    pub posters: Vec<i64>,
    pub owned: Vec<String>,
}
pub(super) const FRAMES: usize = 6;
impl Default for Look {
    fn default() -> Self {
        Self {
            walls: "midnight".into(),
            carpet: "checker".into(),
            sign: "candy".into(),
            posters: vec![0; FRAMES],
            owned: Vec::new(),
        }
    }
}
/// What it is for, its name, what it is called and what it costs. The first of each kind is there from the start.
pub(super) const DECOR: [(&str, &str, &str, i64); 21] = [
    ("walls", "midnight", "Midnight blue", 0),
    ("walls", "teal", "Teal", 60),
    ("walls", "berry", "Berry", 60),
    ("walls", "mustard", "Mustard", 60),
    ("walls", "forest", "Forest", 60),
    ("walls", "brick", "Brick red", 60),
    ("carpet", "checker", "Checkerboard", 0),
    ("carpet", "arcade", "Arcade carpet", 90),
    ("carpet", "stars", "Night sky", 90),
    ("carpet", "waves", "Waves", 90),
    ("carpet", "plain", "Red carpet", 40),
    ("sign", "candy", "Pink and amber", 0),
    ("sign", "ice", "Ice blue and white", 80),
    ("sign", "slime", "Green and violet", 80),
    ("sign", "fire", "Red and orange", 80),
    ("thing", "arcade", "Arcade cabinet", 240),
    ("thing", "couch", "Couch", 130),
    ("thing", "plants", "Plants", 50),
    ("thing", "gumball", "Gumball machine", 70),
    ("thing", "lights", "String lights", 90),
    ("thing", "cutout", "Cardboard hero", 110),
];

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Skill {
    #[default]
    Taste,
    Haggle,
    Charm,
    Hustle,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Me {
    pub xp: i64,
    pub taste: u8,
    pub haggle: u8,
    pub charm: u8,
    pub hustle: u8,
}
/// Level 2 takes 100, level 3 another 150, and so on.
pub(super) fn level(xp: i64) -> (i64, i64, i64) {
    let (mut n, mut left, mut need) = (1, xp.max(0), 100);
    while left >= need {
        left -= need;
        n += 1;
        need += 50;
    }
    (n, left, need)
}
impl Me {
    pub fn points(&self) -> i64 {
        level(self.xp).0
            - 1
            - i64::from(self.taste)
            - i64::from(self.haggle)
            - i64::from(self.charm)
            - i64::from(self.hustle)
    }
}
pub(super) const EXTRAS: [(&str, &str, &str, i64); 8] = [
    (
        "shelves",
        "More shelves",
        "Room for 40 more tapes. Can be bought again.",
        140,
    ),
    (
        "popcorn",
        "Popcorn machine",
        "A third of renters buy some",
        160,
    ),
    ("sign", "Bigger sign", "A quarter more people come in", 260),
    (
        "rewinder",
        "Turbo rewinder",
        "Returns are back on the shelf sooner",
        120,
    ),
    (
        "chairs",
        "Comfy chairs",
        "People wait longer, and mind less",
        150,
    ),
    (
        "sneakers",
        "New sneakers",
        "You walk faster in the store",
        60,
    ),
    ("bag", "Bigger bag", "You carry four tapes", 60),
    (
        "computer",
        "A computer",
        "Staff find things faster, and late fees are never forgotten",
        420,
    ),
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Store {
    pub name: String,
    pub hour: i64,
    pub seed: u64,
    pub cash: i64,
    pub rep: f64,
    pub me: Me,
    pub tapes: Vec<Tape>,
    pub staff: Vec<Worker>,
    pub applicants: Vec<Worker>,
    pub regulars: Vec<Regular>,
    pub wishes: Vec<Wish>,
    /// The list in the window, and what is on it.
    pub window: Option<String>,
    pub window_name: String,
    pub window_films: Vec<i64>,
    pub window_since: i64,
    pub price_new: i64,
    pub price_old: i64,
    pub extras: Vec<String>,
    pub league: League,
    pub this_week: Report,
    pub weeks: Vec<Report>,
    pub mail: Vec<Mail>,
    /// The last things that happened, newest last.
    pub ticker: Vec<(i64, String)>,
    pub buzz_until: i64,
    pub slump_until: i64,
    pub last_shift: i64,
    pub ids: u32,
    pub this_year: i64,
    pub trophies: Vec<String>,
    /// Films somebody is clearing out today, at half price.
    pub deals: Vec<i64>,
    pub goals: Vec<String>,
    /// What this household has already been given experience for.
    pub credited_seen: u32,
    pub credited_rated: u32,
    pub mine: Option<Mine>,
    pub brought: Vec<Past>,
    /// The week someone last brought a film, counted from one.
    pub brought_week: i64,
    /// An aisle everyone is on about, and until when.
    pub craze: Option<(usize, i64)>,
    pub ask: Option<Ask>,
    /// In real time, so there is always someone to talk to.
    pub asked_at: i64,
    pub advised: (i64, u32),
    pub visits: Vec<Visit>,
    pub look: Look,
}

#[rustfmt::skip]
const FIRST: [&str; 40] = [
    "Dana", "Marcus", "Priya", "Gus", "Yolanda", "Theo", "Ingrid", "Rafael", "Mei", "Otis", "Sasha", "Bruno",
    "Lorraine", "Kofi", "Wanda", "Desmond", "Faye", "Hugo", "Nadia", "Walt", "Tamika", "Pierre", "Agnes",
    "Joon", "Carmen", "Milo", "Beatrix", "Rashid", "Colette", "Vern", "Imani", "Stellan", "Roxanne", "Elio",
    "Maude", "Cyrus", "Junie", "Tobias", "Opal", "Dmitri",
];
#[rustfmt::skip]
const LAST: [&str; 40] = [
    "Kowalczyk", "Bright", "Okafor", "Tremblay", "Pike", "Venkat", "Sorensen", "Delgado", "Finch", "Moreau",
    "Abara", "Lund", "Castellano", "Quill", "Nakagawa", "Bell", "Ostrowski", "Haddad", "Farrow", "Mbeki",
    "Grady", "Lindqvist", "Paredes", "Winslow", "Choi", "Barlow", "Ferreira", "Stone", "Yilmaz", "Crane",
    "Dubois", "Marsh", "Petrov", "Hollis", "Singh", "Vance", "Romero", "Thistle", "Adeyemi", "Gale",
];
#[rustfmt::skip]
const RIVALS: [&str; 40] = [
    "Rewind Kingdom", "Tape Town", "Midnight Movies", "Be Kind Video", "The Flick Shack", "Reel Cheap",
    "Captain Cassette", "Plaza Video", "Tracking Error", "Hi-Fi Harbour", "Tapes and Bait", "Double Feature",
    "Popcorn Palace", "Aisle Nine", "Late Fee Larry’s", "Static", "Couch Commander", "Pause",
    "Director’s Cut", "Video Hut 2", "Lake Street Video", "Night Owl Rentals", "Picture Barn",
    "The Back Room", "Eject", "Clamshell", "Letterbox and Co", "Slow Motion", "Freeze Frame",
    "Drive-In Again", "Matinee Mart", "Fast Forward", "Third Reel", "Sprocket", "The Long Take", "Smash Cut",
    "Final Reel", "Wide Shot", "Cold Open", "Post Credits",
];

fn suits(f: &Film, mood: &str) -> bool {
    match mood {
        "old" => f.year < 1988,
        "new" => f.year >= 2012,
        "loved" => f.lists >= 6,
        "odd" => f.lists <= 1,
        _ => false,
    }
}
/// Things worth doing, and what they teach.
pub(super) const GOALS: [(&str, &str, i64); 15] = [
    ("open", "Open a store", 20),
    ("brought", "Bring in a film of your own", 30),
    ("advice", "Find somebody exactly the right film", 30),
    ("wish", "Get a film a regular asked for", 40),
    ("hire", "Hire someone", 30),
    ("shift", "Work a shift behind the counter", 40),
    ("tapes100", "Own 100 tapes", 60),
    ("week200", "Rent out 200 tapes in a week", 60),
    ("worn", "Wear a tape out", 40),
    ("friend", "Make a friend of a regular", 60),
    ("loved", "Be known all over town", 100),
    ("smash", "Bring in a smash", 120),
    ("up", "Go up a league", 120),
    ("week1000", "Rent out 1,000 tapes in a week", 200),
    ("top", "Win the National League", 400),
];

impl Store {
    pub fn open(name: &str, seed: u64, this_year: i64, first: Vec<Film>) -> Self {
        let mut s = Self {
            name: name.into(),
            seed: seed | 1,
            hour: OPENS - 2,
            cash: 260,
            rep: 30.0,
            price_new: 4,
            price_old: 3,
            this_year,
            last_shift: -DAY,
            ..Self::default()
        };
        for f in first {
            s.shelve(f, 0);
        }
        s.league.season = 1;
        s.league.clubs = s.clubs(0);
        s.week_starts();
        for _ in 0..3 {
            s.meet();
        }
        s.applicants = (0..3).map(|_| s.applicant()).collect();
        s.post(
            "The landlord",
            "Here are your keys",
            &format!(
                "Rent is ${} a week, and the first week is free. The doors open at noon and close at midnight, whether you are here or not. An hour in the store takes two and a half minutes.",
                RENT[0]
            ),
            vec![],
        );
        s
    }
    // ---- Chance ----
    fn roll(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.roll() * n as f64) as usize).min(n.saturating_sub(1))
    }
    fn name(&mut self) -> String {
        format!(
            "{} {}",
            FIRST[self.below(FIRST.len())],
            LAST[self.below(LAST.len())]
        )
    }
    fn id(&mut self) -> u32 {
        self.ids += 1;
        self.ids
    }
    // ---- Small things ----
    pub fn day(&self) -> i64 {
        self.hour / DAY
    }
    pub fn week(&self) -> i64 {
        self.hour / WEEK
    }
    pub fn is_open(&self) -> bool {
        self.hour.rem_euclid(DAY) >= OPENS
    }
    pub fn has(&self, extra: &str) -> bool {
        self.extras.iter().any(|e| e == extra)
    }
    pub fn space(&self) -> usize {
        60 + 40 * self.extras.iter().filter(|e| *e == "shelves").count()
    }
    pub fn rent(&self) -> i64 {
        RENT[self.league.tier] + 18 * self.extras.iter().filter(|e| *e == "shelves").count() as i64
    }
    pub fn wages(&self) -> i64 {
        self.staff.iter().map(|w| w.wage).sum()
    }
    pub fn league_name(&self) -> &'static str {
        LEAGUES[self.league.tier]
    }
    fn say(&mut self, text: String) {
        self.ticker.push((self.hour, text));
        if self.ticker.len() > 60 {
            self.ticker.remove(0);
        }
    }
    fn post(&mut self, from: &str, title: &str, text: &str, choices: Vec<Choice>) {
        let id = self.id();
        let hour = self.hour;
        self.mail.push(Mail {
            id,
            hour,
            from: from.into(),
            title: title.into(),
            text: text.into(),
            choices,
            chosen: None,
            until: hour + 3 * DAY,
        });
        while self.mail.len() > 40 {
            let at = self
                .mail
                .iter()
                .position(|m| m.choices.is_empty() || m.chosen.is_some())
                .unwrap_or(0);
            self.mail.remove(at);
        }
    }
    fn renown(&mut self, by: f64) {
        self.rep = (self.rep + by).clamp(2.0, 100.0);
    }
    fn reached(&self, goal: &str) -> bool {
        match goal {
            "open" => true,
            "brought" => self.brought_week > 0,
            "smash" => self.brought.iter().any(|p| p.verdict == Verdict::Smash),
            "hire" => !self.staff.is_empty(),
            "shift" => self.last_shift >= 0,
            "tapes100" => self.tapes.len() >= 100,
            "week200" => self.this_week.rentals >= 200,
            "week1000" => self.this_week.rentals >= 1000,
            "friend" => self.regulars.iter().any(|r| r.bond >= FRIEND),
            "loved" => self.rep >= 90.0,
            "up" => self.league.tier > 0,
            "top" => self.trophies.iter().any(|t| t.starts_with(LEAGUES[4])),
            _ => false,
        }
    }
    fn reach(&mut self, goal: &str) {
        if let Some(g) = GOALS.iter().find(|g| g.0 == goal)
            && !self.goals.iter().any(|d| d == goal)
        {
            self.goals.push(goal.into());
            self.say(format!("Done: {}", g.1.to_lowercase()));
            self.learn(g.2);
        }
    }
    pub fn goals(&mut self) {
        for g in GOALS {
            if self.reached(g.0) {
                self.reach(g.0);
            }
        }
    }
    pub fn learn(&mut self, xp: i64) {
        let was = level(self.me.xp).0;
        self.me.xp += xp;
        let now = level(self.me.xp).0;
        if now > was {
            self.post(
                "You",
                &format!("You are a level {now} manager"),
                "There is a skill point to spend.",
                vec![],
            );
        }
    }
    pub fn shelve(&mut self, film: Film, paid: i64) {
        let (appeal, cult, since) = (
            film.appeal(self.this_year),
            film.cult(self.this_year),
            self.hour,
        );
        self.tapes.push(Tape {
            film,
            appeal,
            cult,
            paid,
            since,
            ..Tape::default()
        });
    }
    fn applicant(&mut self) -> Worker {
        let base = 4.0 + self.league.tier as f64 * 2.2 + self.rep / 25.0;
        let mut stat = || (base + self.roll() * 8.0).clamp(1.0, 20.0) as u8;
        let (speed, charm, care) = (stat(), stat(), stat());
        let sum = i64::from(speed) + i64::from(charm) + i64::from(care);
        Worker {
            id: self.id(),
            name: self.name(),
            speed,
            charm,
            care,
            loves: self.below(AISLES.len()),
            wage: (3 + sum / 4) * (2 + self.league.tier as i64) / 2,
            mood: 70.0,
            xp: 0,
        }
    }
    fn meet(&mut self) {
        let name = self.name();
        let loves = self.below(AISLES.len());
        self.regulars.push(Regular {
            name,
            loves,
            bond: 20.0,
            ..Regular::default()
        });
    }
    fn clubs(&mut self, tier: usize) -> Vec<Club> {
        let mut all = vec![Club {
            name: self.name.clone(),
            ..Club::default()
        }];
        let start = tier * 8 + self.below(8);
        for n in 0..CLUBS - 1 {
            let strength = LEVEL[tier] * (0.72 + 0.09 * n as f64 + self.roll() * 0.06);
            all.push(Club {
                name: RIVALS[(start + n * 3 + tier) % RIVALS.len()].into(),
                strength,
                ..Club::default()
            });
        }
        all
    }
    /// Who meets whom in a round. Everyone meets everyone twice.
    pub fn pairs(round: usize) -> Vec<(usize, usize)> {
        let n = CLUBS;
        let r = round % (n - 1);
        // The first stays put and the others go around the table.
        let seat = |k: usize| if k == 0 { 0 } else { (k - 1 + r) % (n - 1) + 1 };
        (0..n / 2).map(|k| (seat(k), seat(n - 1 - k))).collect()
    }
    pub fn rival(&self) -> usize {
        Self::pairs(self.league.round)
            .into_iter()
            .find_map(|(a, b)| match (a, b) {
                (0, x) | (x, 0) => Some(x),
                _ => None,
            })
            .unwrap_or(1)
    }
    /// Your place in the table, from first.
    pub fn table(&self) -> Vec<usize> {
        let c = &self.league.clubs;
        let mut order: Vec<usize> = (0..c.len()).collect();
        order.sort_by_key(|&n| std::cmp::Reverse((c[n].points(), c[n].rentals, n == 0)));
        order
    }

    // ---- An hour ----
    pub fn tick(&mut self, pool: &[Film]) {
        self.hour += 1;
        self.visits.clear();
        let clock = self.hour.rem_euclid(DAY);
        self.returns();
        if clock >= OPENS {
            self.visitors(clock);
        }
        if clock == 0 {
            self.ask = None;
            self.night(pool);
        }
        if self
            .mine
            .as_ref()
            .is_some_and(|m| self.hour >= m.since + WEEK)
        {
            self.verdict();
        }
        self.goals();
        if self.hour % WEEK == 0 {
            self.week_ends();
        }
    }
    fn returns(&mut self) {
        let hour = self.hour;
        let sharp = self.has("computer");
        let mut late = Vec::new();
        for n in 0..self.tapes.len() {
            for k in (0..self.tapes[n].outs.len()).rev() {
                if self.tapes[n].outs[k] > hour {
                    continue;
                }
                // Now and then somebody forgets.
                if self.roll() < 0.05 {
                    self.tapes[n].outs[k] = hour + DAY;
                    if sharp || self.roll() < 0.6 {
                        late.push(self.tapes[n].film.title.clone());
                    }
                    continue;
                }
                self.tapes[n].outs.swap_remove(k);
                self.tapes[n].bin += 1;
            }
        }
        for title in late {
            self.cash += 2;
            self.this_week.takings += 2;
            self.say(format!("{title} is late. $2 more."));
        }
        // Somebody has to rewind them.
        let mut hands = 4.0
            + self
                .staff
                .iter()
                .map(|w| f64::from(w.care) / 6.0)
                .sum::<f64>();
        if self.has("rewinder") {
            hands *= 1.8;
        }
        let mut hands = hands.round() as usize;
        for t in &mut self.tapes {
            if hands == 0 {
                break;
            }
            let done = t.bin.min(hands);
            t.bin -= done;
            hands -= done;
        }
    }
    /// How much someone who loves an aisle wants this tape.
    fn pull(&self, t: &Tape, loves: usize) -> f64 {
        let mut p = f64::from(t.appeal);
        if aisle_of(&t.film.genres) == loves {
            p += 14.0 + f64::from(t.cult) * 0.28;
        }
        if self.window_films.contains(&t.film.id) {
            p += 16.0;
        }
        if t.pick {
            p += 16.0;
        } else if t.seen {
            p += 6.0;
        }
        if self.hour - t.since < 7 * DAY {
            p += 10.0;
        }
        p += f64::from(t.fame);
        if let Some((aisle, until)) = self.craze
            && self.hour < until
            && aisle == aisle_of(&t.film.genres)
        {
            p += 14.0;
        }
        // Everybody has seen it by now.
        p - t.wear * 26.0 - f64::from(t.week.min(12)) * 2.2
    }
    fn best(&mut self, loves: usize) -> Option<usize> {
        let here: Vec<usize> = (0..self.tapes.len())
            .filter(|&n| self.tapes[n].home())
            .collect();
        if here.is_empty() {
            return None;
        }
        // People look at a few boxes, not at all of them.
        let looks = 7 + usize::from(self.me.taste);
        let seen: Vec<usize> = (0..looks).map(|_| here[self.below(here.len())]).collect();
        seen.into_iter().max_by(|&a, &b| {
            self.pull(&self.tapes[a], loves)
                .total_cmp(&self.pull(&self.tapes[b], loves))
        })
    }
    fn is_new(&self, t: &Tape) -> bool {
        self.this_year - t.film.year < 2 || self.hour - t.since < 5 * DAY
    }
    fn rent_out(&mut self, n: usize, who: &str) {
        let price = if self.is_new(&self.tapes[n]) {
            self.price_new
        } else {
            self.price_old
        };
        let mut paid = price;
        if self.has("popcorn") && self.roll() < 0.34 {
            paid += 2;
        }
        let back = self.hour + 9 + (self.roll() * 26.0) as i64;
        let t = &mut self.tapes[n];
        t.outs.push(back);
        t.rented += 1;
        t.week += 1;
        t.earned += paid;
        t.wear = (t.wear + 0.002).min(1.0);
        let title = t.film.title.clone();
        self.cash += paid;
        self.this_week.rentals += 1;
        self.this_week.takings += paid;
        let id = self.tapes[n].film.id;
        self.went(who, id, &title);
    }
    fn went(&mut self, who: &str, id: i64, title: &str) {
        if let Some(m) = &mut self.mine {
            m.all += 1;
        }
        self.visits.push(Visit {
            who: who.into(),
            id,
        });
        self.say(format!("{who} rented {title}"));
    }
    /// Some take what stands by the counter.
    fn stand(&mut self, loves: usize, who: &str) -> bool {
        let (hour, chance, copies) = (self.hour, self.roll(), 6 + self.league.tier * 5);
        let price = self.price_new;
        let Some(m) = &mut self.mine else {
            return false;
        };
        m.out.retain(|due| *due > hour);
        let fits = if aisle_of(&m.film.genres) == loves {
            1.9
        } else {
            0.85
        };
        if m.out.len() >= copies || chance > m.luck * 0.17 * fits {
            return false;
        }
        m.out.push(hour + 20);
        m.rented += 1;
        let (id, title) = (m.film.id, m.film.title.clone());
        self.cash += price;
        self.this_week.rentals += 1;
        self.this_week.takings += price;
        self.went(who, id, &title);
        true
    }
    pub fn can_bring(&self) -> bool {
        self.mine.is_none() && self.brought_week <= self.week()
    }
    /// How sure a film is, from what anyone can see: its lists, and what the regulars like.
    fn odds(&self, film: &Film, halves: Option<i64>, seen: bool) -> (f64, f64) {
        let known = f64::from(film.lists.min(8));
        let love = match halves {
            Some(h) if h >= 10 => 0.2,
            Some(h) if h >= 8 => 0.13,
            Some(h) if h >= 6 => 0.05,
            Some(_) => -0.1,
            None if seen => 0.05,
            None => 0.0,
        };
        let fans = self
            .regulars
            .iter()
            .filter(|r| r.loves == aisle_of(&film.genres))
            .count()
            .min(3) as f64;
        (
            0.3 + love + fans * 0.05 + known * 0.012,
            0.26 + (8.0 - known) * 0.045,
        )
    }
    /// What to expect of it, in one word.
    pub fn hunch(&self, film: &Film, halves: Option<i64>, seen: bool) -> &'static str {
        let (middle, spread) = self.odds(film, halves, seen);
        match (middle, spread) {
            (_, s) if s > 0.5 => "Long shot",
            (m, _) if m >= 0.5 => "Good bet",
            (m, _) if m < 0.3 => "Hard sell",
            _ => "Could go either way",
        }
    }
    pub fn bring(&mut self, film: Film, halves: Option<i64>, seen: bool) -> bool {
        if !self.can_bring() {
            return false;
        }
        let (middle, spread) = self.odds(&film, halves, seen);
        // Two rolls, so the ends are rarer than the middle.
        let swing = self.roll() + self.roll() - 1.0;
        self.say(format!("{} went on the stand", film.title));
        self.brought_week = self.week() + 1;
        self.mine = Some(Mine {
            luck: (middle + swing * spread).clamp(0.02, 1.0),
            film,
            since: self.hour,
            ..Mine::default()
        });
        true
    }
    fn verdict(&mut self) {
        let Some(m) = self.mine.take() else { return };
        let share = f64::from(m.rented) / f64::from(m.all.max(1));
        let verdict = match share {
            s if s > 0.135 => Verdict::Smash,
            s if s > 0.092 => Verdict::Hit,
            s if s > 0.052 => Verdict::Steady,
            _ => Verdict::Flop,
        };
        let (title, aisle) = (m.film.title.clone(), aisle_of(&m.film.genres));
        let rival = self.league.clubs[self.rival()].name.clone();
        let went = format!("It went out {} times.", m.rented);
        let (fame, head, text) = match verdict {
            Verdict::Smash => {
                self.renown(6.0);
                self.learn(150);
                self.craze = Some((aisle, self.hour + 10 * DAY));
                self.buzz_until = self.buzz_until.max(self.hour) + 3 * DAY;
                (
                    24,
                    format!("{title} is a smash"),
                    format!(
                        "{went} People ask for it by name, and for anything else from {}.",
                        AISLES[aisle].0.to_lowercase()
                    ),
                )
            }
            Verdict::Hit => {
                self.renown(3.0);
                self.learn(70);
                (
                    14,
                    format!("{title} is a hit"),
                    format!("{went} It keeps a good spot on the shelf."),
                )
            }
            Verdict::Steady => {
                self.learn(25);
                (4, format!("{title} did fine"), went)
            }
            Verdict::Flop => {
                self.learn(10);
                (
                    0,
                    format!("{title} flopped"),
                    format!("{went} {rival} put a sign in the window: “We don’t have it either.”"),
                )
            }
        };
        self.post("By the counter", &head, &text, vec![]);
        self.brought.push(Past {
            id: m.film.id,
            title,
            poster: m.film.poster.clone(),
            verdict,
            rented: m.rented,
            week: self.week(),
        });
        if self.brought.len() > 60 {
            self.brought.remove(0);
        }
        let id = m.film.id;
        if self.tapes.iter().all(|t| t.film.id != id) {
            self.shelve(m.film, 0);
        }
        if let Some(t) = self.tapes.iter_mut().find(|t| t.film.id == id) {
            t.fame = t.fame.max(fame);
        }
    }
    /// How well a tape answers what somebody asked for. Three is just right.
    fn answers_to(&self, id: i64, loves: usize, mood: &str) -> u8 {
        let Some(t) = self.tapes.iter().find(|t| t.film.id == id) else {
            return 0;
        };
        let aisle = if aisle_of(&t.film.genres) == loves {
            2
        } else {
            0
        };
        aisle + u8::from(suits(&t.film, mood))
    }
    /// Somebody comes up to you. There is always one right answer, and two that aren't.
    pub fn wonder(&mut self) {
        if self.ask.is_some() || !self.is_open() {
            return;
        }
        let here: Vec<Film> = self
            .tapes
            .iter()
            .filter(|t| t.home())
            .map(|t| t.film.clone())
            .collect();
        if here.len() < 6 {
            return;
        }
        for _ in 0..12 {
            let right = here[self.below(here.len())].clone();
            let loves = aisle_of(&right.genres);
            let moods: Vec<&str> = ["old", "new", "loved", "odd"]
                .into_iter()
                .filter(|m| suits(&right, m))
                .collect();
            if moods.is_empty() {
                continue;
            }
            let mood = moods[self.below(moods.len())];
            let mut others: Vec<i64> = here
                .iter()
                .filter(|f| f.id != right.id && self.answers_to(f.id, loves, mood) < 3)
                .map(|f| f.id)
                .collect();
            if others.len() < 2 {
                continue;
            }
            // One that nearly fits makes it a question.
            others.sort_by_key(|id| std::cmp::Reverse(self.answers_to(*id, loves, mood)));
            let near = others[self.below(others.len().min(4))];
            others.retain(|id| *id != near);
            let other = others[self.below(others.len())];
            let mut options = vec![near, other];
            let at = self.below(3);
            options.insert(at, right.id);
            let regular = self.roll() < 0.35 && self.regulars.iter().any(|r| r.loves == loves);
            let who = if regular {
                self.regulars
                    .iter()
                    .find(|r| r.loves == loves)
                    .map(|r| r.name.clone())
                    .unwrap_or_default()
            } else {
                self.name()
            };
            self.ask = Some(Ask {
                id: self.id(),
                who,
                loves,
                mood: mood.into(),
                options,
            });
            return;
        }
    }
    /// Three when it was just right, down to nothing.
    pub fn advise(&mut self, ask: u32, id: i64) -> Option<u8> {
        let a = self
            .ask
            .clone()
            .filter(|a| a.id == ask && a.options.contains(&id))?;
        let n = self
            .tapes
            .iter()
            .position(|t| t.film.id == id && t.home())?;
        let fit = self.answers_to(id, a.loves, &a.mood);
        self.ask = None;
        let day = self.day();
        if self.advised.0 != day {
            self.advised = (day, 0);
        }
        self.advised.1 += 1;
        // After a dozen a day it is only nice to do.
        let fresh = self.advised.1 <= 12;
        if fit > 0 {
            self.rent_out(n, &a.who);
        }
        if fresh {
            self.renown([-0.8, 0.0, 0.4, 1.2][usize::from(fit)]);
            self.learn([1, 3, 6, 14][usize::from(fit)]);
        }
        if fit == 3 {
            self.reach("advice");
            if let Some(r) = self.regulars.iter_mut().find(|r| r.name == a.who) {
                r.bond = (r.bond + 8.0).min(100.0);
            }
        }
        Some(fit)
    }
    pub fn decorate(&mut self, kind: &str, name: &str) -> bool {
        let Some(d) = DECOR.iter().find(|d| d.0 == kind && d.1 == name) else {
            return false;
        };
        let key = format!("{kind}:{name}");
        if d.3 > 0 && !self.look.owned.contains(&key) {
            if self.cash < d.3 {
                return false;
            }
            self.cash -= d.3;
            self.this_week.costs += d.3;
            self.look.owned.push(key);
            self.renown(if kind == "thing" { 2.0 } else { 1.0 });
        }
        match kind {
            "walls" => self.look.walls = name.into(),
            "carpet" => self.look.carpet = name.into(),
            "sign" => self.look.sign = name.into(),
            _ => {}
        }
        true
    }
    pub fn hang(&mut self, frame: usize, id: i64) -> bool {
        if frame >= FRAMES || id != 0 && self.tapes.iter().all(|t| t.film.id != id) {
            return false;
        }
        self.look.posters.resize(FRAMES, 0);
        self.look.posters[frame] = id;
        true
    }
    fn fussy(&self, t: &Tape) -> f64 {
        let price = if self.is_new(t) {
            self.price_new - 4
        } else {
            self.price_old - 3
        };
        46.0 + price as f64 * 9.0 - f64::from(self.me.charm) * 2.0
    }
    fn visitors(&mut self, clock: i64) {
        const BUSY: [f64; 12] = [0.4, 0.5, 0.5, 0.7, 1.0, 1.3, 1.6, 1.9, 1.7, 1.2, 0.7, 0.4];
        const DAYS: [f64; 7] = [0.7, 0.75, 0.85, 1.0, 1.6, 1.7, 1.1];
        let mut crowd = (0.55 + self.rep * 0.03)
            * (1.0 + self.league.tier as f64 * 0.55)
            * BUSY[(clock - OPENS) as usize]
            * DAYS[self.day().rem_euclid(7) as usize]
            * (1.0 + 0.07 * f64::from(self.me.hustle));
        crowd += self.regulars.iter().filter(|r| r.bond >= FRIEND).count() as f64 * 0.15;
        if self.has("sign") {
            crowd *= 1.25;
        }
        if self.window.is_some() && self.hour - self.window_since < 5 * DAY {
            crowd *= 1.12;
        }
        if self.hour < self.buzz_until {
            crowd *= 1.45;
        }
        if self.hour < self.slump_until {
            crowd *= 0.65;
        }
        let guests = (crowd * (0.6 + self.roll() * 0.8) + self.roll()) as usize;
        // You are one pair of hands, and nobody is at the counter all day alone.
        let mut hands = 4.0
            + self
                .staff
                .iter()
                .map(|w| f64::from(w.speed) / 3.4 * (0.6 + w.mood / 250.0))
                .sum::<f64>();
        if self.has("computer") {
            hands *= 1.3;
        }
        let kind = if self.staff.is_empty() {
            0.4
        } else {
            self.staff.iter().map(|w| f64::from(w.charm)).sum::<f64>()
                / self.staff.len() as f64
                / 20.0
        };
        let patience = if self.has("chairs") { 0.5 } else { 1.0 };
        for g in 0..guests {
            if g as f64 >= hands {
                self.this_week.turned += 1;
                self.renown(-0.16 * patience);
                continue;
            }
            let loves = self.taste();
            let who = FIRST[self.below(FIRST.len())];
            if self.stand(loves, who) {
                self.renown(0.035 + kind * 0.05 - self.rep * 0.0009);
                continue;
            }
            let Some(n) = self.best(loves) else {
                self.this_week.turned += 1;
                self.renown(-0.12);
                continue;
            };
            if self.pull(&self.tapes[n], loves) + self.roll() * 18.0 < self.fussy(&self.tapes[n]) {
                self.this_week.turned += 1;
                self.renown(-0.05);
                continue;
            }
            self.rent_out(n, who);
            self.renown(0.035 + kind * 0.05 - self.rep * 0.0009);
        }
        if (17..=21).contains(&clock) {
            self.drop_by();
        }
    }
    fn taste(&mut self) -> usize {
        const WEIGHTS: [f64; 9] = [1.0, 1.1, 1.0, 1.1, 1.3, 1.4, 0.7, 0.4, 1.1];
        let mut at = self.roll() * WEIGHTS.iter().sum::<f64>();
        for (n, w) in WEIGHTS.iter().enumerate() {
            at -= w;
            if at <= 0.0 {
                return n;
            }
        }
        8
    }
    /// Someone who comes in for a chat as much as for a tape.
    fn drop_by(&mut self) {
        if self.regulars.is_empty() || self.roll() > 0.3 {
            return;
        }
        let r = self.below(self.regulars.len());
        let (loves, name) = (self.regulars[r].loves, self.regulars[r].name.clone());
        let found = self
            .best(loves)
            .filter(|&n| aisle_of(&self.tapes[n].film.genres) == loves);
        if let Some(n) = found {
            let title = self.tapes[n].film.title.clone();
            self.rent_out(n, &name);
            let warm = 2.0 + f64::from(self.me.charm) * 0.5;
            let r = &mut self.regulars[r];
            r.bond = (r.bond + warm).min(100.0);
            r.visits += 1;
            r.last = title;
        } else {
            self.regulars[r].bond = (self.regulars[r].bond - 1.5).max(0.0);
            self.say(format!(
                "{name} found nothing in {}",
                AISLES[loves].0.to_lowercase()
            ));
        }
    }

    // ---- A night ----
    fn night(&mut self, pool: &[Film]) {
        let wages = self.wages();
        self.cash -= wages;
        self.this_week.costs += wages;
        let broke = self.cash < 0;
        let mut quit = Vec::new();
        for w in &mut self.staff {
            w.xp += 1;
            if w.xp % 12 == 0 {
                // Practice shows in whatever they are worst at.
                let low = w.speed.min(w.charm).min(w.care);
                let which = [&mut w.speed, &mut w.charm, &mut w.care]
                    .into_iter()
                    .find(|v| **v == low);
                if let Some(v) = which {
                    *v = (*v + 1).min(20);
                }
            }
            w.mood = (w.mood + if broke { -9.0 } else { 0.8 }).clamp(0.0, 100.0);
            if w.mood < 12.0 {
                quit.push((w.id, w.name.clone()));
            }
        }
        for (id, name) in quit {
            self.staff.retain(|w| w.id != id);
            self.post(
                &name,
                "I quit",
                "I have had enough. My name tag is on the counter.",
                vec![],
            );
        }
        let worn: Vec<String> = self
            .tapes
            .iter()
            .filter(|t| t.wear >= 0.98)
            .map(|t| t.film.title.clone())
            .collect();
        if !worn.is_empty() {
            self.tapes.retain(|t| t.wear < 0.98);
            self.reach("worn");
            self.post(
                "The machine",
                "A tape gave out",
                &format!(
                    "{} was played until nothing was left of it.",
                    worn.join(", ")
                ),
                vec![],
            );
        }
        let hour = self.hour;
        self.wishes.retain(|w| w.until > hour);
        self.answers();
        self.clear_out(pool);
        if self.wishes.len() < 4 && self.roll() < 0.4 {
            self.wish(pool);
        }
        if self.regulars.len() < 6 + self.league.tier * 2 && self.roll() < self.rep / 260.0 {
            self.meet();
            let r = self.regulars[self.regulars.len() - 1].clone();
            self.post(
                &r.name,
                "A new regular",
                &format!(
                    "{} has been in every night this week, always in {}.",
                    r.name,
                    AISLES[r.loves].0.to_lowercase()
                ),
                vec![],
            );
        }
        if self.day() > 1 && self.roll() < 0.3 {
            self.happening();
        }
    }
    fn wish(&mut self, pool: &[Film]) {
        if self.regulars.is_empty() || pool.is_empty() {
            return;
        }
        let r = self.below(self.regulars.len());
        let r = self.regulars[r].clone();
        let have: HashSet<i64> = self
            .tapes
            .iter()
            .map(|t| t.film.id)
            .chain(self.wishes.iter().map(|w| w.film.id))
            .collect();
        let fits: Vec<&Film> = pool
            .iter()
            .filter(|f| aisle_of(&f.genres) == r.loves && !have.contains(&f.id))
            .collect();
        if fits.is_empty() {
            return;
        }
        let film = fits[self.below(fits.len())].clone();
        self.say(format!("{} asked for {}", r.name, film.title));
        self.wishes.push(Wish {
            film,
            who: r.name,
            until: self.hour + 5 * DAY,
        });
    }
    /// Mail nobody answered answers itself, with the last choice.
    fn answers(&mut self) {
        let hour = self.hour;
        let late: Vec<(u32, usize)> = self
            .mail
            .iter()
            .filter(|m| !m.choices.is_empty() && m.chosen.is_none() && m.until <= hour)
            .map(|m| (m.id, m.choices.len() - 1))
            .collect();
        for (id, n) in late {
            self.answer(id, n);
        }
    }
    pub fn answer(&mut self, id: u32, n: usize) -> bool {
        let Some(m) = self.mail.iter_mut().find(|m| m.id == id) else {
            return false;
        };
        if m.chosen.is_some() || n >= m.choices.len() {
            return false;
        }
        let c = m.choices[n].clone();
        if c.cash < 0 && self.cash + c.cash < -50 {
            return false;
        }
        m.chosen = Some(n);
        self.cash += c.cash;
        self.renown(c.rep);
        if c.buzz > 0 {
            self.buzz_until = self.buzz_until.max(self.hour) + c.buzz * DAY;
        }
        if c.buzz < 0 {
            self.slump_until = self.slump_until.max(self.hour) - c.buzz * DAY;
        }
        match c.does.as_str() {
            "raise" | "sulk" => {
                if let Some(w) = self.staff.iter_mut().find(|w| i64::from(w.id) == c.about) {
                    if c.does == "raise" {
                        w.wage += 2;
                        w.mood = (w.mood + 25.0).min(100.0);
                    } else {
                        w.mood -= 28.0;
                    }
                }
            }
            "lose" => self.tapes.retain(|t| t.film.id != c.about),
            _ => {}
        }
        if c.xp != 0 {
            self.learn(c.xp);
        }
        true
    }
    /// Something that needs a decision.
    fn happening(&mut self) {
        let c = |text: &str, cash: i64, rep: f64, xp: i64, buzz: i64, after: &str| Choice {
            text: text.into(),
            cash,
            rep,
            xp,
            buzz,
            after: after.into(),
            ..Choice::default()
        };
        let scale = 1 + self.league.tier as i64;
        match self.below(9) {
            0 => self.post(
                "A film student",
                "Can we shoot here?",
                "Two nights, one fog machine, and a scene about a haunted return bin.",
                vec![
                    c(
                        "Let them in",
                        45 * scale,
                        1.0,
                        10,
                        -1,
                        "It smells of fog in here, but the cheque cleared.",
                    ),
                    c(
                        "Lend them the parking lot",
                        0,
                        2.0,
                        8,
                        0,
                        "They thanked you in the credits.",
                    ),
                    c("No", 0, 0.0, 0, 0, "They went to Plaza Video."),
                ],
            ),
            1 => {
                if let Some(t) = self.tapes.iter().find(|t| !t.outs.is_empty()).cloned() {
                    let mut forgive = c(
                        "Let it go",
                        0,
                        3.0,
                        12,
                        0,
                        "Word gets around that you are decent.",
                    );
                    forgive.does = "lose".into();
                    forgive.about = t.film.id;
                    self.post(
                        "A worried kid",
                        "The dog ate the tape",
                        &format!("{} is in several pieces.", t.film.title),
                        vec![
                            c(
                                "Splice it, and charge the kid $12",
                                12,
                                -2.0,
                                4,
                                0,
                                "It plays, with a bark in the middle.",
                            ),
                            forgive,
                        ],
                    );
                }
            }
            2 => self.post(
                "The radio station",
                "Movie night on the air",
                "They will talk about your store all weekend, for a price.",
                vec![
                    c(
                        &format!("Pay ${}", 35 * scale),
                        -35 * scale,
                        2.0,
                        8,
                        3,
                        "The phone hasn’t stopped.",
                    ),
                    c(
                        "Trade it for free rentals",
                        0,
                        1.0,
                        6,
                        1,
                        "The DJ has your whole horror aisle at home.",
                    ),
                    c(
                        "No thanks",
                        0,
                        0.0,
                        0,
                        0,
                        "They played the other store’s jingle instead.",
                    ),
                ],
            ),
            3 => {
                if !self.staff.is_empty() {
                    let n = self.below(self.staff.len());
                    let w = self.staff[n].clone();
                    let mut yes = c(
                        "Give them $2 more a day",
                        0,
                        0.0,
                        6,
                        0,
                        "Whistling at the counter again.",
                    );
                    yes.does = "raise".into();
                    yes.about = i64::from(w.id);
                    let mut no = c("Not now", 0, 0.0, 0, 0, "That was a long silence.");
                    no.does = "sulk".into();
                    no.about = i64::from(w.id);
                    self.post(
                        &w.name,
                        "About my pay",
                        "The other store called. They asked what I make here.",
                        vec![yes, no],
                    );
                }
            }
            4 => self.post(
                "Across the street",
                "Two for one at the competition",
                "There is a banner, and a man in a tape costume.",
                vec![
                    c(
                        &format!("Hire a bigger costume, ${}", 25 * scale),
                        -25 * scale,
                        2.0,
                        10,
                        2,
                        "The mascots shook hands. People came to watch.",
                    ),
                    c("Keep calm", 0, -1.0, 4, -1, "A quiet couple of days."),
                ],
            ),
            5 => self.post(
                "The local paper",
                "A critic is coming",
                "She wants to know what is on your shelves, and she has opinions.",
                vec![
                    {
                        let good = self
                            .tapes
                            .iter()
                            .map(|t| f64::from(t.appeal.max(t.cult)))
                            .sum::<f64>()
                            / self.tapes.len().max(1) as f64;
                        let fine = good > 58.0;
                        c(
                            "Show her everything",
                            0,
                            if fine { 6.0 } else { -2.0 },
                            15,
                            if fine { 3 } else { 0 },
                            if fine {
                                "“The best shelves in town.”"
                            } else {
                                "“A lot of shelves.”"
                            },
                        )
                    },
                    c(
                        "Offer popcorn and small talk",
                        -6,
                        1.0,
                        5,
                        0,
                        "She wrote about the popcorn.",
                    ),
                ],
            ),
            6 => self.post(
                "The landlord",
                "The roof",
                "It drips on the drama aisle, which some call fitting.",
                vec![
                    c(
                        &format!("Fix it, ${}", 30 * scale),
                        -30 * scale,
                        1.0,
                        5,
                        0,
                        "Dry again.",
                    ),
                    c(
                        "A bucket will do",
                        0,
                        -2.0,
                        0,
                        0,
                        "The bucket has regulars of its own.",
                    ),
                ],
            ),
            7 => self.post(
                "The school",
                "A field trip",
                "Twenty-six children would like to see how a store works.",
                vec![
                    c(
                        "Give the tour",
                        0,
                        4.0,
                        12,
                        -1,
                        "One of them alphabetized the comedies.",
                    ),
                    c(
                        "Give every child popcorn too",
                        -18,
                        7.0,
                        18,
                        1,
                        "The parents came the next day.",
                    ),
                    c("Too busy", 0, -1.0, 0, 0, "They went to the fire station."),
                ],
            ),
            _ => self.post(
                "A collector",
                "I will pay for that",
                "He has been staring at the back shelf for an hour.",
                vec![
                    c(
                        "Sell him the old poster",
                        30 * scale,
                        0.0,
                        4,
                        0,
                        "The wall looks bare.",
                    ),
                    c(
                        "Keep it, and tell its story",
                        0,
                        2.0,
                        12,
                        0,
                        "He comes back every week to hear it again.",
                    ),
                ],
            ),
        }
    }

    // ---- A week ----
    fn week_starts(&mut self) {
        // The others get better at it as the season goes on, most of all where everyone is new.
        let better =
            1.0 + self.league.round as f64 * if self.league.tier == 0 { 0.075 } else { 0.03 };
        self.league.due = (0..CLUBS)
            .map(|n| {
                (self.league.clubs[n].strength * better * (0.82 + self.roll() * 0.36)).round()
                    as u32
            })
            .collect();
    }
    /// What this week's rival has rented so far.
    pub fn theirs(&self) -> u32 {
        const PACE: [f64; 7] = [0.09, 0.1, 0.11, 0.13, 0.21, 0.22, 0.14];
        let day = self.day().rem_euclid(7) as usize;
        let hour = (self.hour.rem_euclid(DAY) - OPENS).max(0) as f64 / (DAY - OPENS) as f64;
        let part = PACE[..day].iter().sum::<f64>() + PACE[day] * hour;
        let due = self.league.due.get(self.rival()).copied().unwrap_or(0);
        (f64::from(due) * part) as u32
    }
    fn week_ends(&mut self) {
        let first = self.week() == 1;
        let rent = if first { 0 } else { self.rent() };
        self.cash -= rent;
        self.this_week.costs += rent;
        let round = self.league.round;
        let mine = self.this_week.rentals;
        let rival = self.rival();
        let mut score = [0u32; CLUBS];
        for (s, due) in score.iter_mut().zip(&self.league.due) {
            *s = *due;
        }
        score[0] = mine;
        let mut won = None;
        for (a, b) in Self::pairs(round) {
            let near = f64::from(score[a].max(score[b])) * 0.02;
            let gap = f64::from(score[a]) - f64::from(score[b]);
            for (x, y) in [(a, gap), (b, -gap)] {
                let c = &mut self.league.clubs[x];
                c.rentals += score[x];
                if y.abs() <= near {
                    c.drawn += 1;
                } else if y > 0.0 {
                    c.won += 1;
                } else {
                    c.lost += 1;
                }
                if x == 0 {
                    won = Some(if y.abs() <= near {
                        0
                    } else if y > 0.0 {
                        1
                    } else {
                        -1
                    });
                }
            }
        }
        self.league.round += 1;
        let (name, theirs) = (self.league.clubs[rival].name.clone(), score[rival]);
        let word = match won {
            Some(1) => "won",
            Some(0) => "drew",
            _ => "lost",
        };
        let prize = match won {
            Some(1) => 30 + 20 * self.league.tier as i64,
            Some(0) => 10,
            _ => 0,
        };
        self.cash += prize;
        self.this_week.takings += prize;
        self.renown(match won {
            Some(1) => 1.5,
            Some(0) => 0.2,
            _ => -0.8,
        });
        let profit = self.this_week.takings - self.this_week.costs;
        self.post(
            "The league",
            &format!("You {word} {mine} to {theirs} against {name}"),
            &format!(
                "Takings ${}, costs ${}. {}",
                self.this_week.takings,
                self.this_week.costs,
                if profit >= 0 {
                    format!("${profit} to the good.")
                } else {
                    format!("${} short.", -profit)
                }
            ),
            vec![],
        );
        let mut done = std::mem::take(&mut self.this_week);
        done.week = self.week();
        done.rival = name;
        done.theirs = theirs;
        self.weeks.push(done);
        if self.weeks.len() > 28 {
            self.weeks.remove(0);
        }
        self.this_week = Report::default();
        for t in &mut self.tapes {
            t.last_week = t.week;
            t.week = 0;
        }
        self.learn(if won == Some(1) { 40 } else { 15 });
        self.applicants = (0..3).map(|_| self.applicant()).collect();
        self.bank();
        if self.league.round >= ROUNDS {
            self.season_ends();
        }
        self.week_starts();
    }
    /// The bank never closes a store. It takes the tapes nobody wanted.
    fn bank(&mut self) {
        if self.cash >= -60 {
            return;
        }
        let mut gone = 0;
        while self.cash < 0 && self.tapes.len() > 20 {
            let n = (0..self.tapes.len())
                .min_by_key(|&n| self.tapes[n].last_week)
                .unwrap_or(0);
            self.cash += self.tapes[n].worth();
            self.tapes.remove(n);
            gone += 1;
        }
        self.cash = self.cash.max(0);
        self.renown(-6.0);
        self.post(
            "The bank",
            "We had to step in",
            &format!(
                "{gone} tapes that hardly anyone rented paid off what you owed. You start the week with nothing, and with a lesson."
            ),
            vec![],
        );
    }
    fn season_ends(&mut self) {
        let place = self.table().iter().position(|&n| n == 0).unwrap_or(0);
        let (was, tier) = (self.league_name(), self.league.tier);
        let to = match place {
            0 | 1 if tier + 1 < LEAGUES.len() => tier + 1,
            p if p >= CLUBS - 2 && tier > 0 => tier - 1,
            _ => tier,
        };
        let prize = [200, 120, 60, 30, 0, 0, 0, 0][place] * (1 + tier as i64);
        self.cash += prize;
        if place == 0 {
            self.trophies
                .push(format!("{was}, season {}", self.league.season));
        }
        self.learn([150, 90, 50, 30, 20, 20, 10, 10][place]);
        let ordinal = [
            "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "last",
        ][place];
        let next = match to.cmp(&tier) {
            std::cmp::Ordering::Greater => {
                format!(
                    "You go up to the {}. Rents are higher there, and so are the crowds.",
                    LEAGUES[to]
                )
            }
            std::cmp::Ordering::Less => format!("You go down to the {}.", LEAGUES[to]),
            std::cmp::Ordering::Equal => format!("Another season in the {was}."),
        };
        self.post(
            "The league",
            &format!("You finished {ordinal}"),
            &format!(
                "{}{next}",
                if prize > 0 {
                    format!("That pays ${prize}. ")
                } else {
                    String::new()
                }
            ),
            vec![],
        );
        self.league = League {
            tier: to,
            season: self.league.season + 1,
            round: 0,
            clubs: self.clubs(to),
            due: vec![],
        };
    }

    // ---- What a manager does ----
    pub fn price_of(&self, film: &Film) -> i64 {
        let full = film.price(self.this_year, self.me.haggle);
        if self.deals.contains(&film.id) {
            (full + 1) / 2
        } else {
            full
        }
    }
    /// What a person can tell about a film before buying it. Taste makes the guess a better one.
    pub fn guess(&self, film: &Film) -> (u8, u8) {
        let real = i32::from(film.appeal(self.this_year));
        let wide = 24 - 2 * i32::from(self.me.taste);
        let low = real - (f64::from(wide) * mix(film.id + 31)) as i32;
        (low.clamp(1, 99) as u8, (low + wide).clamp(1, 99) as u8)
    }
    pub fn clear_out(&mut self, pool: &[Film]) {
        self.deals.clear();
        for _ in 0..6.min(pool.len()) {
            let id = pool[self.below(pool.len())].id;
            if !self.deals.contains(&id) && self.tapes.iter().all(|t| t.film.id != id) {
                self.deals.push(id);
            }
        }
    }
    pub fn buy(&mut self, film: Film) -> bool {
        let price = self.price_of(&film);
        if self.cash < price
            || self.tapes.len() >= self.space()
            || self.tapes.iter().any(|t| t.film.id == film.id)
        {
            return false;
        }
        self.cash -= price;
        self.this_week.costs += price;
        if let Some(n) = self.wishes.iter().position(|w| w.film.id == film.id) {
            let w = self.wishes.remove(n);
            self.reach("wish");
            if let Some(r) = self.regulars.iter_mut().find(|r| r.name == w.who) {
                r.bond = (r.bond + 22.0).min(100.0);
            }
            self.renown(2.0);
            self.learn(25);
            self.say(format!("{} was right about {}", w.who, film.title));
        }
        self.shelve(film, price);
        true
    }
    pub fn sell(&mut self, id: i64) -> bool {
        let Some(n) = self
            .tapes
            .iter()
            .position(|t| t.film.id == id && t.outs.is_empty())
        else {
            return false;
        };
        self.cash += self.tapes[n].worth();
        self.tapes.remove(n);
        true
    }
    /// How many people the store has work for.
    pub fn jobs(&self) -> usize {
        3 + self.league.tier
    }
    pub fn hire(&mut self, id: u32) -> bool {
        let Some(n) = self.applicants.iter().position(|w| w.id == id) else {
            return false;
        };
        if self.staff.len() >= self.jobs() {
            return false;
        }
        let w = self.applicants.remove(n);
        self.staff.push(w);
        true
    }
    pub fn fire(&mut self, id: u32) -> bool {
        let before = self.staff.len();
        self.staff.retain(|w| w.id != id);
        for w in &mut self.staff {
            w.mood -= 6.0;
        }
        self.staff.len() < before
    }
    pub fn train(&mut self, skill: Skill) -> bool {
        if self.me.points() < 1 {
            return false;
        }
        let s = match skill {
            Skill::Taste => &mut self.me.taste,
            Skill::Haggle => &mut self.me.haggle,
            Skill::Charm => &mut self.me.charm,
            Skill::Hustle => &mut self.me.hustle,
        };
        if *s >= 10 {
            return false;
        }
        *s += 1;
        true
    }
    pub fn extra(&mut self, id: &str) -> bool {
        let Some(&(_, _, _, price)) = EXTRAS.iter().find(|e| e.0 == id) else {
            return false;
        };
        let again = self.extras.iter().filter(|e| *e == id).count();
        let price = price * (1 + again as i64);
        if self.cash < price || again > 0 && id != "shelves" || again > 7 {
            return false;
        }
        self.cash -= price;
        self.this_week.costs += price;
        self.extras.push(id.into());
        true
    }
    pub fn can_shift(&self) -> bool {
        self.last_shift < 0 || self.day() > self.last_shift / DAY
    }
    /// A shift worked in person, once a store day.
    pub fn shift(&mut self, served: u32, lost: u32, earned: i64) -> bool {
        if !self.can_shift() {
            return false;
        }
        self.last_shift = self.hour;
        let served = served.min(40);
        let earned = earned.clamp(0, i64::from(served) * 9 + 20);
        self.cash += earned;
        self.this_week.takings += earned;
        self.this_week.rentals += served;
        self.renown(f64::from(served) * 0.18 - f64::from(lost.min(20)) * 0.5);
        self.learn(i64::from(served) * 4);
        for w in &mut self.staff {
            w.mood = (w.mood + 4.0).min(100.0);
        }
        self.say(format!("You worked the counter: {served} rentals"));
        true
    }
    /// What happens at home counts here. Films someone watched can be recommended, and ones they love are picks.
    pub fn at_home(&mut self, seen: &HashSet<i64>, rated: &HashMap<i64, i64>) {
        for t in &mut self.tapes {
            t.seen = seen.contains(&t.film.id) || rated.contains_key(&t.film.id);
            t.pick = rated.get(&t.film.id).is_some_and(|h| *h >= 8);
        }
        let (s, r) = (seen.len() as u32, rated.len() as u32);
        let new = i64::from(s.saturating_sub(self.credited_seen)) * 12
            + i64::from(r.saturating_sub(self.credited_rated)) * 18;
        self.credited_seen = s.max(self.credited_seen);
        self.credited_rated = r.max(self.credited_rated);
        if new > 0 {
            self.learn(new.min(400));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn films(n: i64) -> Vec<Film> {
        const G: [i64; 9] = [27, 10751, 878, 80, 28, 35, 10749, 99, 18];
        (1..=n)
            .map(|id| Film {
                id,
                title: format!("Film {id}"),
                year: 1970 + id * 7 % 57,
                genres: vec![G[(id % 9) as usize]],
                lists: (id % 9) as u32,
                score: 6.0 + (id % 25) as f64 / 10.0,
                ..Film::default()
            })
            .collect()
    }
    /// Someone who buys what is asked for, hires, and spends what is left on tapes people want.
    fn keen(s: &mut Store, pool: &[Film]) {
        while s.me.points() > 0 {
            let k = [Skill::Taste, Skill::Hustle, Skill::Charm, Skill::Haggle][s.below(4)];
            if !s.train(k) {
                break;
            }
        }
        if s.can_bring() {
            let f = pool[s.below(pool.len())].clone();
            s.bring(f, Some(8), true);
        }
        for w in s.wishes.clone() {
            if s.cash > 120 {
                s.buy(w.film);
            }
        }
        if s.staff.len() < 1 + s.league.tier * 2
            && s.cash > 200
            && let Some(w) = s.applicants.first().map(|w| w.id)
        {
            s.hire(w);
        }
        for e in [
            "shelves", "popcorn", "sign", "computer", "chairs", "rewinder",
        ] {
            if s.cash > 450 && (e != "shelves" || s.tapes.len() + 5 > s.space()) {
                s.extra(e);
            }
        }
        let mut best: Vec<&Film> = pool
            .iter()
            .filter(|f| s.tapes.iter().all(|t| t.film.id != f.id))
            .collect();
        best.sort_by_key(|f| std::cmp::Reverse(f.appeal(2026)));
        let keep = s.rent() + 7 * s.wages();
        for f in best.into_iter().take(4) {
            if s.cash > keep + 40 {
                s.buy(f.clone());
            }
        }
        for (id, n) in s
            .mail
            .iter()
            .filter(|m| m.chosen.is_none() && !m.choices.is_empty())
            .map(|m| (m.id, 0))
            .collect::<Vec<_>>()
        {
            s.answer(id, n);
        }
    }
    fn live(weeks: i64, seed: u64, keenly: bool) -> Store {
        let pool = films(700);
        let first: Vec<_> = pool.iter().step_by(17).take(40).cloned().collect();
        let mut s = Store::open("Test Video", seed, 2026, first);
        for _ in 0..weeks * WEEK {
            s.tick(&pool);
            if keenly && s.hour % DAY == 1 {
                keen(&mut s, &pool);
            }
            assert!(s.cash > -4000 && s.rep.is_finite() && s.mail.len() <= 41);
        }
        s
    }
    #[test]
    fn everyone_meets_everyone_twice() {
        let mut met = HashMap::new();
        for r in 0..ROUNDS {
            let mut busy = HashSet::new();
            for (a, b) in Store::pairs(r) {
                assert!(busy.insert(a) && busy.insert(b));
                *met.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        assert_eq!(met.len(), CLUBS * (CLUBS - 1) / 2);
        assert!(met.values().all(|n| *n == 2));
    }
    #[test]
    fn a_store_lives_by_itself_and_better_with_a_manager() {
        for seed in [3, 77, 4242] {
            let left = live(14, seed, false);
            let run = live(14, seed, true);
            println!(
                "seed {seed}: alone cash {} rep {:.0} tapes {} tier {}; managed cash {} rep {:.0} tapes {} staff {} tier {} level {} weeks {:?}",
                left.cash,
                left.rep,
                left.tapes.len(),
                left.league.tier,
                run.cash,
                run.rep,
                run.tapes.len(),
                run.staff.len(),
                run.league.tier,
                level(run.me.xp).0,
                run.weeks
                    .iter()
                    .map(|w| (w.rentals, w.theirs, w.takings - w.costs))
                    .collect::<Vec<_>>()
            );
            assert!(left.tapes.len() >= 18, "An abandoned store is still there");
            assert!(run.rep > left.rep && run.tapes.len() > left.tapes.len());
            assert!(run.league.clubs.len() == CLUBS && run.league.season == 2);
        }
    }
    #[test]
    fn films_brought_in_can_smash_or_flop() {
        let pool = films(700);
        let mut count = HashMap::new();
        for seed in 1..60 {
            let mut s = Store::open(
                "T",
                seed * 7919,
                2026,
                pool.iter().step_by(17).take(40).cloned().collect(),
            );
            // An odd one someone loves, and one every list has.
            let film = pool[(seed as usize * 31) % 700].clone();
            let kind = if film.lists >= 7 {
                "known"
            } else if film.lists <= 1 {
                "odd"
            } else {
                "some"
            };
            assert!(s.bring(film.clone(), Some(9), true) && !s.bring(film.clone(), None, false));
            for _ in 0..WEEK {
                s.tick(&pool);
            }
            assert!(
                s.mine.is_none() && s.can_bring() && s.tapes.iter().any(|t| t.film.id == film.id)
            );
            *count
                .entry(format!("{kind} {:?}", s.brought[0].verdict))
                .or_insert(0) += 1;
        }
        println!("verdicts: {count:?}");
        let all = |v: &str| {
            count
                .iter()
                .filter(|c| c.0.ends_with(v))
                .map(|c| c.1)
                .sum::<i32>()
        };
        assert!(all("Smash") >= 2 && all("Flop") >= 4 && all("Hit") > all("Smash"));
    }
    #[test]
    fn someone_asks_and_one_answer_is_right() {
        let pool = films(700);
        let mut s = Store::open(
            "T",
            21,
            2026,
            pool.iter().step_by(17).take(40).cloned().collect(),
        );
        s.wonder();
        assert!(s.ask.is_none(), "Nobody is there before noon");
        s.hour = 38;
        for n in 0..20 {
            s.hour += 24 * i64::from(n % 4 == 0);
            for t in &mut s.tapes {
                t.outs.clear();
            }
            s.wonder();
            let a = s.ask.clone().unwrap();
            let fits: Vec<u8> = a
                .options
                .iter()
                .map(|id| s.answers_to(*id, a.loves, &a.mood))
                .collect();
            assert_eq!(
                fits.iter().filter(|f| **f == 3).count(),
                1,
                "{a:?} {fits:?}"
            );
            assert!(s.advise(a.id, 0).is_none() && s.advise(a.id + 1, a.options[0]).is_none());
            let right = a.options[fits.iter().position(|f| *f == 3).unwrap()];
            assert_eq!(s.advise(a.id, right), Some(3));
            assert!(s.advise(a.id, right).is_none());
        }
        s.cash = 100;
        assert!(s.decorate("walls", "teal") && s.cash == 40 && s.look.walls == "teal");
        assert!(
            s.decorate("walls", "midnight") && s.decorate("walls", "teal") && s.cash == 40,
            "Paint is bought once"
        );
        assert!(!s.decorate("thing", "arcade") && !s.decorate("walls", "gold"));
        let id = s.tapes[0].film.id;
        assert!(s.hang(5, id) && !s.hang(6, id) && !s.hang(0, 9999) && s.look.posters[5] == id);
    }
    #[test]
    fn a_long_life_stays_sane() {
        for n in 1..6 {
            let s = live(14 * n, 9, true);
            println!(
                "seed s{n}: tier {} cash {} tapes {} staff {} last {:?}",
                s.league.tier,
                s.cash,
                s.tapes.len(),
                s.staff.len(),
                s.weeks
                    .iter()
                    .rev()
                    .step_by(4)
                    .take(3)
                    .map(|w| (w.rentals, w.theirs, w.turned))
                    .collect::<Vec<_>>()
            );
        }
        let s = live(14 * 6, 9, true);
        println!(
            "after six seasons: tier {} cash {} tapes {} staff {} rep {:.0} level {} trophies {:?}",
            s.league.tier,
            s.cash,
            s.tapes.len(),
            s.staff.len(),
            s.rep,
            level(s.me.xp).0,
            s.trophies
        );
        assert!(s.league.tier >= 1 && s.cash < 200_000);
        assert!(s.tapes.iter().all(|t| t.wear < 1.0));
    }
    #[test]
    fn choices_and_shifts_count_once() {
        let pool = films(300);
        let mut s = Store::open("T", 5, 2026, pool[..30].to_vec());
        s.hour = 30;
        assert!(s.shift(10, 1, 500));
        assert_eq!(s.cash, 260 + 110, "No more than ten rentals can pay");
        assert!(!s.shift(10, 0, 50));
        s.happening();
        while s.mail.last().is_none_or(|m| m.choices.is_empty()) {
            s.happening();
        }
        let id = s.mail.last().unwrap().id;
        assert!(s.answer(id, 0) || s.answer(id, 1));
        assert!(!s.answer(id, 0));
        let f = pool[200].clone();
        let price = f.price(2026, 0);
        s.cash = price;
        assert!(s.buy(f.clone()) && s.cash == 0 && !s.buy(f));
        assert_eq!(level(99).0, 1);
        assert_eq!(level(250).0, 3);
        let again = live(3, 8, false);
        let same = live(3, 8, false);
        assert_eq!((again.cash, again.seed), (same.cash, same.seed));
    }
}
