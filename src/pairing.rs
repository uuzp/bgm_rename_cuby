//! 纯内存配对：保留源文件顺序，绝不把缺集后的文件向前补位。
//! 只有通过核对的行才生成 Pair，预览和任务都读取同一份结果。
use crate::{
    bangumi_api::Episodes,
    episode_number::{self, Hint},
    task::Pair,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Strategy {
    #[default]
    Number,
    Total,
    Season,
    Order,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Choice {
    #[default]
    Auto,
    Assign(u64),
    Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Matched,
    Season,
    NumberConflict,
    MixedSeasons,
    Ordered,
    Manual,
    Extra,
    Skipped,
    Unknown,
    Ambiguous,
    OutOfRange,
    Duplicate,
    DuplicateMetadata,
}

pub struct Row {
    pub video: String,
    pub number: Option<u64>,
    pub status: Status,
    pub choice: Choice,
    hint: Hint,
    pair: Option<Pair>,
}

impl Row {
    pub fn target(&self) -> Option<String> {
        self.pair.as_ref().map(Pair::target_name)
    }
}

pub struct Plan {
    /// 保留 API 返回的正篇顺序；按集号模式则使用真实 sort，不用下标推算。
    order: Vec<u64>,
    /// 同一 sort 有多个条目时记录为 None，不任取其中一条。
    catalog: BTreeMap<u64, Option<String>>,
    // 有不同于总集号的季内编号时才启用。重复编号不可自动选择。
    season: BTreeMap<u64, Option<u64>>,
    edits: HashMap<String, Choice>,
    pub strategy: Strategy,
    pub rows: Vec<Row>,
    pub missing: Vec<u64>,
}

impl Plan {
    pub fn new(videos: Vec<String>, episodes: &Episodes) -> Self {
        let mut catalog = BTreeMap::new();
        let mut season = BTreeMap::new();
        let mut order = Vec::new();
        for (ep, name) in episodes.items.iter().zip(episodes.formatted_names()) {
            order.push(ep.sort);
            if let Some(n) = ep.ep.filter(|&n| n > 0) {
                season
                    .entry(n)
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some(ep.sort));
            }
            catalog
                .entry(ep.sort)
                .and_modify(|entry| *entry = None)
                .or_insert(Some(name));
        }
        if season.iter().all(|(&n, &sort)| sort == Some(n)) {
            season.clear();
        }
        let mut plan = Self {
            order,
            catalog,
            season,
            edits: HashMap::new(),
            strategy: Strategy::Number,
            rows: Vec::new(),
            missing: Vec::new(),
        };
        plan.reorder(videos);
        plan
    }

    pub fn reorder(&mut self, videos: Vec<String>) {
        self.rows = videos
            .into_iter()
            .map(|video| Row {
                hint: episode_number::parse(&video),
                video,
                choice: Choice::Auto,
                number: None,
                status: Status::Unknown,
                pair: None,
            })
            .collect();
        self.resolve();
    }

    pub fn set_strategy(&mut self, strategy: Strategy) {
        self.strategy = strategy;
        self.resolve();
    }

    pub fn has_season_numbers(&self) -> bool {
        !self.season.is_empty()
    }

    pub fn edit(&mut self, index: usize, choice: Choice) -> Result<(), &'static str> {
        let row = self.rows.get(index).ok_or("请先选择一个文件")?;
        if let Choice::Assign(n) = choice {
            match self.catalog.get(&n) {
                None => return Err("当前番剧没有这个正篇集号"),
                Some(None) => return Err("Bangumi 返回的正篇集号重复，无法确定目标"),
                Some(Some(_)) => {}
            }
        }
        if choice == Choice::Auto {
            self.edits.remove(&row.video);
        } else {
            self.edits.insert(row.video.clone(), choice);
        }
        self.resolve();
        Ok(())
    }

    /// 第一遍计算候选，第二遍统一处理重复，保证决定与同号文件的先后无关。
    fn resolve(&mut self) {
        let mut season_ids = self.rows.iter().filter_map(|row| match row.hint {
            Hint::SeasonEpisode { season, .. }
                if self.edits.get(&row.video) != Some(&Choice::Skip) =>
            {
                Some(season)
            }
            _ => None,
        });
        let mixed = season_ids
            .next()
            .is_some_and(|first| season_ids.any(|n| n != first));
        let mut order = self.order.iter().copied();
        let mut counts = HashMap::new();
        for row in &mut self.rows {
            row.choice = self.edits.get(&row.video).copied().unwrap_or_default();
            row.pair = None;
            // 顺序模式对附加视频不占位。手工修改不能使后面所有行静默移动。
            let candidate = match (row.hint, self.strategy) {
                (Hint::Extra, _) => (None, Status::Extra),
                (_, Strategy::Order) => match order.next() {
                    Some(n) => (Some(n), Status::Ordered),
                    None => (None, Status::OutOfRange),
                },
                (Hint::SeasonEpisode { .. }, _) if mixed => (None, Status::MixedSeasons),
                (Hint::Episode(n) | Hint::SeasonEpisode { number: n, .. }, strategy) => {
                    let local = self.season.get(&n);
                    let explicit = matches!(row.hint, Hint::SeasonEpisode { explicit: true, .. });
                    match (strategy, local) {
                        (Strategy::Total, _) => (Some(n), Status::Matched),
                        (Strategy::Number, None) if explicit && !self.season.is_empty() => {
                            (None, Status::OutOfRange)
                        }
                        (Strategy::Season, None) => (Some(n), Status::OutOfRange),
                        (_, None) => (Some(n), Status::Matched),
                        (_, Some(None)) => (None, Status::DuplicateMetadata),
                        (Strategy::Number, Some(Some(sort)))
                            if !explicit && n != *sort && self.catalog.contains_key(&n) =>
                        {
                            (None, Status::NumberConflict)
                        }
                        (_, Some(Some(sort))) => (Some(*sort), Status::Season),
                    }
                }
                (Hint::Ambiguous, _) => (None, Status::Ambiguous),
                (Hint::Unknown, _) => (None, Status::Unknown),
            };
            (row.number, row.status) = match row.choice {
                Choice::Skip => (None, Status::Skipped),
                Choice::Assign(n) => (Some(n), Status::Manual),
                Choice::Auto => candidate,
            };
            if let Some(n) = row.number
                && row.status != Status::OutOfRange
            {
                *counts.entry(n).or_insert(0usize) += 1;
            }
        }

        let mut remaining: BTreeSet<_> = self.catalog.keys().copied().collect();
        for row in &mut self.rows {
            if row.status == Status::OutOfRange {
                continue;
            }
            let Some(n) = row.number else { continue };
            match self.catalog.get(&n) {
                None => row.status = Status::OutOfRange,
                Some(None) => row.status = Status::DuplicateMetadata,
                Some(Some(_)) if counts[&n] > 1 => row.status = Status::Duplicate,
                Some(Some(name)) => {
                    row.pair = Some(Pair::new(&row.video, name));
                    remaining.remove(&n);
                }
            }
        }
        self.missing = remaining.into_iter().collect();
    }

    pub fn pairs(&self) -> impl Iterator<Item = &Pair> {
        self.rows.iter().filter_map(|row| row.pair.as_ref())
    }

    pub fn pending(&self) -> usize {
        self.rows.len() - self.pairs().count() - self.skipped()
    }

    pub fn skipped(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| matches!(r.status, Status::Skipped | Status::Extra))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bangumi_api::Episode;

    fn plan(videos: &[&str], sort: &[u64]) -> Plan {
        let episodes = Episodes {
            items: sort
                .iter()
                .map(|&n| Episode {
                    sort: n,
                    ep: None,
                    name: format!("Title{n}"),
                    name_cn: String::new(),
                })
                .collect(),
        };
        Plan::new(videos.iter().map(|s| s.to_string()).collect(), &episodes)
    }

    #[test]
    fn missing_episode_does_not_shift_and_extras_are_excluded() {
        let plan = plan(
            &["E01.mkv", "E03.mp4", "NCOP.mkv", "Unnumbered.mkv"],
            &[1, 2, 3],
        );
        assert_eq!(plan.missing, [2]);
        assert_eq!(plan.rows[1].target().as_deref(), Some("ep3 - Title3.mp4"));
        assert_eq!(plan.rows[2].status, Status::Extra);
        assert_eq!(plan.rows[3].status, Status::Unknown);
        assert_eq!(plan.pairs().count(), 2);
    }

    #[test]
    fn uses_actual_sort_and_preserves_original_order() {
        let plan = plan(&["E15.MKV", "E13.mkv", "EP1.mkv"], &[13, 15]);
        assert_eq!(plan.rows[0].target().as_deref(), Some("ep15 - Title15.MKV"));
        assert_eq!(plan.rows[1].target().as_deref(), Some("ep13 - Title13.mkv"));
        assert_eq!(plan.rows[2].status, Status::OutOfRange);
        assert!(plan.missing.is_empty());
    }

    #[test]
    fn both_duplicates_are_held_until_resolved() {
        let mut p = plan(&["E02.mp4", "E2.mkv", "E03.mkv"], &[1, 2, 3]);
        assert_eq!(p.pairs().count(), 1);
        assert_eq!(p.missing, [1, 2]);
        assert!(p.rows[..2].iter().all(|r| r.status == Status::Duplicate));
        p.edit(0, Choice::Skip).unwrap();
        assert_eq!(p.pairs().count(), 2);
        p.edit(0, Choice::Assign(1)).unwrap();
        assert_eq!(p.pairs().count(), 3);
        assert!(p.edit(0, Choice::Assign(9)).is_err());
        assert_eq!(p.rows[0].choice, Choice::Assign(1));
        p.edit(0, Choice::Auto).unwrap();
        assert_eq!(p.pairs().count(), 1);
    }

    #[test]
    fn manual_choices_follow_filenames_and_cannot_create_collisions() {
        let mut p = plan(&["blank.mkv", "E02.mp4"], &[1, 2, 3]);
        p.edit(0, Choice::Assign(2)).unwrap();
        assert_eq!(p.pairs().count(), 0);
        p.edit(0, Choice::Assign(3)).unwrap();
        p.reorder(vec!["E02.mp4".into(), "blank.mkv".into()]);
        p.set_strategy(Strategy::Order);
        assert_eq!(p.rows[1].choice, Choice::Assign(3));
        assert_eq!(p.rows[0].number, Some(1));
        p.set_strategy(Strategy::Number);
        assert_eq!(p.rows[0].number, Some(2));
        assert_eq!(p.rows[1].number, Some(3));
    }

    #[test]
    fn order_is_explicit_and_does_not_consume_an_episode_for_extras() {
        let mut p = plan(&["left.mkv", "NCED.mkv", "right.mkv", "last.mkv"], &[7, 8]);
        assert_eq!(p.pairs().count(), 0);
        p.set_strategy(Strategy::Order);
        assert_eq!(p.rows[0].number, Some(7));
        assert_eq!(p.rows[2].number, Some(8));
        assert_eq!(p.rows[3].status, Status::OutOfRange);
        p.edit(0, Choice::Skip).unwrap();
        assert_eq!(p.rows[2].number, Some(8));
    }

    #[test]
    fn season_mapping_keeps_total_names_and_does_not_guess_overlaps() {
        // 441795 的季内 1..13 对应总集号 13..25。单个 E13 没有足够信息。
        let episodes = Episodes {
            items: (1..=13)
                .map(|ep| Episode {
                    ep: Some(ep),
                    sort: ep + 12,
                    name: format!("本季{ep}"),
                    name_cn: String::new(),
                })
                .collect(),
        };
        let mut p = Plan::new(
            vec!["S02E13.mkv".into(), "E01.mkv".into(), "[13].mkv".into()],
            &episodes,
        );
        assert!(p.has_season_numbers());
        assert_eq!(p.rows[0].target().as_deref(), Some("ep25 - 本季13.mkv"));
        assert_eq!(p.rows[1].target().as_deref(), Some("ep13 - 本季1.mkv"));
        assert_eq!(p.rows[2].status, Status::NumberConflict);
        assert_eq!(p.pairs().count(), 2);
        p.edit(2, Choice::Assign(14)).unwrap();
        assert_eq!(p.rows[2].target().as_deref(), Some("ep14 - 本季2.mkv"));
        p.edit(2, Choice::Auto).unwrap();
        p.reorder(vec!["[13].mkv".into(), "E25.mkv".into()]);
        p.set_strategy(Strategy::Season);
        assert_eq!(p.rows[0].number, Some(25));
        assert_eq!(p.rows[1].status, Status::OutOfRange);
        assert_eq!(p.pairs().count(), 1);
        p.set_strategy(Strategy::Total);
        assert_eq!(p.rows[0].number, Some(13));
        assert_eq!(p.pairs().count(), 2);
    }

    #[test]
    fn mixed_seasons_require_a_decision_and_partial_metadata_never_shifts_files() {
        let mut p = plan(&["S01E01.mkv", "S02E02.mkv"], &[1, 2]);
        assert!(p.rows.iter().all(|r| r.status == Status::MixedSeasons));
        p.edit(0, Choice::Skip).unwrap();
        assert_eq!(p.pairs().count(), 1);
        p.edit(0, Choice::Auto).unwrap();
        assert_eq!(p.pairs().count(), 0);

        let episodes = Episodes {
            items: vec![
                Episode {
                    sort: 13,
                    ep: Some(1),
                    name: String::new(),
                    name_cn: String::new(),
                },
                Episode {
                    sort: 14,
                    ep: None,
                    name: String::new(),
                    name_cn: String::new(),
                },
            ],
        };
        let mut p = Plan::new(vec!["S02E13.mkv".into(), "S02E14.mkv".into()], &episodes);
        assert_eq!(p.pairs().count(), 0);
        p.set_strategy(Strategy::Total);
        assert_eq!(p.pairs().count(), 2);
    }

    #[test]
    fn duplicate_local_numbers_are_never_picked_arbitrarily() {
        let episodes = Episodes {
            items: [29, 30]
                .into_iter()
                .map(|sort| Episode {
                    ep: Some(1),
                    sort,
                    name: String::new(),
                    name_cn: String::new(),
                })
                .collect(),
        };
        let mut p = Plan::new(vec!["S02E01.mkv".into()], &episodes);
        assert_eq!(p.rows[0].status, Status::DuplicateMetadata);
        assert_eq!(p.pairs().count(), 0);
        p.edit(0, Choice::Assign(29)).unwrap();
        assert_eq!(p.rows[0].target().as_deref(), Some("ep29.mkv"));
    }

    #[test]
    fn ambiguous_metadata_is_not_picked_arbitrarily() {
        let mut p = plan(&["E01.mkv"], &[1, 1]);
        assert_eq!(p.rows[0].status, Status::DuplicateMetadata);
        assert!(p.edit(0, Choice::Assign(1)).is_err());
        assert_eq!(p.pairs().count(), 0);
    }
}
