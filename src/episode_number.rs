//! 只给出文件名中的集号线索，不根据文件顺序或剧集总数猜号。

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Hint {
    Episode(u64),
    SeasonEpisode {
        season: u16,
        number: u64,
        explicit: bool,
    },
    Extra,
    Unknown,
    Ambiguous,
}

/// 接收单个视频文件名。区间、合并集、带小数的集数均不能自动配给某一集。
pub fn parse(filename: &str) -> Hint {
    let lower = filename.to_ascii_lowercase();
    let stem = match lower.rsplit_once('.') {
        Some((name, "mkv" | "mp4" | "avi" | "mov" | "wmv" | "flv" | "webm")) => name,
        _ => lower.as_str(),
    };
    if [
        "特典",
        "番外篇",
        "特别篇",
        "特別篇",
        "特別編",
        "总集篇",
        "總集篇",
        "総集編",
    ]
    .iter()
    .any(|tag| {
        stem.match_indices(tag)
            .any(|(i, word)| !stem[i + word.len()..].starts_with(char::is_alphabetic))
    }) {
        return Hint::Extra;
    }
    let mut season_id = None;
    let mut previous = "";
    for word in stem
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
    {
        if is_extra(word) {
            return Hint::Extra;
        }
        let season = if previous == "season" {
            Some(word)
        } else {
            word.strip_prefix('s')
        };
        if let Some(season) = season {
            let (digits, rest) = split_digits(season);
            if (1..=3).contains(&digits.len())
                && (rest.is_empty() || rest.starts_with('e'))
                && let Some(stop) = note_season(&mut season_id, digits)
            {
                return stop;
            }
        }
        previous = word;
    }

    let mut result = Hint::Unknown;
    let mut explicit = false;
    let mut rest = stem;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let before = &stem[..stem.len() - rest.len() + start];
        let (digits, after) = split_digits(&rest[start..]);
        rest = after;

        let marked = episode_prefix(before);
        if digits.len() > 4 || (!marked && !bare_prefix(before)) {
            continue;
        }
        let number = digits.parse::<u64>().expect("one to four ASCII digits");
        let tail = strip_revision(after);
        if tail.trim_start().starts_with('季')
            && let Some(stop) = note_season(&mut season_id, digits)
        {
            return stop;
        }
        if !marked && (1900..=2099).contains(&number) {
            continue;
        }
        if tail.trim_start().starts_with(['季', '部', '期', '章']) {
            continue;
        }
        if compound(tail, marked) {
            return Hint::Ambiguous;
        }
        if !marked && is_metadata(number) {
            continue;
        }
        let tail = tail.strip_prefix(['集', '话', '話']).unwrap_or(tail);
        if tail.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            continue;
        }

        if !marked && !bare_suffix(before, tail) {
            continue;
        }
        if let Hint::Episode(previous) = result
            && previous != number
        {
            return Hint::Ambiguous;
        }
        result = Hint::Episode(number);
        explicit |= marked;
    }
    match (result, season_id) {
        (Hint::Episode(number), Some(season)) => Hint::SeasonEpisode {
            season,
            number,
            explicit,
        },
        _ => result,
    }
}

fn note_season(season: &mut Option<u16>, digits: &str) -> Option<Hint> {
    let n = digits.parse::<u16>().ok()?;
    if n == 0 {
        Some(Hint::Extra)
    } else if season.replace(n).is_some_and(|previous| previous != n) {
        Some(Hint::Ambiguous)
    } else {
        None
    }
}

fn split_digits(s: &str) -> (&str, &str) {
    let rest = s.trim_start_matches(|c: char| c.is_ascii_digit());
    s.split_at(s.len() - rest.len())
}

fn strip_revision(s: &str) -> &str {
    if let Some(version) = s.strip_prefix('v') {
        let (digits, rest) = split_digits(version);
        if !digits.is_empty() {
            return rest;
        }
    }
    s
}

