//! Bangumi 元数据与分页。HTTP 实现按平台隔离，界面不参与解析。
mod http;
use http::https_get_text;
use miniserde::Deserialize;
use std::borrow::Cow;
use std::time::Duration;

const BGM_API_BASE: &str = "https://api.bgm.tv";
const DEFAULT_USER_AGENT: &str = "uuzp/bgm_rename_cuby";
// 旧版番名搜索接口偶尔需要十几秒才返回首字节；不要把额外等待叠加到每页剧集。
const SEARCH_TIMEOUT: Duration = Duration::from_secs(25);
const EPISODE_TIMEOUT: Duration = Duration::from_secs(10);
// 高峰时剧集接口的首字节可能需要 30 秒以上，仅补请求放宽等待时间。
const RETRY_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Debug)]
pub enum BangumiError {
    Network(Cow<'static, str>),
    Transient(Cow<'static, str>),
    NotFound,
    RateLimit,
    Parse(Cow<'static, str>),
    InvalidInput(Cow<'static, str>),
}

impl std::fmt::Display for BangumiError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            BangumiError::Network(msg) | BangumiError::Transient(msg) => {
                write!(f, "网络错误: {}", msg)
            }
            BangumiError::NotFound => write!(f, "未找到请求的资源"),
            BangumiError::RateLimit => write!(f, "请求频率限制，请稍后重试"),
            BangumiError::Parse(msg) => write!(f, "数据解析错误: {}", msg),
            BangumiError::InvalidInput(msg) => write!(f, "输入错误: {}", msg),
        }
    }
}

impl std::error::Error for BangumiError {}

#[derive(Deserialize, Debug, Clone)]
pub struct Subject {
    pub id: u64,
    pub name: String,
    pub name_cn: String,
    pub air_date: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Episode {
    pub sort: u64,
    /// 季内编号可能缺失、为 0 或与总集号不同。
    pub ep: Option<u64>,
    pub name: String,
    pub name_cn: String,
}

#[derive(Debug, Clone)]
pub struct Episodes {
    pub items: Vec<Episode>,
}

impl Subject {
    pub fn display_name(&self) -> &str {
        if !self.name_cn.is_empty() {
            &self.name_cn
        } else {
            &self.name
        }
    }

    pub fn title(&self) -> String {
        let year = self
            .air_date
            .as_ref()
            .and_then(|date| date.get(0..4))
            .and_then(|year| year.parse::<u16>().ok())
            .filter(|year| *year >= 1000);
        let name = self.display_name().trim();
        match year {
            Some(year) => format!("{name}({year})"),
            None => format!("{name}(bgm-{})", self.id),
        }
    }
}

impl Episode {
    pub fn display_name(&self) -> &str {
        if !self.name_cn.is_empty() {
            &self.name_cn
        } else {
            &self.name
        }
    }
}

impl Episodes {
    pub fn formatted_names(&self) -> Vec<String> {
        if self.items.is_empty() {
            return Vec::new();
        }

        let max_ep_num = self.items.iter().map(|ep| ep.sort).max().unwrap_or(0);
        let num_digits = max_ep_num.to_string().len();

        self.items
            .iter()
            .map(|episode| {
                let name = episode.display_name();
                let prefix = format!("ep{:0width$}", episode.sort, width = num_digits);
                if name.trim().is_empty() {
                    prefix
                } else {
                    format!("{prefix} - {}", name.trim())
                }
            })
            .collect()
    }
}

#[derive(Deserialize)]
struct SearchResponse {
    list: Option<Vec<Subject>>,
    code: Option<u16>,
}

#[derive(Deserialize)]
struct EpisodeResponse {
    total: usize,
    data: Vec<Episode>,
}

fn fetch_json<T: Deserialize>(url: &str, timeout: Duration) -> Result<T, BangumiError> {
    let response_text = https_get_text(url, DEFAULT_USER_AGENT, timeout, 5)?;
    miniserde::json::from_str(&response_text)
        .map_err(|e| BangumiError::Parse(format!("JSON解析失败: {}", e).into()))
}

fn percent_encode_path_segment(input: &str) -> String {
    // RFC 3986 unreserved = ALPHA / DIGIT / "-" / "." / "_" / "~"
    // Everything else is percent-encoded as UTF-8 bytes.
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => {
                out.push('%');
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0F) as usize] as char);
            }
        }
    }
    out
}

