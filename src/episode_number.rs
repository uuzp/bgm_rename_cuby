//! 只给出文件名中的集号线索，不根据文件顺序或剧集总数猜号。

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Hint {
    Episode(u64),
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
    if stem
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(is_extra)
    {
        return Hint::Extra;
    }

    let mut result = Hint::Unknown;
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
        if !marked && is_metadata(number) {
            continue;
        }
        let tail = strip_revision(after);
        if tail.trim_start().starts_with(['季', '部', '期', '章']) {
            continue;
        }
        if compound(tail) {
            return Hint::Ambiguous;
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
    }
    result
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

fn is_extra(token: &str) -> bool {
    // SP、SP01、SP01v2 是花絮标记，SPY 不是。
    [
        "ncop", "nced", "op", "ed", "pv", "sp", "special", "ova", "oad", "trailer",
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
            "s" | "season" | "vol" | "part" | "h" | "x" | "aac" | "flac" | "dts"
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

fn compound(tail: &str) -> bool {
    let tail = tail.trim_start_matches(['话', '話', '集']).trim_start();
    let next = tail.strip_prefix([
        '-', '–', '—', '~', '～', '+', '&', ',', '、', '至', '.', '_',
    ]);
    let next = match next {
        Some(next) => next.trim_start(),
        None if tail.starts_with('e') => tail,
        None => return false,
    };
    let next = next
        .strip_prefix("ep")
        .or_else(|| next.strip_prefix(['e', '第']))
        .unwrap_or(next);
    let (digits, _) = split_digits(next);
    // “E02.1080p” 后面的分辨率不构成小数集。
    !digits.is_empty() && !media_tag(next) && !digits.parse().is_ok_and(is_metadata)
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
            ("Show.S01E02.1080p.WEB-DL.mkv", 2),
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
            ("剧名 第2季 - 05 [10 bit].mkv", 5),
            ("Show S01E03.10bit.AAC5.1.mkv", 3),
            ("Show S02E001v2 [1080p].mkv", 1),
        ] {
            assert_eq!(parse(name), Hint::Episode(n), "{name}");
        }
    }

    #[test]
    fn extras_do_not_count_as_regular_episodes() {
        for name in [
            "NCOP01", "nced", "op", "ED2", "PV", "SP01", "OVA", "OAD", "NCOP01v2",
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