pub(super) fn is_extra(token: &str) -> bool {
    // SP、SP01、SP01v2 是花絮标记，SPY 不是。
    [
        "ncop", "nced", "op", "ed", "pv", "sp", "special", "specials", "ova", "oad", "trailer",
    ]
    .iter()
    .any(|tag| {
        token
            .strip_prefix(tag)
            .is_some_and(|s| strip_revision(split_digits(s).1).is_empty())
    })
}

fn last_word(before: &str) -> &str {
    before
        .trim_end_matches([' ', '.', '_', '-'])
        .rsplit(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or_default()
}

fn episode_prefix(before: &str) -> bool {
    if before.trim_end().ends_with('第') {
        return true;
    }
    let word = last_word(before);
    if matches!(word, "e" | "ep" | "episode") {
        return true;
    }
    // S01E02：季号不是另一个集号。
    word.strip_prefix('s')
        .and_then(|s| s.strip_suffix('e'))
        .is_some_and(|season| !season.is_empty() && season.bytes().all(|c| c.is_ascii_digit()))
}

fn bare_prefix(before: &str) -> bool {
    // 不把 AAC5.1 的 1 或 H.264 的 264 当作尾号。
    !before.ends_with(|c: char| c.is_ascii_alphanumeric())
        && !before
            .strip_suffix('.')
            .is_some_and(|s| s.ends_with(|c: char| c.is_ascii_digit()))
        && !matches!(
            last_word(before),
            "s" | "season"
                | "vol"
                | "part"
                | "h"
                | "x"
                | "aac"
                | "flac"
                | "dts"
                | "ddp"
                | "dd"
                | "audio"
        )
}

fn bare_suffix(before: &str, tail: &str) -> bool {
    let before = before.trim_end();
    let tail = tail.trim_start();
    if tail.starts_with("bit") || tail.starts_with("fps") {
        return false;
    }
    tail.is_empty()
        || tail.starts_with(['[', '【', '(', '（'])
        || (before.ends_with(['[', '【', '(', '（']) && tail.starts_with([']', '】', ')', '）']))
        || before.ends_with(['-', '–', '—'])
        || media_tag(tail.trim_start_matches(['.', '_']))
}

fn media_tag(s: &str) -> bool {
    let (digits, suffix) = split_digits(s);
    !digits.is_empty() && (suffix.starts_with(['p', 'i', 'x', 'k']) || suffix.starts_with("bit"))
}

fn is_metadata(n: u64) -> bool {
    matches!(
        n,
        360 | 480 | 540 | 576 | 720 | 1080 | 1440 | 1900..=2099 | 2160 | 4320
    )
}

fn compound(tail: &str, marked: bool) -> bool {
    let tail = tail.trim_start_matches(['话', '話', '集']).trim_start();
    let next = tail.strip_prefix([
        '-', '–', '—', '－', '~', '～', '+', '＋', '&', '＆', ',', '，', '、', '・', '至', '到',
        '.', '_',
    ]);
    let next = match next {
        Some(next) => next.trim_start(),
        None if tail.starts_with('e') => tail,
        None => return false,
    };
    let next = next
        .strip_prefix("ep")
        .or_else(|| next.strip_prefix(['e', '第']))
        .unwrap_or(next)
        .trim_start();
    let (digits, suffix) = split_digits(next);
    // 番名中的「2.5次元」与帧率、声道均不是小数集。明确的 EP12.5 仍须人工确认。
    if !marked
        && tail.starts_with('.')
        && ["次元", "fps", "ch"]
            .iter()
            .any(|unit| suffix.trim_start().starts_with(unit))
    {
        return false;
    }
    // 719-720 是区间；仅点号和下划线分隔的裸分辨率才当作编码信息。
    !digits.is_empty()
        && !media_tag(next)
        && !(tail.starts_with(['.', '_']) && digits.parse().is_ok_and(is_metadata))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_episodes() {
        for (name, n) in [
            ("E01.mkv", 1),
            ("ep2.MP4", 2),
            ("Episode 3.avi", 3),
            ("[组] 剧名 - 04 [1080p][HEVC][CE0034AF].mkv", 4),
            ("[组][剧名][05v2][720P].mkv", 5),
            ("第12话.mkv", 12),
            ("第 12 集.mp4", 12),
            ("01.mkv", 1),
            ("剧名03.mkv", 3),
            ("剧名_03v2.mkv", 3),
            ("[01].mkv", 1),
            ("EP1080.mkv", 1080),
            ("SPY x FAMILY - 07.mkv", 7),
            ("Show [2024] [12] [10bit].mkv", 12),
            ("Show.05.1080p.WEB-DL.mkv", 5),
            ("Show 2026 - 03 [1080p].mkv", 3),
            ("Show.2026.E03.mkv", 3),
            ("Show - 03 [BD特典音轨].mkv", 3),
            ("Show E03 [23.976fps].mkv", 3),
            ("Show E03 [DDP 5.1].mkv", 3),
        ] {
            assert_eq!(parse(name), Hint::Episode(n), "{name}");
        }
    }

    #[test]
    fn explicit_season_numbers_are_preserved_as_a_hint() {
        for (name, n) in [
            ("Show.S01E02.1080p.WEB-DL.mkv", 2),
            ("Show S01E03.10bit.AAC5.1.mkv", 3),
            ("Show S02E001v2 [1080p].mkv", 1),
            ("2.5次元的诱惑 S01E03 [5.1ch].mkv", 3),
            ("Show S02 E13.mkv", 13),
            ("Show Season 2 Episode 13.mkv", 13),
        ] {
            assert!(
                matches!(parse(name), Hint::SeasonEpisode { number, explicit:true, .. } if number == n),
                "{name}"
            );
        }
        for name in ["剧名 第2季 - 05 [10 bit].mkv", "Show [S02][05].mkv"] {
            assert_eq!(
                parse(name),
                Hint::SeasonEpisode {
                    season: 2,
                    number: 5,
                    explicit: false
                },
                "{name}"
            );
        }
        assert_eq!(parse("S01E01 [S02E01].mkv"), Hint::Ambiguous);
    }

    #[test]
    fn extras_do_not_count_as_regular_episodes() {
        for name in [
            "NCOP01",
            "nced",
            "op",
            "ED2",
            "PV",
            "SP01",
            "OVA",
            "OAD",
            "NCOP01v2",
            "S00E01",
            "S00.E03",
            "Season 0 Episode 04",
            "Specials",
            "特典",
            "番外篇",
        ] {
            assert_eq!(
                parse(&format!("Show [{name}] - 01.mkv")),
                Hint::Extra,
                "{name}"
            );
        }
    }

    #[test]
    fn reject_compound_numbers() {
        for name in [
            "01-02",
            "E01+E02",
            "01 & 02",
            "S01E01E02",
            "[03~04]",
            "第1至2集",
            "12.5",
            "EP12.5",
            "E01 [03]",
            "S01E719-720",
            "S01E1079-1080",
            "[720-721]",
            "第1到2话",
            "第1＋2話",
            "第1，2話",
            "E01~EP 02",
            "第1＆2话",
        ] {
            assert_eq!(parse(&format!("{name}.mkv")), Hint::Ambiguous, "{name}");
        }
    }

    #[test]
    fn technical_metadata_is_not_an_episode() {
        for name in [
            "2024",
            "[1080p]",
            "720",
            "[1920x1080]",
            "Show H.264",
            "Show x265",
            "Show [AAC 2.0]",
            "Show [12345678]",
            "Show [F03EC1A3]",
            "Season 2",
            "剧名 第2季",
            "Show [10 bit]",
            "Show AAC5.1",
            "Show",
        ] {
            assert_eq!(parse(&format!("{name}.mkv")), Hint::Unknown, "{name}");
        }
    }
}