fn simplify_search_keywords(input: &str) -> String {
    const TRIMMABLE: &[char] = &[
        '!', '?', '.', ',', ':', ';', '~', '！', '？', '。', '，', '：', '；', '～', '、', '"',
        '\'', '“', '”', '‘', '’', '(', ')', '[', ']', '{', '}', '（', '）', '【', '】', '《', '》',
    ];

    input
        .trim()
        .trim_matches(TRIMMABLE)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn search_subjects_once(keywords: &str) -> Result<Vec<Subject>, BangumiError> {
    let encoded_keywords = percent_encode_path_segment(keywords);
    let url = format!(
        "{}/search/subject/{}?type=2&responseGroup=large&limit=25",
        BGM_API_BASE, encoded_keywords
    );

    let response: SearchResponse = fetch_json(&url, SEARCH_TIMEOUT)?;
    match (response.code, response.list) {
        (Some(404), _) => Ok(Vec::new()),
        (_, Some(list)) => Ok(list),
        _ => Err(BangumiError::Parse("缺少番剧列表".into())),
    }
}

pub fn search_subjects(keywords: &str) -> Result<Vec<Subject>, BangumiError> {
    search_with(keywords, search_subjects_once)
}

fn search_with(
    keywords: &str,
    mut search: impl FnMut(&str) -> Result<Vec<Subject>, BangumiError>,
) -> Result<Vec<Subject>, BangumiError> {
    let query = keywords.trim();
    if query.is_empty() {
        return Err(BangumiError::InvalidInput("搜索关键词不能为空".into()));
    }
    if query.chars().count() > 100 {
        return Err(BangumiError::InvalidInput("搜索关键词过长".into()));
    }
    let result = search(query);
    // 只有未命中时才改变关键词。限流和网络错误不能靠改写番名解决。
    match &result {
        Ok(items) if items.is_empty() => (),
        Err(BangumiError::NotFound) => (),
        _ => return result,
    }
    let simplified = simplify_search_keywords(query);
    if simplified.is_empty() || simplified == query {
        Ok(Vec::new())
    } else {
        match search(&simplified) {
            Err(BangumiError::NotFound) => Ok(Vec::new()),
            other => other,
        }
    }
}

pub fn get_episodes(subject: &Subject) -> Result<Episodes, BangumiError> {
    let items = fetch_pages(|offset, timeout| {
        let url = format!(
            "{BGM_API_BASE}/v0/episodes?subject_id={}&type=0&limit=100&offset={offset}",
            subject.id
        );
        fetch_json(&url, timeout)
    })?;
    Ok(Episodes { items })
}

fn fetch_pages(
    mut page: impl FnMut(usize, Duration) -> Result<EpisodeResponse, BangumiError>,
) -> Result<Vec<Episode>, BangumiError> {
    let mut items = Vec::new();
    let mut total = None;
    loop {
        // 只补请求断开的这一页一次。限流、解析失败和其他 HTTP 错误直接返回。
        let response = match page(items.len(), EPISODE_TIMEOUT) {
            Err(BangumiError::Transient(_)) => {
                std::thread::sleep(Duration::from_millis(350));
                page(items.len(), RETRY_TIMEOUT)?
            }
            other => other?,
        };
        if total.is_some_and(|n| n != response.total)
            || items.len() + response.data.len() > response.total
            || (response.data.is_empty() && items.len() < response.total)
        {
            return Err(BangumiError::Parse(
                "剧集分页不完整或总数有变，请重新加载".into(),
            ));
        }
        total = Some(response.total);
        items.extend(response.data);
        if items.len() >= response.total {
            return Ok(items);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_episodes_formatting() {
        let episodes = vec![
            Episode {
                sort: 1,
                ep: None,
                name: "Episode 1".to_string(),
                name_cn: "第一集".to_string(),
            },
            Episode {
                sort: 12,
                ep: Some(12),
                name: "Episode 12".to_string(),
                name_cn: "第十二集".to_string(),
            },
        ];

        let subject = Subject {
            id: 123,
            name: "Test Anime".to_string(),
            name_cn: "测试动画".to_string(),
            air_date: Some("2023-01-01".to_string()),
        };

        assert_eq!(subject.title(), "测试动画(2023)");
        assert_eq!(
            Subject {
                air_date: None,
                ..subject
            }
            .title(),
            "测试动画(bgm-123)"
        );
        let eps = Episodes { items: episodes };
        let formatted = eps.formatted_names();

        assert_eq!(formatted[0], "ep01 - 第一集");
        assert_eq!(formatted[1], "ep12 - 第十二集");
    }

    #[test]
    fn test_empty_search() {
        let result = search_subjects("");
        assert!(result.is_err());
        match result {
            Err(BangumiError::InvalidInput(_)) => {}
            _ => panic!("Expected InvalidInput error"),
        }
    }

    #[test]
    fn test_simplify_search_keywords_trims_trailing_punctuation() {
        let simplified = simplify_search_keywords("Kage no Jitsuryokusha ni Naritakute!");
        assert_eq!(simplified, "Kage no Jitsuryokusha ni Naritakute");
    }

    #[test]
    fn test_simplify_search_keywords_collapses_spaces() {
        let simplified = simplify_search_keywords("  Foo   Bar ！？ ");
        assert_eq!(simplified, "Foo Bar");
    }

    #[test]
    fn pages_follow_actual_size_and_stop_at_total() {
        let mut requested = Vec::new();
        let result = fetch_pages(|offset, _| {
            requested.push(offset);
            let data = (offset..(offset + 100).min(205))
                .map(|n| Episode {
                    sort: n as u64 + 1,
                    ep: None,
                    name: String::new(),
                    name_cn: String::new(),
                })
                .collect();
            Ok(EpisodeResponse { total: 205, data })
        })
        .unwrap();
        assert_eq!(requested, [0, 100, 200]);
        assert_eq!(result.last().unwrap().sort, 205);
    }

    #[test]
    fn only_transient_page_errors_are_retried_once_at_the_same_offset() {
        let mut calls = Vec::new();
        let episodes = fetch_pages(|offset, timeout| {
            assert_eq!(
                timeout,
                if calls.len() == 2 {
                    RETRY_TIMEOUT
                } else {
                    EPISODE_TIMEOUT
                }
            );
            calls.push(offset);
            if calls.len() == 2 {
                return Err(BangumiError::Transient("连接中断".into()));
            }
            Ok(EpisodeResponse {
                total: 2,
                data: vec![Episode {
                    sort: offset as u64 + 1,
                    ep: None,
                    name: String::new(),
                    name_cn: String::new(),
                }],
            })
        })
        .unwrap();
        assert_eq!(calls, [0, 1, 1]);
        assert_eq!(episodes.len(), 2);
        calls.clear();
        assert!(
            fetch_pages(|offset, _| {
                calls.push(offset);
                Err(BangumiError::Transient("超时".into()))
            })
            .is_err()
        );
        assert_eq!(calls, [0, 0]);
        calls.clear();
        assert!(
            fetch_pages(|offset, _| {
                calls.push(offset);
                Err(BangumiError::RateLimit)
            })
            .is_err()
        );
        assert_eq!(calls, [0]);
    }

    #[test]
    fn season_numbers_are_optional_and_unnamed_episodes_keep_their_number() {
        let page: EpisodeResponse = miniserde::json::from_str(
            r#"{"total":3,"data":[
            {"sort":13,"ep":1,"name":"first","name_cn":""},
            {"sort":14,"ep":null,"name":"","name_cn":""},
            {"sort":15,"name":"last","name_cn":""}]}"#,
        )
        .unwrap();
        assert_eq!(
            page.data.iter().map(|e| e.ep).collect::<Vec<_>>(),
            [Some(1), None, None]
        );
        assert_eq!(Episodes { items: page.data }.formatted_names()[1], "ep14");
    }

    #[test]
    fn changed_totals_do_not_produce_a_partial_list() {
        assert!(
            fetch_pages(|offset, _| Ok(EpisodeResponse {
                total: if offset == 0 { 3 } else { 2 },
                data: vec![Episode {
                    sort: offset as u64 + 1,
                    ep: None,
                    name: String::new(),
                    name_cn: String::new()
                }],
            }))
            .is_err()
        );
    }

    #[test]
    fn empty_page_is_not_a_complete_series() {
        assert!(
            fetch_pages(|_, _| Ok(EpisodeResponse {
                total: 12,
                data: vec![]
            }))
            .is_err()
        );
        assert!(
            fetch_pages(|_, _| Ok(EpisodeResponse {
                total: 0,
                data: vec![]
            }))
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn no_hits_retry_once_but_rate_limit_does_not() {
        let mut calls = Vec::new();
        search_with("测试！", |q| {
            calls.push(q.to_owned());
            Ok(vec![])
        })
        .unwrap();
        assert_eq!(calls, ["测试！", "测试"]);
        let mut attempts = 0;
        assert!(matches!(
            search_with("测试！", |_| {
                attempts += 1;
                Err(BangumiError::RateLimit)
            }),
            Err(BangumiError::RateLimit)
        ));
        assert_eq!(attempts, 1);
    }

    #[test]
    #[ignore = "使用真实 Bangumi 网络接口"]
    fn live_metadata() {
        let list = search_subjects("葬送的芙莉莲").unwrap();
        let show = list.iter().find(|s| s.id == 400602).unwrap();
        assert_eq!(get_episodes(show).unwrap().items.len(), 28);
        for (id, file, expected) in [(441795, "S02E13.mkv", 25), (515759, "S02E01.mkv", 29)] {
            let season = get_episodes(&Subject { id, ..show.clone() }).unwrap();
            let plan = crate::pairing::Plan::new(vec![file.into()], &season);
            assert_eq!(plan.rows[0].number, Some(expected));
            println!("{id}: {file} -> {}", plan.rows[0].target().unwrap());
        }
        let long = Subject {
            id: 975,
            name: "One Piece".into(),
            name_cn: String::new(),
            air_date: None,
        };
        let episodes = get_episodes(&long).unwrap();
        println!("{} episodes", episodes.items.len());
        assert!(episodes.items.len() > 100);
        assert!(episodes.items[100].sort > episodes.items[99].sort);
    }
}
